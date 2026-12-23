//! The agency's session routes served on a real loopback port, which a test stops and starts again in the middle of
//! a run as a deploy does: a stop closes the listener and cuts every connection it holds, the send waiting on its
//! run and the event stream alike, while what the agency keeps (its runs, the run each key names, its events)
//! stands across it as its store does. It takes a send under the caller's key and attaches a send made again under
//! the same key to the run standing, as the agency's re-attach does.

use std::collections::{BTreeMap, HashMap};
use std::convert::Infallible;
use std::net::{Shutdown, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Json;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::sse::{Event as SseEvent, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use futures_util::StreamExt;
use futures_util::stream;
use receiver_ports::Peer;
use receiver_ports::agency::HttpAgency;
use receiver_ports::http::{Caller, Patience, RealClock};
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, watch};
use tokio::task::JoinHandle;

/// One event the agency keeps and publishes.
#[derive(Clone, Debug)]
struct Kept {
  id: i64,
  kind: String,
  data: Value,
}

#[derive(Default)]
struct Book {
  /// Every send of a run taken, its body as it came.
  sends: Vec<Value>,
  events: Vec<Kept>,
  /// Each run's session and its answer once it has ended.
  runs: BTreeMap<i64, (String, Option<String>)>,
  keys: HashMap<String, i64>,
  /// The runs that ended failed, each with why.
  failed: HashMap<i64, String>,
  /// Whether a send names its run now; one taken while it does not waits, unnamed, until it is cut.
  silent: bool,
  /// What the output read answers in place of the truth, while a send's request stands open.
  read_as: Option<ReadAs>,
  /// Whether the run's log is never answered.
  log_unanswered: bool,
  /// How often the run's log was asked for.
  log_reads: usize,
}

/// An output read that is untrue of a run still working.
#[derive(Clone, Copy)]
enum ReadAs {
  /// The run ended, as the agency tells it before its end is published.
  Ended,
  /// Another run than the one working.
  OtherRun,
}

struct Shared {
  book: Mutex<Book>,
  live: broadcast::Sender<Kept>,
  /// Moves on every run's end.
  ends: watch::Sender<u64>,
  /// Moves on every stop.
  stops: watch::Sender<u64>,
}

impl Shared {
  fn publish(&self, kind: &str, data: Value) {
    let kept = {
      let mut book = self.book.lock().unwrap();
      let kept = Kept {
        id: book.events.len() as i64 + 1,
        kind: kind.to_owned(),
        data,
      };

      book.events.push(kept.clone());
      kept
    };

    let _ = self.live.send(kept);
  }

  fn answer_of(&self, run: i64) -> Option<String> {
    self.book.lock().unwrap().runs.get(&run).and_then(|(_, answer)| answer.clone())
  }

  // Waits until the stand-in is stopped next.
  async fn stopped(&self) {
    let mut stops = self.stops.subscribe();

    let _ = stops.changed().await;
  }
}

// The listener whose every accepted connection is held, so a stop cuts them all.
struct Severable {
  listener: TcpListener,
  held: Arc<Mutex<Vec<std::net::TcpStream>>>,
}

impl axum::serve::Listener for Severable {
  type Io = TcpStream;
  type Addr = SocketAddr;

  async fn accept(&mut self) -> (Self::Io, Self::Addr) {
    loop {
      let Ok((stream, addr)) = self.listener.accept().await else {
        continue;
      };
      let Ok(socket) = stream.into_std() else { continue };
      let Ok(kept) = socket.try_clone() else { continue };
      let Ok(stream) = TcpStream::from_std(socket) else {
        continue;
      };

      self.held.lock().unwrap().push(kept);

      return (stream, addr);
    }
  }

  fn local_addr(&self) -> std::io::Result<Self::Addr> {
    self.listener.local_addr()
  }
}

struct Serving {
  server: JoinHandle<()>,
  held: Arc<Mutex<Vec<std::net::TcpStream>>>,
}

/// The agency's session routes on a loopback port, until it is dropped.
pub struct ServedAgency {
  shared: Arc<Shared>,
  addr: SocketAddr,
  serving: Mutex<Option<Serving>>,
}

#[derive(serde::Deserialize)]
struct Page {
  #[serde(default)]
  after: Option<i64>,
  #[serde(default)]
  limit: Option<usize>,
}

async fn send(
  State(shared): State<Arc<Shared>>,
  Path(session): Path<String>,
  Json(body): Json<Value>,
) -> Response {
  let key = body.get("key").and_then(Value::as_str).map(str::to_owned);
  let named = {
    let mut book = shared.book.lock().unwrap();

    book.sends.push(body.clone());

    if book.silent {
      None
    } else if let Some(run) = key.as_ref().and_then(|key| book.keys.get(key).copied()) {
      Some((run, false))
    } else {
      let run = book.runs.keys().last().copied().unwrap_or(0) + 1;

      book.runs.insert(run, (session.clone(), None));

      if let Some(key) = key {
        book.keys.insert(key, run);
      }

      Some((run, true))
    }
  };

  let Some((run, fresh)) = named else {
    shared.stopped().await;

    return StatusCode::SERVICE_UNAVAILABLE.into_response();
  };

  if fresh {
    shared.publish("session.changed", json!({ "session": session, "run": format!("run-{run}"), "at": 0 }));
  }

  let mut ends = shared.ends.subscribe();

  // The send answers the run's end once it came, as the agency's does.
  tokio::select! {
    _ = ends.wait_for(|_| shared.answer_of(run).is_some()) => {
      let answer = shared.answer_of(run);
      let failed = shared.book.lock().unwrap().failed.get(&run).cloned();
      let outcome = if failed.is_some() { "failed" } else { "answered" };

      Json(json!({
        "delivery": "taken", "run": format!("run-{run}"), "outcome": outcome, "answer": answer, "reason": failed,
      }))
        .into_response()
    }
    () = shared.stopped() => StatusCode::SERVICE_UNAVAILABLE.into_response(),
  }
}

// The kept page where the ask takes JSON, as the agency answers it; its stream otherwise.
async fn events(
  State(shared): State<Arc<Shared>>,
  Query(page): Query<Page>,
  headers: HeaderMap,
) -> Response {
  let polling = headers
    .get(header::ACCEPT)
    .and_then(|accept| accept.to_str().ok())
    .is_some_and(|accept| accept.contains("application/json"));

  if polling {
    let limit = page.limit.unwrap_or(200).min(1000);

    let items: Vec<Value> = shared
      .book
      .lock()
      .unwrap()
      .events
      .iter()
      .filter(|kept| page.after.is_none_or(|after| kept.id > after))
      .take(limit)
      .map(|kept| json!({ "id": kept.id, "kind": kept.kind, "at": kept.id, "data": kept.data }))
      .collect();

    return Json(json!({ "items": items, "more": false })).into_response();
  }

  let live = shared.live.subscribe();
  let stopped = Box::pin({
    let shared = shared.clone();

    async move { shared.stopped().await }
  });
  let heard = stream::unfold(live, |mut live| async move {
    loop {
      match live.recv().await {
        Ok(kept) => return Some((kept, live)),
        Err(broadcast::error::RecvError::Lagged(_)) => continue,
        Err(broadcast::error::RecvError::Closed) => return None,
      }
    }
  })
  .map(|kept| {
    let envelope = json!({ "id": kept.id, "kind": kept.kind, "at": kept.id, "data": kept.data });

    Ok::<_, Infallible>(
      SseEvent::default().event(kept.kind).id(kept.id.to_string()).data(envelope.to_string()),
    )
  })
  .take_until(stopped);

  Sse::new(heard).into_response()
}

async fn output(State(shared): State<Arc<Shared>>, Path(session): Path<String>) -> Response {
  let read_as = shared.book.lock().unwrap().read_as;
  let standing = shared
    .book
    .lock()
    .unwrap()
    .runs
    .iter()
    .rev()
    .find(|(_, (held, _))| *held == session)
    .map(|(run, (_, answer))| (*run, answer.clone()));

  match standing {
    None => (
      StatusCode::NOT_FOUND,
      Json(json!({ "code": "unknown-session", "error": "The session holds no run to read." })),
    )
      .into_response(),
    // The output read names whether the run ended and carries its text, never its end.
    Some((run, answer)) => {
      let running = answer.is_none() && !matches!(read_as, Some(ReadAs::Ended));
      let run = if matches!(read_as, Some(ReadAs::OtherRun)) { run + 100 } else { run };

      Json(json!({
        "run": format!("run-{run}"),
        "running": running,
        "text": answer.unwrap_or_default(),
        "waiting": null,
      }))
      .into_response()
    }
  }
}

// A run's log, holding no line; unanswered where a test says so, its connection standing until a stop cuts it.
async fn log_lines(State(shared): State<Arc<Shared>>) -> Response {
  let unanswered = {
    let mut book = shared.book.lock().unwrap();

    book.log_reads += 1;
    book.log_unanswered
  };

  if unanswered {
    std::future::pending::<()>().await;
  }

  Json(json!({ "items": [] })).into_response()
}

impl ServedAgency {
  /// The stand-in serving on a fresh loopback port.
  pub async fn start() -> Self {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let served = ServedAgency {
      shared: Arc::new(Shared {
        book: Mutex::default(),
        live: broadcast::channel(256).0,
        ends: watch::channel(0).0,
        stops: watch::channel(0).0,
      }),
      addr,
      serving: Mutex::default(),
    };

    served.serve(listener);
    served
  }

  fn serve(&self, listener: TcpListener) {
    let router = Router::new()
      .route("/sessions/{session}/messages", post(send))
      .route("/sessions/{session}/output", get(output))
      .route("/events", get(events))
      .route("/log-lines", get(log_lines))
      .with_state(self.shared.clone());
    let held = Arc::new(Mutex::new(Vec::new()));
    let listener = Severable {
      listener,
      held: held.clone(),
    };
    let server = tokio::spawn(async move {
      let _ = axum::serve(listener, router).await;
    });

    *self.serving.lock().unwrap() = Some(Serving { server, held });
  }

  /// The receiver's port onto it, offering a refused call again every millisecond.
  pub fn port(&self) -> HttpAgency {
    let peer = Peer {
      base: format!("http://{}", self.addr),
      token: "token-a".to_owned(),
      old_token: None,
    };

    HttpAgency::with_caller(Caller::new(&peer).with_patience(Patience {
      every: Duration::from_millis(1),
      waiter: Arc::new(RealClock),
    }))
  }

  // Every connection it held cut and its listener set to close; the server's task, to be waited out.
  fn cut(&self) -> Option<JoinHandle<()>> {
    let serving = self.serving.lock().unwrap().take()?;

    serving.server.abort();

    for socket in serving.held.lock().unwrap().drain(..) {
      let _ = socket.shutdown(Shutdown::Both);
    }

    self.shared.stops.send_modify(|stops| *stops += 1);

    Some(serving.server)
  }

  /// Stopped: every connection it held cut, and the port closed once this returns.
  pub async fn stop(&self) {
    if let Some(server) = self.cut() {
      let _ = server.await;
    }
  }

  /// Started again on the same port, keeping all it kept.
  pub async fn restart(&self) {
    let listener = TcpListener::bind(self.addr).await.unwrap();

    self.serve(listener);
  }

  /// Every read of a run's log goes unanswered from now on.
  pub fn leaving_the_log_unanswered(&self) {
    self.shared.book.lock().unwrap().log_unanswered = true;
  }

  /// How often a run's log was asked for.
  pub fn log_reads(&self) -> usize {
    self.shared.book.lock().unwrap().log_reads
  }

  /// Whether a send names its run from now on.
  pub fn naming(&self, names: bool) {
    self.shared.book.lock().unwrap().silent = !names;
  }

  /// The run ended answered with `answer`, its end published whether or not anyone listens.
  pub fn end(&self, run: i64, answer: &str) {
    let session = {
      let mut book = self.shared.book.lock().unwrap();
      let standing = book.runs.get_mut(&run).expect("the run stands");

      standing.1 = Some(answer.to_owned());
      standing.0.clone()
    };

    // The end as the agency publishes it: its run, and the words taken.
    self.shared.publish(
      "session.changed",
      json!({
        "session": session,
        "run": format!("run-{run}"),
        "at": 0,
        "end": {
          "delivery": "taken",
          "run": format!("run-{run}"),
          "outcome": "answered",
          "answer": answer,
        },
      }),
    );
    self.shared.ends.send_modify(|ends| *ends += 1);
  }

  /// The run ended failed for `reason`, its end published whether or not anyone listens, as a run the agency's
  /// next server could not take up again ends.
  pub fn fail(&self, run: i64, reason: &str) {
    let session = {
      let mut book = self.shared.book.lock().unwrap();
      let standing = book.runs.get_mut(&run).expect("the run stands");

      standing.1 = Some(String::new());

      let session = standing.0.clone();

      book.failed.insert(run, reason.to_owned());
      session
    };

    self.shared.publish(
      "session.changed",
      json!({
        "session": session,
        "run": format!("run-{run}"),
        "at": 0,
        "end": {
          "delivery": "taken",
          "run": format!("run-{run}"),
          "outcome": "failed",
          "reason": reason,
          "answer": null,
        },
      }),
    );
    self.shared.ends.send_modify(|ends| *ends += 1);
  }

  /// The run ended answered with `answer` as the stream never told it: the send waiting on it is answered and
  /// the output read says the run ended, but no end event is kept or published, as one dropped between the agency
  /// and a listening stream is.
  pub fn end_unheard(&self, run: i64, answer: &str) {
    let mut book = self.shared.book.lock().unwrap();
    let standing = book.runs.get_mut(&run).expect("the run stands");

    standing.1 = Some(answer.to_owned());
    drop(book);
    self.shared.ends.send_modify(|ends| *ends += 1);
  }

  /// The output read says the working run ended, though its send is not answered and its end not published, as
  /// the agency's does in the moment before it publishes the end.
  pub fn reading_ended(&self) {
    self.shared.book.lock().unwrap().read_as = Some(ReadAs::Ended);
  }

  /// The output read names another run than the working one, as it does while the session is lent to a handoff.
  pub fn reading_another_run(&self) {
    self.shared.book.lock().unwrap().read_as = Some(ReadAs::OtherRun);
  }

  /// The output read tells the truth again.
  pub fn reading_truly(&self) {
    self.shared.book.lock().unwrap().read_as = None;
  }

  /// All it kept forgotten, as an agency whose store was lost.
  pub fn forget(&self) {
    let mut book = self.shared.book.lock().unwrap();

    book.runs.clear();
    book.keys.clear();
    book.events.clear();
  }

  /// Every send taken, its body as it came.
  pub fn sends(&self) -> Vec<Value> {
    self.shared.book.lock().unwrap().sends.clone()
  }

  /// The runs it named, in order.
  pub fn runs(&self) -> Vec<i64> {
    self.shared.book.lock().unwrap().runs.keys().copied().collect()
  }
}

impl Drop for ServedAgency {
  fn drop(&mut self) {
    let _ = self.cut();
  }
}

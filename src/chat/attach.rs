//! A send followed to its end across cuts (docs/bmo-window.md, 「Quiet instruction」): a send is a resource the
//! round re-attaches to, never one held call. The round follows its session's `session.changed` events on the
//! agency's stream; a stream that ends or fails, or a send whose connection closed, is no end of the send. A look
//! that carried no words to the named run reads its output at the agency (`Followed::probe`), so an end the stream
//! loses cannot pass unheard. The round then opens the stream again and reads the events the agency kept since the
//! last one heard, where the send's end stands once it came; where none does it reads the run's output: one still
//! running is followed on, one read ended or as another run has the kept events read once more, and fails the round, uncounted, only where
//! none carries its end. While the agency answers
//! nothing the round keeps asking, and fails, uncounted, only past the policy's while. No call made on the way is
//! waited on past the policy's answer bound.

use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use futures_util::StreamExt;
use receiver_policy::chat_round::CHAT_ROUND;
use receiver_ports::agency::{Agency, Event, Events};
use receiver_ports::http::PortFailure;
use serde_json::{Value, json};
use tokio::sync::{Notify, mpsc};
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::conversation::Failure;

/// Whether the agency's answer is no answer at all: nothing listened, the connection was cut, or what stands in
/// front of the agency said it is not there yet. Such a failure is never a final outcome of a send.
pub fn unreachable(why: &PortFailure) -> bool {
  match why {
    PortFailure::Unreachable { .. } | PortFailure::Transport { .. } => true,
    PortFailure::Answered { status, .. } => (502..=504).contains(status),
    PortFailure::NotAnAddress { .. } | PortFailure::Undecodable { .. } => false,
    // A call never made heard nothing, and making it again makes it no more.
    PortFailure::NoToken { .. } => false,
  }
}

/// The agency's `call` waited on for `bound` and no longer: one still unanswered then is read as no answer at all,
/// `what` naming it.
pub async fn answered_within<T>(
  bound: Duration,
  what: &str,
  call: impl Future<Output = Result<T, PortFailure>>,
) -> Result<T, PortFailure> {
  tokio::time::timeout(bound, call).await.unwrap_or_else(|_| {
    Err(PortFailure::Transport {
      url: what.to_owned(),
      why: format!("no answer within {bound:?}"),
    })
  })
}

/// What one read of a session's output says of a run: still going, over, over with another run going in the
/// session, or nothing, the agency having answered none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
  Going,
  Over,
  Elsewhere,
  Unanswered,
}

/// The session's output read for `run`, waited on for `bound`; a read the agency answered with no record of it
/// says the run is over.
pub async fn reading(agency: &dyn Agency, session: &str, run: &str, bound: Duration) -> Reading {
  match answered_within(bound, "the run's output", agency.output(session)).await {
    Ok(read) if !read.running => Reading::Over,
    Ok(read) if read.run.is_empty() || read.run == run => Reading::Going,
    Ok(_) => Reading::Elsewhere,
    Err(why) if unreachable(&why) => Reading::Unanswered,
    Err(why) => {
      eprintln!("session {session}: the output read answered nothing of it: {why}");

      Reading::Over
    }
  }
}

/// The failure a call to the agency ended a send with: uncounted where the agency did not answer, counted where it
/// did.
pub fn failure_of(why: PortFailure) -> Failure {
  if unreachable(&why) {
    Failure::Transport(why.to_string())
  } else {
    Failure::Failed(why.to_string())
  }
}

/// What following the send came to: one of its session's events, its end, or word that no event the agency kept
/// names a run of the session since the send went out, so a send that was cut may go again under its key.
#[derive(Debug)]
pub enum Step {
  Event(Event),
  Ended(Value),
  Unnamed,
}

/// What reading the named run at the agency came to: the run still going, or the run gone — read as ended with
/// nothing carrying its end, or answered with no record of it.
#[derive(Debug)]
pub enum Probed {
  Going,
  Gone,
}

/// The run's name, once the agency named it, the number of the last event heard, and whether the agency ever let
/// go of the following while the send went.
#[derive(Clone, Debug, Default)]
struct Named {
  run: Option<String>,
  mark: Option<i64>,
  severed: bool,
}

/// The run a round follows on one session, followed on a task of its own so that no step of a re-attachment is
/// ever dropped halfway: the round reads its steps as they come, tells it of a cut send, and reads the run's name
/// once the agency named it. The following stops once the send ended or failed, or the round lets it go.
pub struct Followed {
  agency: Arc<dyn Agency>,
  session: String,
  steps: mpsc::UnboundedReceiver<Result<Step, Failure>>,
  cuts: Arc<Notify>,
  named: Arc<Mutex<Named>>,
  following: JoinHandle<()>,
  answer: Duration,
}

impl Followed {
  /// The send of `session` followed from the event numbered `mark`, the last heard before it went out, on a stream
  /// opened now; a stream that does not open is opened again as the first step asks for it, `pace` apart while the
  /// agency answers nothing. No call of the following is waited on past `answer`.
  pub async fn open(
    agency: Arc<dyn Agency>,
    session: &str,
    kinds: &'static [&'static str],
    mark: Option<i64>,
    pace: Duration,
    answer: Duration,
  ) -> Self {
    let stream = match answered_within(answer, "the agency's events", agency.events(kinds)).await {
      Ok(stream) => Some(stream),
      Err(why) => {
        eprintln!("session {session}: the agency's events were not opened for its send: {why}");
        None
      }
    };
    let named = Arc::new(Mutex::new(Named::default()));
    let cuts = Arc::new(Notify::new());
    let (told, steps) = mpsc::unbounded_channel();
    let attached = Attached {
      agency: agency.clone(),
      session: session.to_owned(),
      kinds,
      stream,
      mark,
      cut_since: None,
      pace,
      bound: Duration::from_millis(CHAT_ROUND.attach.reattach_ms),
      answer,
      named: named.clone(),
      cuts: cuts.clone(),
    };
    let following = tokio::spawn(attached.follow(told));

    Followed {
      agency,
      session: session.to_owned(),
      steps,
      cuts,
      named,
      following,
      answer,
    }
  }

  /// What a look at the named run standing gone comes to, read where the stream has said nothing: nothing where
  /// the run still runs or the agency answered nothing, and gone where the read says the run ended with no end the
  /// read carries or the agency holds no record of it — a run gone is cut, and the re-attachment reads what became
  /// of it off the events kept, failing the round uncounted where nothing carries its end any more.
  pub async fn probe(&self) -> Probed {
    let Some(run) = self.run() else { return Probed::Going };

    match reading(self.agency.as_ref(), &self.session, &run, self.answer).await {
      Reading::Going | Reading::Unanswered => Probed::Going,
      Reading::Over | Reading::Elsewhere => Probed::Gone,
    }
  }

  /// The next step of the send: an event of its session, or its end, re-attaching across every cut; a failure,
  /// uncounted, only where the agency holds no record of the run or did not answer for the policy's while. Its
  /// future may be dropped at any point and asked again, losing nothing.
  pub async fn next(&mut self) -> Result<Step, Failure> {
    self
      .steps
      .recv()
      .await
      .unwrap_or_else(|| Err(Failure::Transport("the send's following ended with no end of it".to_owned())))
  }

  /// The run read gone where the stream told no end of it: the stream is let go and the next step re-attaches,
  /// reading the end off the events kept or the run's output. Told during a re-attachment, it is heard once that
  /// one is done.
  pub fn cut(&self) {
    self.cuts.notify_one();
  }

  /// The send's connection was cut: the stream is let go and the next step re-attaches, so a send the agency never
  /// named is found unnamed and sent again, whichever of the stream and the send the cut reached first. A
  /// re-attachment under way is finished first, and one more follows it.
  pub fn severed(&self) {
    self.named.lock().unwrap_or_else(PoisonError::into_inner).severed = true;
    self.cuts.notify_one();
  }

  /// The run's name, as `session.changed` named it.
  pub fn run(&self) -> Option<String> {
    self.named.lock().unwrap_or_else(PoisonError::into_inner).run.clone()
  }

  /// The number of the last of the agency's events the following heard, where one carried a number.
  pub fn mark(&self) -> Option<i64> {
    self.named.lock().unwrap_or_else(PoisonError::into_inner).mark
  }

  /// Whether the agency let go of the following while the send went: its stream ended or failed, or its send's
  /// connection was cut, as the agency's restart cuts both. A look that found the run gone is no such thing.
  pub fn was_severed(&self) -> bool {
    self.named.lock().unwrap_or_else(PoisonError::into_inner).severed
  }
}

impl Drop for Followed {
  fn drop(&mut self) {
    self.following.abort();
  }
}

// The following itself: the events of the kinds it reads, the last event heard, and how long the agency has not
// answered since a cut.
struct Attached {
  agency: Arc<dyn Agency>,
  session: String,
  kinds: &'static [&'static str],
  stream: Option<Events>,
  mark: Option<i64>,
  cut_since: Option<Instant>,
  pace: Duration,
  bound: Duration,
  answer: Duration,
  named: Arc<Mutex<Named>>,
  cuts: Arc<Notify>,
}

impl Attached {
  // Every step told to the round as it comes, a cut send re-attaching, until the send ended or failed or the round
  // no longer listens.
  async fn follow(mut self, told: mpsc::UnboundedSender<Result<Step, Failure>>) {
    loop {
      let step = self.next().await;
      let last = !matches!(step, Ok(Step::Event(_) | Step::Unnamed));

      if told.send(step).is_err() || last {
        return;
      }
    }
  }

  fn run(&self) -> Option<String> {
    self.named.lock().unwrap_or_else(PoisonError::into_inner).run.clone()
  }

  // Whether an event is of the followed session.
  fn mine(&self, event: &Event) -> bool {
    event.data.get("session").and_then(Value::as_str).is_some_and(|one| one == self.session)
  }

  // An event of the session read: the run's name where it names it, its end where it is the end of the run
  // followed, or of the only run the session carried since the send went out.
  fn heard(&mut self, event: &Event) -> Option<Step> {
    self.mark = event.id.or(self.mark);
    self.named.lock().unwrap_or_else(PoisonError::into_inner).mark = self.mark;

    if !self.mine(event) {
      return None;
    }

    if event.kind == "session.changed" {
      let run = event.data.get("run").and_then(Value::as_str).map(str::to_owned);

      if let Some(end) = event.data.get("end") {
        let ended = run.clone().or_else(|| end.get("run").and_then(Value::as_str).map(str::to_owned));

        if let (Some(ours), Some(theirs)) = (self.run(), ended.as_deref())
          && ours != theirs
        {
          return None;
        }

        return Some(Step::Ended(end.clone()));
      }

      if let Some(run) = run {
        self.named.lock().unwrap_or_else(PoisonError::into_inner).run = Some(run);
      }
    }

    Some(Step::Event(event.clone()))
  }

  // The stream let go, read as after a cut.
  fn cut(&mut self) {
    self.stream = None;
    self.cut_since.get_or_insert_with(Instant::now);
  }

  // The next step of the send, re-attaching across every cut. A cut told is heard only while the stream is
  // listened to, so a re-attachment is never dropped halfway.
  async fn next(&mut self) -> Result<Step, Failure> {
    loop {
      if let Some(stream) = self.stream.as_mut() {
        let heard = tokio::select! {
          heard = stream.next() => Some(heard),
          () = self.cuts.notified() => None,
        };

        match heard {
          Some(Some(Ok(event))) => {
            self.cut_since = None;

            if let Some(step) = self.heard(&event) {
              return Ok(step);
            }

            continue;
          }
          Some(failed) => {
            match failed {
              Some(Err(why)) => {
                eprintln!("session {}: the agency's event stream failed: {why}", self.session);
              }
              _ => eprintln!("session {}: the agency's event stream ended", self.session),
            }

            // The agency let the stream go under the send, as its restart does.
            self.named.lock().unwrap_or_else(PoisonError::into_inner).severed = true;
          }
          None => {}
        }

        self.cut();
      }

      if let Some(step) = self.reattach().await? {
        return Ok(step);
      }
    }
  }

  // Waits one pace, or fails where the agency has not answered for the policy's while since the cut.
  async fn waited(&mut self, what: &str, why: &PortFailure) -> Result<(), Failure> {
    let since = *self.cut_since.get_or_insert_with(Instant::now);

    if since.elapsed() >= self.bound {
      return Err(Failure::Transport(format!(
        "the agency did not answer for session {}'s send while it was re-attached to ({what}: {why})",
        self.session
      )));
    }

    tokio::time::sleep(self.pace).await;

    Ok(())
  }

  // The events the agency kept since the last one heard, read page after page; a page that cannot be read is
  // asked again while the agency is not there, and passed over where the agency answered it otherwise. The send's
  // end where one of them is it.
  async fn kept_end(&mut self) -> Result<Option<Step>, Failure> {
    loop {
      let call = self.agency.kept_events(self.mark);
      let page = match answered_within(self.answer, "the agency's kept events", call).await {
        Ok(page) => page,
        Err(why) if unreachable(&why) => {
          self.waited("its kept events", &why).await?;
          continue;
        }
        Err(why) => {
          eprintln!("session {}: the events the agency kept were not read: {why}", self.session);
          return Ok(None);
        }
      };
      let more = page.more && !page.items.is_empty();

      for event in page.items {
        if let Some(step @ Step::Ended(_)) = self.heard(&event) {
          self.cut_since = None;

          return Ok(Some(step));
        }
      }

      if !more {
        return Ok(None);
      }
    }
  }

  // One re-attachment: the stream opened again, the events kept since the mark read, and the run's output read.
  // Its end where it ended; nothing where it runs on; word that no run of the session was named where none was.
  async fn reattach(&mut self) -> Result<Option<Step>, Failure> {
    self.cut();

    let stream = loop {
      match answered_within(self.answer, "the agency's events", self.agency.events(self.kinds)).await {
        Ok(stream) => break stream,
        Err(why) => self.waited("its events", &why).await?,
      }
    };

    self.stream = Some(stream);

    if let Some(step) = self.kept_end().await? {
      return Ok(Some(step));
    }

    let Some(run) = self.run() else {
      self.cut_since = None;

      return Ok(Some(Step::Unnamed));
    };

    loop {
      match answered_within(self.answer, "the run's output", self.agency.output(&self.session)).await {
        // The read says the run ended and carries no end of it; its end is the event's, which the agency no
        // longer keeps. A send whose answer was never read fails, uncounted, rather than be taken as answered.
        Ok(read) if read.ended() || (!read.run.is_empty() && read.run != run) => {
          // The agency tells a run ended only once its end is published, so the end the first reading missed
          // stands in the events kept by now.
          if let Some(step) = self.kept_end().await? {
            return Ok(Some(step));
          }

          return Err(Failure::Transport(format!(
            "session {}'s run {run} ended with no end the agency still keeps",
            self.session
          )));
        }
        // A run that runs on is told as what it waits for now, since a `session.changed` the cut swallowed would
        // otherwise leave a wait standing on its picture, or none where one began.
        Ok(read) => {
          self.cut_since = None;
          println!("session {}: re-attached to run {run}, which runs on", self.session);

          return Ok(Some(Step::Event(Event {
            kind: "session.changed".to_owned(),
            data: json!({ "session": self.session, "run": run, "waiting": read.waiting }),
            id: None,
            at: None,
          })));
        }
        Err(why) if unreachable(&why) => self.waited("its output", &why).await?,
        Err(why) => {
          return Err(Failure::Transport(format!(
            "the agency holds no record of session {}'s run {run}: {why}",
            self.session
          )));
        }
      }
    }
  }
}

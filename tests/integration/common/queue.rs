//! What the receiver's own route tests stand on (`docs/api.md`, 「The wire」): the receiver's
//! routes standing as one router over a scratch schema and a data root of the test's own, asked one request at
//! a time with no listener, and a recording instruction pass so a test can see that queuing a row woke a round.

use std::sync::{Arc, Mutex};

use axum::{
  Router,
  body::{Body, to_bytes},
  extract::Request,
  http::StatusCode,
  response::Response,
};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use tempfile::tempdir;
use tower::ServiceExt;

use crate::integration::common::Scratch;
use crate::integration::common::units::{AGENT, StandInChat, Standing, registration, standing};
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::receiver::{Pass, Receiver};
use bmo_receiver::relations;
use bmo_receiver::routes::{Bearers, routes};

/// The token a test asks with: the console relay's own credential, which every route takes.
pub const TOKEN: &str = "fixture";

/// The receiver's own token, which every shell of the machine holds and the routes that file a person's words
/// refuse.
pub const RECEIVER_TOKEN: &str = "receiver-fixture";

/// The bearers a test's routes answer behind: the receiver's own token, and the one named as the console relay's.
pub fn as_console(console: &str) -> Bearers {
  Bearers::new(RECEIVER_TOKEN).console(Some(console))
}

/// The instruction pass, keeping how many times it was asked to hand the rows over at once.
pub struct Kicked(pub Mutex<usize>);

impl Pass for Kicked {
  fn kick(&self) {
    let mut held = self.0.lock().unwrap();

    *held += 1;
  }

  fn riders<'a>(&'a self, _agent: &'a str, _chat_id: i64) -> BoxFuture<'a, ()> {
    Box::pin(async {})
  }
}

impl Kicked {
  pub fn times(&self) -> usize {
    *self.0.lock().unwrap()
  }
}

/// The receiver's routes standing for a test: the router, the data root it writes under, the units it reaches
/// and the pass it kicks.
pub struct Front {
  pub routes: Router,
  pub data: tempfile::TempDir,
  pub standing: Standing,
  pub kicked: Arc<Kicked>,
}

/// The room named a supervisor `leader` owns, the agency registering it beside the default answerer, so `leader`
/// leads the room (docs/receiver.md, 「Who governs a room」).
pub async fn led_by(front: &Front, room: i64, leader: i64) {
  named_owned(front, room, "ownerAccount", leader).await;
}

/// The room named a supervisor the agency files under the organisation unit `unit`, so the unit leads the room.
pub async fn led_by_unit(front: &Front, room: i64, unit: i64) {
  named_owned(front, room, "ownerUnit", unit).await;
}

// The room named the supervisor `agent-l`, its registration naming `owner` under the field given.
async fn named_owned(front: &Front, room: i64, field: &str, owner: i64) {
  let mut owned = registration("agent-l", "Agent L", vec!["agent-l"], None);

  owned.row.insert(field.to_owned(), json!(owner));
  // The default answerer holds no messenger account here, so who leads the room is read off its records alone.
  let mut default = registration(AGENT, "Agent A", vec!["agent-a"], None);

  default.row.insert("accounts".to_owned(), json!([]));
  front.standing.agency.registering(vec![default, owned]);
  front.standing.receiver.forget_agents();

  // The agency writes the supervisor's owner tuple into the relation store, as it registers it.
  let subject = if field == "ownerUnit" { relations::unit(owner) } else { relations::user(owner) };

  front.standing.web.relating(relations::tuple(
    subject,
    relations::OWNER,
    relations::supervisor("agent-l"),
  ));

  let (status, named) =
    put(front, &format!("/rooms/{room}/supervisors"), json!({ "supervisors": ["agent-l"] })).await;

  assert_eq!(status, StatusCode::OK, "{named}");
}

/// The front standing as the receiver for an owner, on roots of its own and no chat service.
pub async fn stood(scratch: &Scratch, owner: i64) -> Front {
  stood_on(scratch, owner, vec![]).await
}

/// The same, on the chat services a test needs the rooms to stand on.
pub async fn stood_on(scratch: &Scratch, _owner: i64, chats: Vec<Arc<StandInChat>>) -> Front {
  stood_holding(scratch, chats, |receiver| receiver).await
}

/// The same front, judging by the receiver's own wake, for a test of whom a room's words reach.
pub async fn stood_waking(scratch: &Scratch, chats: Vec<Arc<StandInChat>>) -> Front {
  stood_holding(scratch, chats, |receiver| {
    receiver.with_wake(Arc::new(bmo_receiver::receiver::wake::Waking))
  })
  .await
}

/// The same front, with the listings of a chat service kept for `spans` rather than the spans the policy sets: a
/// test of what is read beside the call (`docs/receiver.md`, 「A listing is read beside the call」).
pub async fn stood_keeping_for(
  scratch: &Scratch,
  chats: Vec<Arc<StandInChat>>,
  spans: bmo_receiver::listings::Spans,
) -> Front {
  stood_holding(scratch, chats, move |receiver| receiver.keeping_listings_for(spans.clone())).await
}

/// The same front, waiting `wait` for the number of a send on its way rather than the policy's span.
pub async fn stood_waiting_for_echoes(
  scratch: &Scratch,
  chats: Vec<Arc<StandInChat>>,
  wait: std::time::Duration,
) -> Front {
  stood_holding(scratch, chats, move |receiver| receiver.waiting_for_echoes(wait)).await
}

async fn stood_holding(
  scratch: &Scratch,
  chats: Vec<Arc<StandInChat>>,
  holding: impl FnOnce(Receiver) -> Receiver,
) -> Front {
  let data = tempdir().unwrap();
  let mut standing = standing(scratch.db(), DataRoot::new(data.path()), chats);
  let receiver = holding(standing.receiver.clone());

  // The receiver a test reaches through the front is the one the routes answer behind, spans and all.
  standing.receiver = receiver;

  front_of(data, standing)
}

/// The front over a standing of the test's own.
pub fn front_of(data: tempfile::TempDir, standing: Standing) -> Front {
  let receiver = standing.receiver.clone();

  let kicked = Arc::new(Kicked(Mutex::default()));

  receiver.hold_pass(kicked.clone());

  Front {
    routes: routes(receiver.clone(), as_console(TOKEN)),
    data,
    standing,
    kicked,
  }
}

impl Front {
  /// The receiver the routes answer behind.
  pub fn receiver(&self) -> Receiver {
    self.standing.receiver.clone()
  }

  /// The chat services' hand-over routes of the same receiver, served by the base library's own router behind the
  /// receiver's token, beside the front a test keeps asking.
  pub fn handover_routes(&self) -> Router {
    bmo_receiver::receiver::handover::routes(self.receiver(), TOKEN)
  }

  /// The same front asked on the chat services' hand-over routes, served by the base library's own router behind
  /// the receiver's token.
  pub fn handovers(self) -> Front {
    Front {
      routes: self.handover_routes(),
      data: self.data,
      standing: self.standing,
      kicked: self.kicked,
    }
  }
}

/// A JSON body posted to the front with the token; the status and the JSON answered.
pub async fn post(front: &Front, path: &str, body: Value) -> (StatusCode, Value) {
  posted_to(front.routes.clone(), path, body).await
}

/// A JSON body posted to routes with the token; the status and the JSON answered.
pub async fn posted_to(routes: Router, path: &str, body: Value) -> (StatusCode, Value) {
  let answer = routes
    .oneshot(
      Request::post(path)
        .header("authorization", format!("Bearer {TOKEN}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap(),
    )
    .await
    .unwrap();

  read(answer).await
}

/// A GET asked of the front with the token.
pub async fn get(front: &Front, path: &str) -> (StatusCode, Value) {
  let answer = front
    .routes
    .clone()
    .oneshot(
      Request::get(path)
        .header("authorization", format!("Bearer {TOKEN}"))
        .body(Body::empty())
        .unwrap(),
    )
    .await
    .unwrap();

  read(answer).await
}

/// A GET asked of the front with the token and the headers given, its response as it came, for a route answering
/// bytes.
pub async fn fetched(front: &Front, path: &str, headers: &[(&str, &str)]) -> Response {
  let asked = headers.iter().fold(
    Request::get(path).header("authorization", format!("Bearer {TOKEN}")),
    |asked, (name, value)| asked.header(*name, *value),
  );

  front.routes.clone().oneshot(asked.body(Body::empty()).unwrap()).await.unwrap()
}

/// A DELETE asked of the front with the token.
pub async fn remove(front: &Front, path: &str) -> (StatusCode, Value) {
  let answer = front
    .routes
    .clone()
    .oneshot(
      Request::delete(path)
        .header("authorization", format!("Bearer {TOKEN}"))
        .body(Body::empty())
        .unwrap(),
    )
    .await
    .unwrap();

  read(answer).await
}

/// A PUT asked of the front with the token.
/// A call carrying the console relay's `Owner-Key`, naming the account that acts.
pub async fn keyed(
  front: &Front,
  account: i64,
  method: &str,
  path: &str,
  body: Option<Value>,
) -> (StatusCode, Value) {
  let built = Request::builder()
    .method(method)
    .uri(path)
    .header("authorization", format!("Bearer {TOKEN}"))
    .header("owner-key", account.to_string());
  let request = match body {
    Some(body) => built.header("content-type", "application/json").body(Body::from(body.to_string())),
    None => built.body(Body::empty()),
  };
  let answer = front.routes.clone().oneshot(request.unwrap()).await.unwrap();

  read(answer).await
}

/// A room added on a chat service by the owner's account, the adder the console relay names as `Owner-Key`.
pub async fn added_room(front: &Front, body: Value) -> (StatusCode, Value) {
  added_room_by(front, super::units::OWNERS_ACCOUNT, body).await
}

/// A room added through `POST /rooms` by the account `adder`, the relay's `Owner-Key`, which comes to own it.
pub async fn added_room_by(front: &Front, adder: i64, body: Value) -> (StatusCode, Value) {
  keyed(front, adder, "POST", "/rooms", Some(body)).await
}

pub async fn put(front: &Front, path: &str, body: Value) -> (StatusCode, Value) {
  let answer = front
    .routes
    .clone()
    .oneshot(
      Request::put(path)
        .header("authorization", format!("Bearer {TOKEN}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap(),
    )
    .await
    .unwrap();

  read(answer).await
}

/// A PATCH asked of the front with the token.
pub async fn patch(front: &Front, path: &str, body: Value) -> (StatusCode, Value) {
  let answer = front
    .routes
    .clone()
    .oneshot(
      Request::patch(path)
        .header("authorization", format!("Bearer {TOKEN}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap(),
    )
    .await
    .unwrap();

  read(answer).await
}

/// The warmer's hook posted with no header at all, the token standing in the URL it registers.
pub async fn pinged(front: &Front, path: &str, body: Value) -> (StatusCode, Value) {
  let answer = front
    .routes
    .clone()
    .oneshot(Request::post(path).body(Body::from(body.to_string())).unwrap())
    .await
    .unwrap();

  read(answer).await
}

/// A response's status and JSON body.
pub async fn read(answer: Response) -> (StatusCode, Value) {
  let status = answer.status();
  let written = to_bytes(answer.into_body(), usize::MAX).await.unwrap();

  (status, serde_json::from_slice(&written).unwrap_or(Value::Null))
}

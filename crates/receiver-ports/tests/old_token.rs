//! A call made under the receiver's key to a unit that has not taken keys yet: refused with 401 or 403, it is made
//! once more under the old token and that answer stands. Each case runs against a stand-in that answers by the
//! bearer it is given and records every bearer it saw.

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use bmo_chat_client::ClientFailure;
use receiver_ports::chat::ChatServices;
use receiver_ports::holders::{Holders, HttpHolders};
use receiver_ports::http::Nothing;
use receiver_ports::warmer::{HttpWarmer, Warmer};
use receiver_ports::{Caller, Peer, PortFailure};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use crate::stand_in::Done;

const KEY: &str = "KEY-SECRET-1111";
const OLD: &str = "OLD-SECRET-2222";

// What one request came with, as the stand-in saw it.
#[derive(Clone, Debug, PartialEq)]
struct Seen {
  route: String,
  bearer: Option<String>,
  body: Option<Value>,
}

struct Rule {
  accepts: BTreeSet<String>,
  refuses_with: StatusCode,
  seen: Mutex<Vec<Seen>>,
}

// A stand-in unit that takes only the tokens it is given and answers every other bearer with `refuses_with`.
struct Unit {
  rule: Arc<Rule>,
  base: String,
  server: JoinHandle<()>,
}

async fn take(
  State(rule): State<Arc<Rule>>,
  method: Method,
  uri: Uri,
  headers: HeaderMap,
  body: Bytes,
) -> Response {
  let bearer = headers
    .get(header::AUTHORIZATION)
    .and_then(|value| value.to_str().ok())
    .and_then(|value| value.strip_prefix("Bearer "))
    .map(str::to_owned);
  let route = format!("{method} {}", uri.path());

  rule.seen.lock().unwrap().push(Seen {
    route: route.clone(),
    bearer: bearer.clone(),
    body: serde_json::from_slice(&body).ok(),
  });

  if !bearer.is_some_and(|bearer| rule.accepts.contains(&bearer)) {
    return (rule.refuses_with, axum::Json(json!({ "code": "unauthorized", "error": "no" })))
      .into_response();
  }

  let answer = match route.as_str() {
    "GET /health" => json!({ "ready": true, "reason": null, "version": "0.1.0" }),
    _ => json!({ "ok": true, "holdings": [], "id": 1, "name": "receiver", "url": "u", "createdAt": 1 }),
  };

  axum::Json(answer).into_response()
}

impl Unit {
  async fn taking(accepts: &[&str], refuses_with: u16) -> Self {
    let rule = Arc::new(Rule {
      accepts: accepts.iter().map(|token| (*token).to_owned()).collect(),
      refuses_with: StatusCode::from_u16(refuses_with).unwrap(),
      seen: Mutex::default(),
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let app = Router::new().fallback(take).with_state(rule.clone());
    let server = tokio::spawn(async move {
      axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .await
        .unwrap();
    });

    Self { rule, base, server }
  }

  // The receiver's peer for the unit: under the key, with `old` held for the retry.
  fn under_key(&self, old: Option<&str>) -> Peer {
    Peer {
      base: self.base.clone(),
      token: KEY.to_owned(),
      old_token: old.map(str::to_owned),
    }
  }

  fn bearers(&self) -> Vec<Option<String>> {
    self.rule.seen.lock().unwrap().iter().map(|seen| seen.bearer.clone()).collect()
  }

  fn seen(&self) -> Vec<Seen> {
    self.rule.seen.lock().unwrap().clone()
  }
}

impl Drop for Unit {
  fn drop(&mut self) {
    self.server.abort();
  }
}

fn bearers(tokens: &[&str]) -> Vec<Option<String>> {
  tokens.iter().map(|token| Some((*token).to_owned())).collect()
}

#[tokio::test]
async fn a_unit_on_its_old_release_refusing_the_key_is_called_once_more_under_the_old_token() {
  for refusal in [401, 403] {
    let unit = Unit::taking(&[OLD], refusal).await;
    let caller = Caller::new(&unit.under_key(Some(OLD)));
    let body = json!({ "room": 7, "words": "hello" });

    let done: Done = caller.post(&["ping"], &body).await.unwrap();

    assert!(done.ok);
    assert_eq!(unit.bearers(), bearers(&[KEY, OLD]), "refused with {refusal}");
    assert!(
      unit
        .seen()
        .iter()
        .all(|seen| seen.route == "POST /ping" && seen.body.as_ref() == Some(&body)),
      "the same request, body included, is made again"
    );
  }
}

#[tokio::test]
async fn a_unit_that_takes_the_key_is_called_once_and_never_under_the_old_token() {
  let unit = Unit::taking(&[KEY], 401).await;
  let caller = Caller::new(&unit.under_key(Some(OLD)));

  assert!(caller.post::<Done>(&["ping"], &Nothing {}).await.unwrap().ok);
  assert!(caller.get::<Done>(&["ping"], &[]).await.unwrap().ok);

  assert_eq!(unit.bearers(), bearers(&[KEY, KEY]));
}

#[tokio::test]
async fn a_unit_refusing_both_credentials_has_its_refusal_returned_after_two_tries_and_no_third() {
  for refusal in [401, 403] {
    let unit = Unit::taking(&[], refusal).await;
    let caller = Caller::new(&unit.under_key(Some(OLD)));

    let failure = caller.post::<Done>(&["ping"], &Nothing {}).await.unwrap_err();

    assert_eq!(failure.status(), Some(refusal), "{failure}");
    assert_eq!(unit.bearers(), bearers(&[KEY, OLD]));
  }
}

#[tokio::test]
async fn with_no_old_token_the_refusal_stands_after_one_try() {
  let unit = Unit::taking(&[OLD], 401).await;

  for old in [None, Some(""), Some("  "), Some(KEY)] {
    let failure = Caller::new(&unit.under_key(old))
      .post::<Done>(&["ping"], &Nothing {})
      .await
      .unwrap_err();

    assert_eq!(failure.status(), Some(401));
  }

  assert_eq!(
    unit.bearers(),
    bearers(&[KEY, KEY, KEY, KEY]),
    "one try each, never under the old token"
  );
}

#[tokio::test]
async fn an_answer_that_is_no_refusal_of_the_credential_is_not_retried() {
  // The stand-in refuses the key with 404 here, which says nothing of the credential.
  let unit = Unit::taking(&[OLD], 404).await;
  let failure = Caller::new(&unit.under_key(Some(OLD)))
    .post::<Done>(&["ping"], &Nothing {})
    .await
    .unwrap_err();

  assert_eq!(failure.status(), Some(404));
  assert_eq!(unit.bearers(), bearers(&[KEY]));
}

#[tokio::test]
async fn an_event_stream_is_retried_when_it_is_connected() {
  let unit = Unit::taking(&[OLD], 403).await;
  let caller = Caller::new(&unit.under_key(Some(OLD)));

  let opened = caller.open(&["events"], &[("after", "3".to_owned())]).await.unwrap();

  assert!(opened.status().is_success());
  assert_eq!(unit.bearers(), bearers(&[KEY, OLD]));
}

#[tokio::test]
async fn a_one_shot_send_that_would_be_lost_is_retried_the_same_way() {
  let unit = Unit::taking(&[OLD], 401).await;

  HttpWarmer::new(&unit.under_key(Some(OLD)))
    .register("receiver", "http://r/ping")
    .await
    .unwrap();

  assert_eq!(unit.bearers(), bearers(&[KEY, OLD]));
}

#[tokio::test]
async fn a_declared_holder_is_retried_under_the_old_token_of_the_unit_at_its_origin() {
  let unit = Unit::taking(&[OLD], 403).await;
  let holders = HttpHolders::new(vec![unit.under_key(Some(OLD))]);

  holders.holdings(&format!("{}/", unit.base), -7).await.unwrap();

  assert_eq!(unit.bearers(), bearers(&[KEY, OLD]));
}

#[tokio::test]
async fn a_chat_service_refusing_the_key_is_called_once_more_under_the_old_token() {
  for (accepts, expected) in [(OLD, vec![KEY, OLD]), (KEY, vec![KEY])] {
    let unit = Unit::taking(&[accepts], 401).await;
    let chats = ChatServices::from_peers(
      &BTreeMap::from([("road-a".to_owned(), unit.under_key(Some(OLD)))]),
      &std::env::temp_dir(),
    );

    assert!(chats.road("road-a").unwrap().health().await.unwrap().ready);
    assert_eq!(unit.bearers(), bearers(&expected));
  }
}

#[tokio::test]
async fn a_chat_service_refusing_both_returns_the_refusal_and_one_with_no_old_token_is_tried_once() {
  let both = Unit::taking(&[], 403).await;
  let chats = ChatServices::from_peers(
    &BTreeMap::from([("road-a".to_owned(), both.under_key(Some(OLD)))]),
    &std::env::temp_dir(),
  );
  let failure = chats.road("road-a").unwrap().health().await.unwrap_err();

  assert!(matches!(failure, ClientFailure::Answered { status: 403, .. }), "{failure:?}");
  assert_eq!(both.bearers(), bearers(&[KEY, OLD]));

  let alone = Unit::taking(&[OLD], 401).await;
  let chats = ChatServices::from_peers(
    &BTreeMap::from([("road-a".to_owned(), alone.under_key(None))]),
    &std::env::temp_dir(),
  );
  let failure = chats.road("road-a").unwrap().health().await.unwrap_err();

  assert!(matches!(failure, ClientFailure::Answered { status: 401, .. }), "{failure:?}");
  assert_eq!(alone.bearers(), bearers(&[KEY]));
}

#[tokio::test]
async fn neither_credential_is_shown_by_a_peer_a_caller_or_a_failure() {
  let unit = Unit::taking(&[], 401).await;
  let peer = unit.under_key(Some(OLD));
  let caller = Caller::new(&peer);
  let failure = caller.post::<Done>(&["ping"], &Nothing {}).await.unwrap_err();
  let shown = format!("{peer:?} {caller:?} {failure} {failure:?}");

  assert!(matches!(failure, PortFailure::Answered { status: 401, .. }));
  assert!(!shown.contains(KEY) && !shown.contains(OLD), "{shown}");
}

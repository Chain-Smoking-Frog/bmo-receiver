//! A unit calling the receiver under a key of its own (docs/receiver.md, 「Who may call the receiver」): the account
//! service is asked whether the unit the key belongs to holds the relation the route's kind of object needs, a key it
//! does not hold it for is refused 403, a service that does not answer 503, and the relations the receiver's design
//! holds are declared to it as the service starts and written for an agent that answers in a room.

use std::time::Duration;

use axum::{
  Router,
  body::{Body, to_bytes},
  extract::Request,
  http::StatusCode,
};
use bmo_receiver::relations;
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::integration::common::Scratch;
use crate::integration::common::queue::{Front, RECEIVER_TOKEN, led_by, stood};
use crate::integration::common::units::{AGENT, OWNER};

// The unit the key belongs to and the key it carries.
const UNIT: &str = "agent-b";
const KEY: &str = "key-of-agent-b";

// A room and the account that leads it.
const ROOM: i64 = 4001;
const LEADER: i64 = 91;

// The account a call acts for.
const PERSON: i64 = 5;

async fn bench() -> (Scratch, Front) {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  front.standing.web.keying(KEY, UNIT);

  (scratch, front)
}

// A request asked of routes under a bearer, with the headers given and an empty JSON body where the method has one.
async fn under(
  routes: &Router,
  bearer: &str,
  method: &str,
  path: &str,
  headers: &[(&str, &str)],
) -> (StatusCode, Value) {
  let mut request = Request::builder()
    .method(method)
    .uri(path)
    .header("authorization", format!("Bearer {bearer}"))
    .header("content-type", "application/json");

  for (name, value) in headers {
    request = request.header(*name, *value);
  }

  let body = if method == "GET" { Body::empty() } else { Body::from("{}") };
  let answer = routes.clone().oneshot(request.body(body).unwrap()).await.unwrap();
  let status = answer.status();
  let bytes = to_bytes(answer.into_body(), usize::MAX).await.unwrap();

  (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn code(body: &Value) -> &str {
  body.get("code").and_then(Value::as_str).unwrap_or_default()
}

// Whether the key was let in: the route stands, and neither its credential nor what it holds is refused.
fn let_in(status: StatusCode, body: &Value) -> bool {
  status != StatusCode::NOT_FOUND
    && status != StatusCode::UNAUTHORIZED
    && !(status == StatusCode::FORBIDDEN && code(body) == "forbidden")
}

#[tokio::test]
async fn a_key_the_account_service_does_not_know_or_holds_no_relation_for_is_refused_403() {
  let (_scratch, front) = bench().await;

  for bearer in [KEY, "a-key-nobody-holds"] {
    let (status, body) = under(&front.routes, bearer, "GET", "/health", &[]).await;

    assert_eq!((status, code(&body)), (StatusCode::FORBIDDEN, "forbidden"), "{bearer}: {body}");
  }

  assert_eq!(
    under(&front.routes, RECEIVER_TOKEN, "GET", "/health", &[]).await.0,
    StatusCode::OK,
    "the receiver's own token is taken as before"
  );
}

#[tokio::test]
async fn a_key_the_design_declared_is_let_in_for_the_kind_of_object_the_route_is_about_and_no_other() {
  let (_scratch, front) = bench().await;
  let web = &front.standing.web;

  web.granting(UNIT, "viewer", "receiver/health:root");
  web.granting(UNIT, "viewer", "receiver/room:*");

  let (status, body) = under(&front.routes, KEY, "GET", "/health", &[]).await;

  assert!(let_in(status, &body), "{status} {body}");

  let (status, body) = under(&front.routes, KEY, "GET", "/rooms", &[]).await;

  assert!(let_in(status, &body), "a read of rooms: {status} {body}");

  for (method, path) in [
    ("PUT", "/rooms/7/title"),
    ("POST", "/instructions"),
    ("PUT", "/room-holders/holder-a"),
    ("POST", "/events"),
    ("POST", "/hooks/room-title"),
    ("POST", "/rooms/7/read-marks"),
    ("POST", "/sends"),
    ("GET", "/acting-account"),
    ("GET", "/supervisors/agent-a/rooms"),
    ("POST", "/rooms/7/words"),
    ("DELETE", "/accounts/7"),
  ] {
    let (status, body) = under(&front.routes, KEY, method, path, &[]).await;

    assert_eq!(
      (status, code(&body)),
      (StatusCode::FORBIDDEN, "forbidden"),
      "{method} {path} needs a relation the unit does not hold: {body}"
    );
  }

  web.granting(UNIT, "editor", "receiver/room:*");

  let (status, body) = under(&front.routes, KEY, "PUT", "/rooms/7/title", &[]).await;

  assert!(let_in(status, &body), "a write of a room under the editor relation: {status} {body}");
}

#[tokio::test]
async fn an_account_service_that_does_not_answer_refuses_the_key_503_and_lets_nothing_in() {
  let (_scratch, front) = bench().await;

  front.standing.web.granting(UNIT, "viewer", "receiver/health:root");
  front.standing.web.going_down();

  let (status, body) = under(&front.routes, KEY, "GET", "/health", &[]).await;

  assert_eq!((status, code(&body)), (StatusCode::SERVICE_UNAVAILABLE, "not-ready"), "{body}");
}

#[tokio::test]
async fn an_account_made_after_the_start_is_acted_for_once_its_identity_is_asked() {
  let (_scratch, front) = bench().await;
  let web = &front.standing.web;
  let acting = [("Owner-Key", "5")];

  web.granting(UNIT, "viewer", "receiver/health:root");
  web.granting(UNIT, "act_for", "receiver/user:*");

  let (status, body) = under(&front.routes, KEY, "GET", "/health", &acting).await;

  assert_eq!((status, code(&body)), (StatusCode::FORBIDDEN, "forbidden"), "{body}");

  let path = format!("/accounts/{PERSON}/identity");
  let (status, body) = under(&front.routes, RECEIVER_TOKEN, "PUT", &path, &[]).await;

  assert_eq!(status, StatusCode::OK, "{body}");

  let (status, body) = under(&front.routes, KEY, "GET", "/health", &acting).await;

  assert!(let_in(status, &body), "{status} {body}");
}

#[tokio::test]
async fn a_call_that_names_the_account_it_acts_for_needs_the_unit_to_act_for_them_and_them_to_hold_it() {
  let (_scratch, front) = bench().await;
  let web = &front.standing.web;
  let acting = [("Owner-Key", "5")];

  web.granting(UNIT, "viewer", "receiver/health:root");

  assert!(
    let_in(under(&front.routes, KEY, "GET", "/health", &[]).await.0, &Value::Null),
    "no account named"
  );

  let (status, body) = under(&front.routes, KEY, "GET", "/health", &acting).await;

  assert_eq!(
    (status, code(&body)),
    (StatusCode::FORBIDDEN, "forbidden"),
    "the unit acts for no one: {body}"
  );

  web.granting(UNIT, "act_for", "receiver/user:*");

  let (status, body) = under(&front.routes, KEY, "GET", "/health", &acting).await;

  assert_eq!(
    (status, code(&body)),
    (StatusCode::FORBIDDEN, "forbidden"),
    "the account holds nothing of its own: {body}"
  );

  web.relating(relations::tuple(relations::user(PERSON), relations::OWNER, relations::person(PERSON)));

  let (status, body) = under(&front.routes, KEY, "GET", "/health", &acting).await;

  assert!(let_in(status, &body), "{status} {body}");

  let (status, body) =
    under(&front.routes, KEY, "GET", &format!("/health?account={}", PERSON + 1), &[]).await;

  assert_eq!(
    (status, code(&body)),
    (StatusCode::FORBIDDEN, "forbidden"),
    "an account named in the query is judged as one in the header: {body}"
  );
}

#[tokio::test]
async fn a_write_under_a_key_acts_as_the_unit_where_it_names_no_account_and_for_the_account_where_it_names_one()
 {
  let (_scratch, front) = bench().await;
  let web = &front.standing.web;
  let path = format!("/rooms/{ROOM}/title");

  web.granting(UNIT, "editor", "receiver/room:*");

  let (status, body) = under(&front.routes, KEY, "PUT", &path, &[]).await;

  assert!(let_in(status, &body), "the unit holds editor on every room: {status} {body}");

  let (status, body) = under(&front.routes, KEY, "PUT", &format!("{path}?by={PERSON}"), &[]).await;

  assert_eq!(
    (status, code(&body)),
    (StatusCode::FORBIDDEN, "forbidden"),
    "an account named in the query is acted for or refused: {body}"
  );

  web.granting(UNIT, "act_for", &format!("receiver/user:{PERSON}"));
  web.relating(relations::tuple(relations::user(PERSON), relations::OWNER, relations::person(PERSON)));

  let (status, body) = under(&front.routes, KEY, "PUT", &format!("{path}?by={PERSON}"), &[]).await;

  assert!(
    let_in(status, &body),
    "acting for the account, as one the unit acts for: {status} {body}"
  );
}

#[tokio::test]
async fn the_routes_that_file_a_persons_words_take_a_key_only_where_the_unit_holds_the_relation_on_words() {
  let (_scratch, front) = bench().await;
  let web = &front.standing.web;

  web.granting(UNIT, "editor", "receiver/room:*");

  for (method, path) in [
    ("POST", "/rooms/7/words"),
    ("POST", "/rooms/7/word-files"),
    ("PATCH", "/rooms/7/messages/21"),
    ("POST", "/rooms/7/messages/21/forwards"),
    ("POST", "/rooms/7/live-turns"),
    ("PUT", "/rooms/7/live-turns/21/said"),
  ] {
    let (status, body) = under(&front.routes, KEY, method, path, &[]).await;

    assert_eq!(
      (status, code(&body)),
      (StatusCode::FORBIDDEN, "forbidden"),
      "{method} {path} under the room relation alone: {body}"
    );
  }

  web.granting(UNIT, "editor", "receiver/words:*");

  for (method, path) in [("POST", "/rooms/7/words"), ("PATCH", "/rooms/7/messages/21")] {
    let (status, body) = under(&front.routes, KEY, method, path, &[]).await;

    assert!(
      let_in(status, &body),
      "{method} {path} under the words relation is read: {status} {body}"
    );
  }

  assert_eq!(
    under(&front.routes, RECEIVER_TOKEN, "POST", "/rooms/7/words", &[]).await.0,
    StatusCode::FORBIDDEN,
    "the receiver's own token still files no one's words"
  );
}

#[tokio::test]
async fn the_warmer_ping_takes_a_key_in_the_bearer_or_the_query_where_the_unit_holds_the_hook_relation() {
  let (_scratch, front) = bench().await;
  let ping = json!({ "consumerName": "receiver", "targetName": "chat-touch", "subjectName": AGENT, "dueAt": 0, "boundMs": 1 });
  let ask = |query: &str, bearer: Option<&str>| {
    let mut request =
      Request::post(format!("/warmer/ping{query}")).header("content-type", "application/json");

    if let Some(bearer) = bearer {
      request = request.header("authorization", format!("Bearer {bearer}"));
    }

    let routes = front.routes.clone();
    let body = Body::from(ping.to_string());

    async move { routes.oneshot(request.body(body).unwrap()).await.unwrap().status() }
  };

  assert_eq!(ask("?token=", Some(KEY)).await, StatusCode::FORBIDDEN, "a key holding nothing");
  assert_eq!(ask("", None).await, StatusCode::UNAUTHORIZED, "no credential at all");
  assert_eq!(
    ask(&format!("?token={RECEIVER_TOKEN}"), None).await,
    StatusCode::OK,
    "the old token in the query"
  );

  front.standing.web.granting(UNIT, "editor", "receiver/hook:*");

  assert_eq!(ask("", Some(KEY)).await, StatusCode::OK, "the key in the bearer");
  assert_eq!(ask(&format!("?token={KEY}"), None).await, StatusCode::OK, "the key in the query");
  assert_eq!(
    ask("?token=another", None).await,
    StatusCode::FORBIDDEN,
    "a key the service does not know"
  );
}

#[tokio::test]
async fn a_chat_service_calls_the_hand_over_routes_under_its_key_where_it_holds_the_chat_relation() {
  let (_scratch, front) = bench().await;
  let routes = front.handover_routes();

  let (status, _) = under(&routes, KEY, "GET", "/chat/rooms", &[]).await;

  assert_eq!(status, StatusCode::FORBIDDEN, "a key holding nothing");

  front.standing.web.granting(UNIT, "viewer", "receiver/chat:*");

  let (status, body) = under(&routes, KEY, "GET", "/chat/rooms", &[]).await;

  assert!(let_in(status, &body), "a read under the viewer relation: {status} {body}");

  let (status, _) = under(&routes, KEY, "POST", "/chat/typing-marks", &[]).await;

  assert_eq!(status, StatusCode::FORBIDDEN, "a write needs the editor relation");

  front.standing.web.granting(UNIT, "editor", "receiver/chat:*");

  let (status, body) = under(&routes, KEY, "POST", "/chat/typing-marks", &[]).await;

  assert!(let_in(status, &body), "a write under the editor relation: {status} {body}");

  let (status, _) = under(&routes, KEY, "GET", "/chat/rooms", &[("Acting-Account", "5")]).await;

  assert_eq!(status, StatusCode::FORBIDDEN, "a person the unit does not act for");
}

#[tokio::test]
async fn a_key_in_standalone_mode_is_no_credential() {
  let (_scratch, front) = bench().await;
  let standalone = front.receiver().in_platform_mode(bmo_receiver::platform_mode::PlatformMode::Standalone);
  let routes = bmo_receiver::routes::routes(standalone, RECEIVER_TOKEN);

  front.standing.web.granting(UNIT, "viewer", "receiver/health:root");

  assert_eq!(under(&routes, KEY, "GET", "/health", &[]).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_designed_relations_are_declared_under_the_receivers_key_and_a_refusal_is_the_error() {
  let (_scratch, front) = bench().await;
  let receiver = front.receiver();
  let declared = bmo_receiver::designed::declare(&receiver, "receivers-key", Duration::ZERO)
    .await
    .unwrap();
  let lines = bmo_receiver::designed::lines().unwrap();

  assert_eq!(declared, lines.len());
  assert_eq!(*front.standing.web.declared.lock().unwrap(), vec![lines]);

  *front.standing.web.declaration_refused.lock().unwrap() = Some(400);

  let refused = bmo_receiver::designed::declare(&receiver, "receivers-key", Duration::ZERO)
    .await
    .unwrap_err();

  assert!(refused.contains("400"), "{refused}");
}

#[tokio::test]
async fn an_agent_that_answers_in_a_room_is_written_its_member_and_a_room_nobody_leads_is_the_platforms() {
  let (_scratch, front) = bench().await;
  let web = &front.standing.web;

  led_by(&front, ROOM, LEADER).await;

  let member = relations::tuple(relations::agent("agent-l"), relations::MEMBER, relations::room(ROOM));

  assert!(
    web.relations.lock().unwrap().contains(&member),
    "the agent the room names is its member"
  );

  let ownerless = ROOM + 1;

  relations::room_synced(&front.receiver(), ownerless).await.unwrap();

  assert!(
    web.relations.lock().unwrap().contains(&relations::tuple(
      relations::SYSTEM,
      relations::OWNER,
      relations::room(ownerless)
    )),
    "no account and no unit leads it"
  );
}

// The calls the agents' tools make, under the agency's key alone, on the lines the file declares for it and the tuple
// an account's own person object is written with.
#[tokio::test]
async fn the_agencys_declared_lines_let_its_tools_calls_in_under_its_key_for_the_account_they_name() {
  let (_scratch, front) = bench().await;
  let web = &front.standing.web;

  web.keying(KEY, "agency");
  for line in bmo_receiver::designed::lines().unwrap() {
    if line.subject == "service:agency" {
      web.granting("agency", &line.relation, &line.object);
    }
  }
  web.relating(relations::tuple(relations::user(PERSON), "owner", relations::person(PERSON)));

  let owner = PERSON.to_string();
  let by = format!("/rooms?by={PERSON}");
  let account = format!("/accounts/{PERSON}/rooms?account={PERSON}");

  for (method, path, headers) in [
    ("GET", "/acting-account", vec![]),
    ("GET", "/supervisors/agent-a/rooms", vec![]),
    ("POST", "/sends", vec![]),
    ("POST", "/rooms", vec![("owner-key", owner.as_str())]),
    ("GET", by.as_str(), vec![]),
    ("GET", account.as_str(), vec![]),
    ("GET", "/default-answerer", vec![]),
  ] {
    let (status, body) = under(&front.routes, KEY, method, path, &headers).await;

    assert!(let_in(status, &body), "{method} {path}: {status} {body}");
  }
}

// The calls this binary's commands make in a shell, under the command line's key alone, on the lines the file declares
// for it.
#[tokio::test]
async fn the_command_lines_declared_lines_let_its_shell_commands_calls_in_under_its_key() {
  let (_scratch, front) = bench().await;
  let web = &front.standing.web;

  web.keying(KEY, "cli");
  for line in bmo_receiver::designed::lines().unwrap() {
    if line.subject == "service:cli" {
      web.granting("cli", &line.relation, &line.object);
    }
  }
  web.relating(relations::tuple(relations::user(PERSON), "owner", relations::person(PERSON)));

  let registration = format!("/rooms/{ROOM}/registration?by={PERSON}");
  let fills = format!("/rooms/{ROOM}/file-fills");
  let mends = format!("/rooms/{ROOM}/line-mends");

  for (method, path) in [
    ("GET", registration.as_str()),
    ("POST", fills.as_str()),
    ("POST", mends.as_str()),
    ("POST", "/handovers/agent-a"),
  ] {
    let (status, body) = under(&front.routes, KEY, method, path, &[]).await;

    assert!(let_in(status, &body), "{method} {path}: {status} {body}");
  }
}

//! The receiver's routes standing as one service (docs/boundary-api.md, 「Routes served」 and 「The receiver's
//! own error shape」): every route of the table answers something of its own rather than the no-route
//! refusal, a request that carries no token is turned away before any route reads it, a token is taken bare
//! as before or with the install's prefix, a path no route answers is refused `no-route` naming the method
//! and the path, a route whose needs are not met is refused naming what is missing, and the routes that
//! file a person's words are taken under the console relay's credential or a key holding them (docs/api.md, 「Auth」).

use axum::{
  Router,
  body::{Body, to_bytes},
  extract::Request,
  http::StatusCode,
  response::Response,
};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::integration::common::Scratch;
use crate::integration::common::queue::{
  Front, RECEIVER_TOKEN, TOKEN, get, patch, post, put, remove, stood,
};
use crate::integration::common::units::OWNER;

use bmo_receiver::routes::{Bearers, routes, served};

// The routes the base library's own router serves, mounted under `/chat` beside the receiver's table.
const HANDOVERS: [&str; 14] = [
  "GET /chat/rooms",
  "GET /chat/rooms/{room_id}",
  "GET /chat/accounts",
  "GET /chat/accounts/{account_id}",
  "GET /chat/accounts/{account_id}/own-node",
  "PUT /chat/rooms/{room_id}/messages/{message_id}",
  "PATCH /chat/rooms/{room_id}/messages/{message_id}",
  "POST /chat/avatar-changes",
  "POST /chat/reaction-changes",
  "POST /chat/deletions",
  "POST /chat/room-moves",
  "POST /chat/typing-marks",
  "POST /chat/presence-changes",
  "POST /chat/read-changes",
];

// The receiving side of the chat protocol as its published contract states it, which the base library's router
// serves.
const PROTOCOL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../base/chat/docs/openapi/receiver.json");

// A route with each path parameter's name left out, so two spellings of one route read alike.
fn shape(route: &str) -> String {
  let mut shaped = String::new();
  let mut naming = false;

  for one in route.chars() {
    match one {
      '{' => {
        naming = true;
        shaped.push('{');
      }
      '}' => {
        naming = false;
        shaped.push('}');
      }
      _ if naming => {}
      _ => shaped.push(one),
    }
  }

  shaped
}

#[test]
fn every_route_the_protocol_serves_on_the_receiving_side_stands_in_the_list() {
  let contract: Value = serde_json::from_str(&std::fs::read_to_string(PROTOCOL).unwrap()).unwrap();
  let listed: Vec<String> = served().iter().map(|route| shape(route)).collect();
  let mut seen = 0;

  for (path, methods) in contract["paths"].as_object().unwrap() {
    for method in methods.as_object().unwrap().keys() {
      if !["get", "put", "post", "patch", "delete"].contains(&method.as_str()) {
        continue;
      }

      let route = format!("{} /chat{path}", method.to_uppercase());

      assert!(listed.contains(&shape(&route)), "{route} is served and missing from the routes list");
      assert!(
        HANDOVERS.iter().any(|one| shape(one) == shape(&route)),
        "{route} is missing from the hand-overs"
      );
      seen += 1;
    }
  }

  assert_eq!(seen, HANDOVERS.len(), "the hand-overs list names no route the protocol does not serve");
}

/// A response's status and JSON body.
async fn read(answer: Response) -> (StatusCode, Value) {
  let status = answer.status();
  let written = to_bytes(answer.into_body(), usize::MAX).await.unwrap();

  (status, serde_json::from_slice(&written).unwrap_or(Value::Null))
}

/// A request asked with no token at all, which is what a stranger brings.
async fn bare(front: &Front, path: &str) -> (StatusCode, Value) {
  let answer = front
    .routes
    .clone()
    .oneshot(Request::get(path).body(Body::empty()).unwrap())
    .await
    .unwrap();

  read(answer).await
}

// The routes that file a person's words, each its method and a path naming a room and a message.
const PERSONS_WORDS: [(&str, &str); 6] = [
  ("POST", "/rooms/42/words"),
  ("POST", "/rooms/42/word-files"),
  ("PATCH", "/rooms/42/messages/21"),
  ("POST", "/rooms/42/messages/21/forwards"),
  ("POST", "/rooms/42/live-turns"),
  ("PUT", "/rooms/42/live-turns/21/said"),
];

/// A request asked of routes under a bearer, with an empty JSON body where the method carries one.
async fn under(routes: &Router, token: &str, method: &str, path: &str) -> (StatusCode, Value) {
  let body = if method == "GET" { Body::empty() } else { Body::from("{}") };
  let request = Request::builder()
    .method(method)
    .uri(path)
    .header("authorization", format!("Bearer {token}"))
    .header("content-type", "application/json")
    .body(body)
    .unwrap();

  read(routes.clone().oneshot(request).await.unwrap()).await
}

/// The answer a route gave, as its code where it refused one.
fn refused(body: &Value) -> String {
  body.get("code").and_then(Value::as_str).unwrap_or_default().to_owned()
}

#[tokio::test]
async fn every_route_of_the_table_stands_once() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  for name in served() {
    let Some((method, path)) = name.split_once(" ") else {
      panic!("{name} names no method and no path");
    };

    if HANDOVERS.into_iter().any(|one| name == one) {
      continue;
    }

    let (status, body) = match method {
      "GET" => get(&front, path).await,
      "POST" => post(&front, path, json!({})).await,
      "PUT" => put(&front, path, json!({})).await,
      "PATCH" => patch(&front, path, json!({})).await,
      "DELETE" => remove(&front, path).await,
      other => panic!("{name} names a method no route takes: {other}"),
    };

    assert_ne!(refused(&body), "no-route", "{name} answers the no-route refusal: {status} {body}");
  }

  // The hand-overs the base library serves beside the receiver's own table.
  let handovers = front.handovers();

  for name in HANDOVERS {
    let Some((method, path)) = name.split_once(" ") else {
      panic!("{name} names no path");
    };
    let path = path
      .replace("{room_id}", "7")
      .replace("{message_id}", "21")
      .replace("{account_id}", "7");
    let (status, body) = match method {
      "GET" => get(&handovers, &path).await,
      "PUT" => put(&handovers, &path, json!({})).await,
      "PATCH" => patch(&handovers, &path, json!({})).await,
      _ => post(&handovers, &path, json!({})).await,
    };

    assert_ne!(refused(&body), "no-route", "{name} answers the no-route refusal: {status} {body}");
  }
}

#[tokio::test]
async fn a_request_without_the_token_is_turned_away_before_any_route_reads_it() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  for path in ["/health", "/no-such-route"] {
    assert_eq!(
      bare(&front, path).await,
      (
        StatusCode::UNAUTHORIZED,
        json!({ "code": "unauthorized", "error": "The bearer token is missing or wrong." }),
      ),
      "{path}",
    );
  }
}

#[tokio::test]
async fn a_token_is_taken_bare_as_before_or_with_the_installs_prefix_and_compared_whole() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;
  let (bare, prefixed) = ("ab".repeat(32), format!("sk-bmo-{}", "cd".repeat(32)));
  let routes = routes(front.receiver(), Bearers::new(bare.as_str()).console(Some(prefixed.as_str())));

  for token in [&bare, &prefixed] {
    assert_eq!(under(&routes, token, "GET", "/health").await.0, StatusCode::OK);
  }
  // A token that is not whole is no token, and no key either: the web unit knows no unit by it.
  for near in [format!("sk-bmo-{bare}"), "cd".repeat(32)] {
    assert_eq!(under(&routes, &near, "GET", "/health").await.0, StatusCode::FORBIDDEN);
  }
}

#[tokio::test]
async fn an_empty_configured_token_lets_nothing_in_under_an_empty_bearer() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;
  let own = routes(front.receiver(), Bearers::new(""));
  let handovers = bmo_receiver::receiver::handover::routes(front.receiver(), "");
  let ping = Request::post("/warmer/ping?token=")
    .header("content-type", "application/json")
    .body(Body::from(
      json!({ "consumerName": "receiver", "targetName": "chat-touch", "subjectName": "agent-a", "dueAt": 0, "boundMs": 1 })
        .to_string(),
    ))
    .unwrap();

  assert_eq!(under(&own, "", "GET", "/health").await.0, StatusCode::UNAUTHORIZED);
  assert_eq!(under(&handovers, "", "GET", "/chat/rooms").await.0, StatusCode::UNAUTHORIZED);
  assert_eq!(
    read(own.oneshot(ping).await.unwrap()).await.0,
    StatusCode::UNAUTHORIZED,
    "the warmer's hook"
  );
}

#[tokio::test]
async fn a_route_that_files_a_persons_words_refuses_the_receivers_own_token_before_reading_anything() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  for (method, path) in PERSONS_WORDS {
    let (status, body) = under(&front.routes, RECEIVER_TOKEN, method, path).await;

    assert_eq!(
      (status, refused(&body)),
      (StatusCode::FORBIDDEN, "forbidden".to_owned()),
      "{method} {path}"
    );

    let (status, body) = under(&front.routes, TOKEN, method, path).await;

    assert_ne!(
      refused(&body),
      "forbidden",
      "{method} {path} under the console's token: {status} {body}"
    );
  }

  let (status, _) = under(&front.routes, RECEIVER_TOKEN, "GET", "/health").await;

  assert_eq!(status, StatusCode::OK, "every other route still takes the receiver's own token");
}

#[tokio::test]
async fn without_a_console_credential_of_its_own_no_token_files_a_persons_words() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;
  let unnamed = routes(front.receiver(), RECEIVER_TOKEN);
  let named_as_the_receivers =
    routes(front.receiver(), Bearers::new(RECEIVER_TOKEN).console(Some(RECEIVER_TOKEN)));

  for routes in [unnamed, named_as_the_receivers] {
    for (method, path) in PERSONS_WORDS {
      let (status, body) = under(&routes, RECEIVER_TOKEN, method, path).await;

      assert_eq!(
        (status, refused(&body)),
        (StatusCode::FORBIDDEN, "forbidden".to_owned()),
        "{method} {path}"
      );
    }
  }
}

#[tokio::test]
async fn a_path_no_route_answers_is_refused_naming_the_method_and_the_path() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  assert_eq!(
    get(&front, "/no-such-route").await,
    (
      StatusCode::NOT_FOUND,
      json!({ "code": "no-route", "error": "There is no route at GET /no-such-route." }),
    ),
  );
}

#[tokio::test]
async fn a_route_whose_needs_are_not_met_names_what_is_missing() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  // A talk is a round of the default answerer's conversations, which this front stands none of.
  let body = json!({
    "topic": {
      "kind": "item", "id": 900, "title": "Talk about items", "done": false, "merged_into": null,
      "held": false, "hold": null, "stopping": false, "approved": true, "status": "waiting",
    },
    "messages": [],
    "said": "where is it?",
  });

  assert_eq!(
    post(&front, "/talks", body).await,
    (
      StatusCode::SERVICE_UNAVAILABLE,
      json!({ "code": "not-ready", "error": "the default answerer's conversations are not standing." }),
    ),
  );
}

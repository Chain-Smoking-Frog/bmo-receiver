//! A server of federated rooms for a test: a receiver on a database and a data root of its own, answering other
//! servers over HTTP at a loopback address, with the stand-in units around it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::body::{Body, to_bytes};
use axum::{
  Router, extract::Request, http::StatusCode, middleware, middleware::Next, response::IntoResponse,
};
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::federation::{Federation, outbox, store};
use bmo_receiver::now_ms;
use bmo_receiver::receiver::Receiver;
use bmo_receiver::routes::routes;
use federation::ids::{ServerName, UserId};
use serde_json::{Value, json};
use tempfile::TempDir;
use tower::ServiceExt;

use crate::integration::common::Scratch;
use crate::integration::common::queue::{TOKEN, as_console};
use crate::integration::common::units::{Standing, standing};

pub struct Server {
  _scratch: Scratch,
  pub data: TempDir,
  pub standing: Standing,
  pub receiver: Receiver,
  pub name: ServerName,
  /// While set, every request to it is answered 503.
  pub away: Arc<AtomicBool>,
}

pub async fn server() -> Server {
  let scratch = Scratch::unseeded().await;
  let data = tempfile::tempdir().unwrap();
  let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await.unwrap();
  let name: ServerName = listener.local_addr().unwrap().to_string().parse().unwrap();
  let federation = Federation::new(name.clone(), true, data.path().join("federation"));
  let mut standing = standing(scratch.db(), DataRoot::new(data.path()), vec![]);
  let receiver = standing.receiver.clone().in_federation(federation);
  standing.receiver = receiver.clone();
  let away = Arc::new(AtomicBool::new(false));
  let switch = away.clone();
  let gate = move |request: Request, next: Next| {
    let away = switch.load(Ordering::SeqCst);
    async move {
      match away {
        true => StatusCode::SERVICE_UNAVAILABLE.into_response(),
        false => next.run(request).await,
      }
    }
  };
  let app = Router::new()
    .nest("/api", routes(receiver.clone(), as_console(TOKEN)))
    .layer(middleware::from_fn(gate));
  tokio::spawn(async move { axum::serve(listener, app).await });

  Server {
    _scratch: scratch,
    data,
    standing,
    receiver,
    name,
    away,
  }
}

impl Server {
  pub fn federation(&self) -> &Federation {
    self.receiver.federation().unwrap()
  }

  pub fn account(&self, account: i64) -> UserId {
    UserId::account(account, self.name.clone()).unwrap()
  }

  pub async fn sends(&self, now: i64) {
    outbox::tick(&self.receiver, now).await.unwrap();
  }

  /// Sends what waits for the other servers now.
  pub async fn delivers(&self) {
    self.sends(now_ms()).await;
  }

  pub async fn waiting(&self, to: &Server) -> usize {
    store::waiting(self.receiver.db(), &to.name, 100).await.unwrap().len()
  }
}

/// The account a test's host and guest servers know their person by.
pub const HOSTS: i64 = 2;
pub const GUESTS: i64 = 3;

// One request to a server's routes under the console relay's credential, for the account `by` where one is named.
pub async fn asked(on: &Server, method: &str, path: &str, kind: &str, body: String) -> (StatusCode, Value) {
  let by = path.split_once("?by=").map(|(_, by)| by).unwrap_or_default();
  let request = Request::builder()
    .method(method)
    .uri(path)
    .header("authorization", format!("Bearer {TOKEN}"))
    .header("content-type", kind)
    .header("owner-key", by)
    .body(Body::from(body))
    .unwrap();
  let answer = routes(on.receiver.clone(), as_console(TOKEN)).oneshot(request).await.unwrap();
  let status = answer.status();
  let bytes = to_bytes(answer.into_body(), usize::MAX).await.unwrap();

  (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

// Acting for the account the body names, as the relay's `Owner-Key` says.
pub async fn post(on: &Server, path: &str, body: Value) -> (StatusCode, Value) {
  let by = body["account"].as_i64().or_else(|| body["by"].as_i64());
  let path = by.map_or_else(|| path.to_owned(), |by| format!("{path}?by={by}"));

  asked(on, "POST", &path, "application/json", body.to_string()).await
}

pub async fn made(host: &Server) -> i64 {
  let (status, answer) =
    post(host, "/federation/rooms", json!({ "account": HOSTS, "title": "Shared" })).await;
  assert_eq!(status, StatusCode::CREATED, "{answer}");

  answer["room"].as_i64().unwrap()
}

pub async fn invited(host: &Server, room: i64) -> String {
  let path = format!("/rooms/{room}/federation/invites");
  let (status, answer) = post(host, &path, json!({ "by": HOSTS })).await;
  assert_eq!(status, StatusCode::CREATED, "{answer}");

  answer["code"].as_str().unwrap().to_owned()
}

pub async fn joined(guest: &Server, code: &str) -> i64 {
  let (status, answer) = post(guest, "/federation/joins", json!({ "account": GUESTS, "code": code })).await;
  assert_eq!(status, StatusCode::CREATED, "{answer}");

  answer["room"].as_i64().unwrap()
}

pub async fn says(on: &Server, room: i64, account: i64, text: &str) -> i64 {
  let path = format!("/rooms/{room}/words");
  let body = json!({ "account": account, "name": format!("Person {account}"), "text": text });
  let (status, answer) = post(on, &path, body).await;
  assert_eq!(status, StatusCode::CREATED, "{answer}");
  on.delivers().await;

  answer["id"].as_i64().unwrap()
}

// The room's standing messages, oldest first: each its number, its sender's number and its words.
pub async fn lines(on: &Server, room: i64) -> Vec<(i64, i64, String)> {
  let sql = format!(
    r#"SELECT "message_id", "sender_id", "text" FROM "messages"
       WHERE "chat_id" = {room} AND "deleted_at" IS NULL ORDER BY "rowid""#
  );
  bmo_receiver::store::all(on.receiver.db(), &sql, vec![])
    .await
    .unwrap()
    .into_iter()
    .map(|row| {
      (
        row.try_get("", "message_id").unwrap(),
        row.try_get("", "sender_id").unwrap(),
        row.try_get("", "text").unwrap(),
      )
    })
    .collect()
}

pub async fn texts(on: &Server, room: i64) -> Vec<String> {
  lines(on, room).await.into_iter().map(|line| line.2).collect()
}

pub async fn counted(on: &Server, sql: String) -> i64 {
  let row = bmo_receiver::store::one(on.receiver.db(), &sql, vec![]).await.unwrap();

  row.unwrap().try_get("", "n").unwrap()
}

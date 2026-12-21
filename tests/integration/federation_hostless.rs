//! A federated room has no host (docs/federation.md): it goes on where its maker's server stops or is gone, a
//! silent owner is succeeded by the voters, and a server put out reads nothing written after.

use axum::http::StatusCode;
use bmo_receiver::federation::succession;
use bmo_receiver::now_ms;
use serde_json::{Value, json};
use std::sync::atomic::Ordering;

use crate::integration::common::federation::*;

const THIRDS: i64 = 4;
const HOUR_MS: i64 = 60 * 60 * 1000;

async fn settled(servers: &[&Server]) {
  for _ in 0..2 {
    for server in servers {
      server.delivers().await;
    }
  }
}

async fn changed(on: &Server, room: i64, account: i64, method: &str, path: &str, mut body: Value) {
  body["by"] = json!(account);
  let path = format!("/rooms/{room}/federation{path}?by={account}");
  let (status, answer) = asked(on, method, &path, "application/json", body.to_string()).await;
  assert_eq!(status, StatusCode::NO_CONTENT, "{path}: {answer}");
}

// A code of the room made by `account` there, granting `grants`.
async fn code(on: &Server, room: i64, account: i64, grants: &[&str]) -> String {
  let path = format!("/rooms/{room}/federation/invites?by={account}");
  let body = json!({ "by": account, "grants": grants }).to_string();
  let (status, answer) = asked(on, "POST", &path, "application/json", body).await;
  assert_eq!(status, StatusCode::CREATED, "{answer}");

  answer["code"].as_str().unwrap().to_owned()
}

async fn comes_in(on: &Server, account: i64, code: &str) -> i64 {
  let path = format!("/federation/joins?by={account}");
  let body = json!({ "account": account, "code": code }).to_string();
  let (status, answer) = asked(on, "POST", &path, "application/json", body).await;
  assert_eq!(status, StatusCode::CREATED, "{answer}");

  answer["room"].as_i64().unwrap()
}

async fn view(on: &Server, room: i64) -> Value {
  let path = format!("/rooms/{room}/federation");

  asked(on, "GET", &path, "application/json", String::new()).await.1
}

async fn epochs(on: &Server) -> i64 {
  counted(on, r#"SELECT count(*) AS "n" FROM "federation_epochs""#.to_owned()).await
}

const INVITER: [&str; 4] = ["read", "write", "bring_supervisor", "invite"];

#[tokio::test]
async fn the_room_goes_on_without_its_maker_and_a_server_put_out_reads_no_more() {
  let (first, second, third) = (server().await, server().await, server().await);
  let room = made(&first).await;
  let on_second = comes_in(&second, GUESTS, &code(&first, room, HOSTS, &INVITER).await).await;
  let seconds = second.account(GUESTS).to_string();
  changed(&first, room, HOSTS, "PUT", &format!("/admins/{seconds}"), json!({})).await;
  let grants = json!({ "permissions": ["read", "write", "bring_supervisor", "invite", "kick"] });
  changed(&first, room, HOSTS, "PUT", &format!("/grants/{seconds}"), grants).await;
  says(&first, room, HOSTS, "said by the maker").await;
  settled(&[&first, &second]).await;

  // With the maker's server stopped, a third comes in through the second and reads what was said.
  first.away.store(true, Ordering::SeqCst);
  let on_third =
    comes_in(&third, THIRDS, &code(&second, on_second, GUESTS, &["read", "write"]).await).await;
  assert_eq!(texts(&third, on_third).await, ["said by the maker"]);

  drop(first);
  says(&second, on_second, GUESTS, "still here").await;
  says(&third, on_third, THIRDS, "so am I").await;
  settled(&[&second, &third]).await;
  let said = ["said by the maker", "still here", "so am I"];
  assert_eq!(texts(&second, on_second).await, said);
  assert_eq!(texts(&third, on_third).await, said);

  let held = epochs(&third).await;
  let thirds = third.account(THIRDS).to_string();
  changed(&second, on_second, GUESTS, "POST", "/kicks", json!({ "user": thirds })).await;
  says(&second, on_second, GUESTS, "not for you").await;
  settled(&[&second, &third]).await;
  assert_eq!(texts(&third, on_third).await, said);
  assert_eq!(epochs(&third).await, held);
  assert!(epochs(&second).await > held);
}

#[tokio::test]
async fn a_silent_owner_is_succeeded_and_one_that_speaks_again_is_not() {
  let (first, second, third) = (server().await, server().await, server().await);
  let room = made(&first).await;
  let on_second = comes_in(&second, GUESTS, &code(&first, room, HOSTS, &["read", "write"]).await).await;
  let on_third = comes_in(&third, THIRDS, &code(&first, room, HOSTS, &["read", "write"]).await).await;
  let settings = json!({ "succession_wait_secs": 3600, "succession_period_secs": 3600 });
  changed(&first, room, HOSTS, "PUT", "/settings", settings).await;
  settled(&[&first, &second, &third]).await;
  let (hosts, thirds) = (first.account(HOSTS).to_string(), third.account(THIRDS).to_string());

  // Before the wait has passed nobody claims.
  succession::tick(&second.receiver, now_ms()).await;
  assert_eq!(view(&second, on_second).await["succession"]["claims"], json!([]));

  first.away.store(true, Ordering::SeqCst);
  for claimer in [&second, &third] {
    succession::tick(&claimer.receiver, now_ms() + 2 * HOUR_MS).await;
    settled(&[&second, &third]).await;
  }
  assert_eq!(view(&second, on_second).await["succession"]["open"], json!(true));

  // The owner speaks before the close, and the claims are void.
  first.away.store(false, Ordering::SeqCst);
  says(&first, room, HOSTS, "I am here").await;
  // The servers that found it away try it again later.
  first.sends(now_ms() + HOUR_MS).await;
  second.sends(now_ms() + HOUR_MS).await;
  third.sends(now_ms() + HOUR_MS).await;
  let seen = view(&second, on_second).await;
  assert_eq!(seen["succession"]["open"], json!(false), "{seen}");
  assert_eq!(seen["owner"], json!(hosts));

  first.away.store(true, Ordering::SeqCst);
  for claimer in [&second, &third] {
    succession::tick(&claimer.receiver, now_ms() + 2 * HOUR_MS).await;
    second.sends(now_ms() + HOUR_MS).await;
    third.sends(now_ms() + HOUR_MS).await;
  }
  let vote = json!({ "candidate": thirds });
  changed(&second, on_second, GUESTS, "POST", "/votes", vote.clone()).await;
  second.sends(now_ms() + 2 * HOUR_MS).await;
  changed(&third, on_third, THIRDS, "POST", "/votes", vote).await;
  third.sends(now_ms() + 3 * HOUR_MS).await;
  assert_eq!(view(&second, on_second).await["owner"], json!(thirds));
  assert_eq!(view(&third, on_third).await["owner"], json!(thirds));
}

#[tokio::test]
async fn by_join_order_the_earliest_voter_takes_over_once_the_period_has_stood() {
  let (first, second, third) = (server().await, server().await, server().await);
  let room = made(&first).await;
  let on_second = comes_in(&second, GUESTS, &code(&first, room, HOSTS, &["read", "write"]).await).await;
  comes_in(&third, THIRDS, &code(&first, room, HOSTS, &["read", "write"]).await).await;
  let settings = json!({
    "succession_mode": "join_order",
    "succession_wait_secs": 3600,
    "succession_period_secs": 3600,
  });
  changed(&first, room, HOSTS, "PUT", "/settings", settings).await;
  settled(&[&first, &second, &third]).await;

  first.away.store(true, Ordering::SeqCst);
  for claimer in [&second, &third] {
    succession::tick(&claimer.receiver, now_ms() + 2 * HOUR_MS).await;
    settled(&[&second, &third]).await;
  }
  let seen = view(&second, on_second).await;
  assert_eq!(seen["succession"]["open"], json!(true), "{seen}");
  assert_eq!(seen["owner"], json!(first.account(HOSTS)));

  succession::tick(&second.receiver, now_ms() + 4 * HOUR_MS).await;
  assert_eq!(view(&second, on_second).await["owner"], json!(second.account(GUESTS)));
}

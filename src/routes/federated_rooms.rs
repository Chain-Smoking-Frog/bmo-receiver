//! A person's own federated rooms (docs/federation.md): made, shared by an invite code and come into with one.

use std::collections::BTreeSet;

use ::federation::permissions::Permission;
use axum::{
  body::Bytes,
  extract::State,
  http::{HeaderMap, StatusCode},
  response::{IntoResponse, Json, Response},
};
use receiver_codes::FederationRefusal;
use serde::Deserialize;
use serde_json::json;

use super::writable::{WritableRoom, keyed_account};
use super::{Refusal, Served, code, read, refused, store};
use crate::federation::intake::NotTaken;
use crate::federation::room::{self, CODE_HOURS, Unmade};

fn unmade(why: Unmade) -> Refusal {
  match why {
    Unmade::Off => code(&FederationRefusal::FederationOff),
    Unmade::Code => refused(StatusCode::BAD_REQUEST, "bad-request", "The code is no invite code."),
    Unmade::Unreached(why) => code(&FederationRefusal::FederationUnreached { why }),
    Unmade::NotTaken(NotTaken::Store(fault)) => store(fault),
    Unmade::NotTaken(NotTaken::NoRoom) => code(&FederationRefusal::FederationUnknown),
    Unmade::NotTaken(why) => code(&FederationRefusal::FederationDenied {
      why: why.to_string(),
    }),
  }
}

// The account named must be the one the call acts for, which the `Owner-Key` header names and which the call was
// checked against as it was let in.
fn acting(headers: &HeaderMap, account: i64) -> Result<(), Refusal> {
  if keyed_account(headers)? == Some(account) {
    return Ok(());
  }

  Err(refused(
    StatusCode::FORBIDDEN,
    "forbidden",
    "The account named is not the one the call acts for.",
  ))
}

#[derive(Deserialize)]
struct Making {
  account: i64,
  title: String,
}

pub async fn create(
  State(served): State<Served>,
  headers: HeaderMap,
  body: Bytes,
) -> Result<Response, Refusal> {
  let asked = read::<Making>(&body)?;
  acting(&headers, asked.account)?;
  let title = asked.title.trim();
  if title.is_empty() {
    return Err(refused(StatusCode::BAD_REQUEST, "bad-request", "A room needs a title."));
  }
  let made = room::create(&served.receiver, asked.account, title).await.map_err(unmade)?;

  Ok((StatusCode::CREATED, Json(json!({ "room": made }))).into_response())
}

#[derive(Deserialize)]
struct Inviting {
  by: i64,
  grants: Option<BTreeSet<Permission>>,
  hours: Option<u32>,
}

pub async fn invite(State(served): State<Served>, writable: WritableRoom) -> Result<Response, Refusal> {
  let asked = read::<Inviting>(writable.writer.body())?;
  let hours = asked.hours.unwrap_or(CODE_HOURS.0);
  let (invite, expires_at) = room::invite(&served.receiver, writable.room, asked.by, asked.grants, hours)
    .await
    .map_err(unmade)?;

  Ok((StatusCode::CREATED, Json(json!({ "code": invite, "expiresAt": expires_at }))).into_response())
}

#[derive(Deserialize)]
struct Coming {
  account: i64,
  code: String,
}

pub async fn join(
  State(served): State<Served>,
  headers: HeaderMap,
  body: Bytes,
) -> Result<Response, Refusal> {
  let asked = read::<Coming>(&body)?;
  acting(&headers, asked.account)?;
  let joined = room::join(&served.receiver, asked.account, &asked.code).await.map_err(unmade)?;

  Ok((StatusCode::CREATED, Json(json!({ "room": joined }))).into_response())
}

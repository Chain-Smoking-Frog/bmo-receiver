//! A person's own federated rooms (docs/federation.md): made, shared by an invite code and come into with one.

use std::collections::BTreeSet;

use ::federation::ids::UserId;
use ::federation::permissions::Permission;
use ::federation::settings::SettingsChange;
use ::federation::tokens::TokenId;
use axum::{
  body::Bytes,
  extract::{Path, State},
  http::{HeaderMap, StatusCode},
  response::{IntoResponse, Json, Response},
};
use receiver_codes::FederationRefusal;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::writable::{WritableRoom, keyed_account};
use super::{Refusal, Served, code, read, refused, store};
use crate::federation::governance::{self, Change};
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
  let (invite, token_id, expires_at) =
    room::invite(&served.receiver, writable.room, asked.by, asked.grants, hours)
      .await
      .map_err(unmade)?;
  let answer = json!({ "code": invite, "tokenId": token_id, "expiresAt": expires_at });

  Ok((StatusCode::CREATED, Json(answer)).into_response())
}

fn not_taken(why: NotTaken) -> Refusal {
  unmade(Unmade::NotTaken(why))
}

/// `GET /rooms/{roomId}/federation`.
pub async fn view(State(served): State<Served>, Path(room): Path<i64>) -> Result<Response, Refusal> {
  let view = governance::view(&served.receiver, room).await.map_err(not_taken)?;

  Ok(Json(view).into_response())
}

// Who a change is made by: the account the call names, which the guard held it to.
fn by(writable: &WritableRoom) -> Result<i64, Refusal> {
  writable.writer.account().ok_or_else(|| {
    refused(StatusCode::BAD_REQUEST, "bad-request", "A change names the account that makes it.")
  })
}

async fn made(served: &Served, writable: &WritableRoom, change: Change) -> Result<StatusCode, Refusal> {
  governance::change(&served.receiver, writable.room, by(writable)?, change)
    .await
    .map_err(not_taken)?;

  Ok(StatusCode::NO_CONTENT)
}

fn member(named: &str) -> Result<UserId, Refusal> {
  named
    .parse()
    .map_err(|_| refused(StatusCode::BAD_REQUEST, "bad-request", "A member is named by its user id."))
}

pub async fn settings(State(served): State<Served>, writable: WritableRoom) -> Result<StatusCode, Refusal> {
  let mut asked = read::<Map<String, Value>>(writable.writer.body())?;
  asked.remove("by");
  asked.remove("account");
  let change: SettingsChange = serde_json::from_value(Value::Object(asked))
    .map_err(|why| refused(StatusCode::BAD_REQUEST, "bad-request", &why.to_string()))?;
  if change.title.as_ref().is_some_and(|title| title.trim().is_empty()) {
    return Err(refused(StatusCode::BAD_REQUEST, "bad-request", "A room needs a title."));
  }

  made(&served, &writable, Change::Settings(change)).await
}

pub async fn appoint(
  State(served): State<Served>,
  Path((_, user)): Path<(i64, String)>,
  writable: WritableRoom,
) -> Result<StatusCode, Refusal> {
  made(&served, &writable, Change::Appoint(member(&user)?)).await
}

pub async fn dismiss(
  State(served): State<Served>,
  Path((_, user)): Path<(i64, String)>,
  writable: WritableRoom,
) -> Result<StatusCode, Refusal> {
  made(&served, &writable, Change::Dismiss(member(&user)?)).await
}

#[derive(Deserialize)]
struct Granting {
  permissions: BTreeSet<Permission>,
}

pub async fn grants(
  State(served): State<Served>,
  Path((_, user)): Path<(i64, String)>,
  writable: WritableRoom,
) -> Result<StatusCode, Refusal> {
  let asked = read::<Granting>(writable.writer.body())?;

  made(&served, &writable, Change::Grants(member(&user)?, asked.permissions)).await
}

#[derive(Deserialize)]
struct Kicking {
  user: UserId,
}

pub async fn kick(State(served): State<Served>, writable: WritableRoom) -> Result<StatusCode, Refusal> {
  let asked = read::<Kicking>(writable.writer.body())?;

  made(&served, &writable, Change::Kick(asked.user)).await
}

pub async fn leave(State(served): State<Served>, writable: WritableRoom) -> Result<StatusCode, Refusal> {
  made(&served, &writable, Change::Leave).await
}

pub async fn revoke_invite(
  State(served): State<Served>,
  Path((_, token)): Path<(i64, String)>,
  writable: WritableRoom,
) -> Result<StatusCode, Refusal> {
  let token: TokenId = serde_json::from_value(Value::String(token))
    .map_err(|_| refused(StatusCode::BAD_REQUEST, "bad-request", "That is no invite's id."))?;

  made(&served, &writable, Change::RevokeInvite(token)).await
}

#[derive(Deserialize)]
struct Handing {
  to: UserId,
}

pub async fn transfer(State(served): State<Served>, writable: WritableRoom) -> Result<StatusCode, Refusal> {
  let asked = read::<Handing>(writable.writer.body())?;

  made(&served, &writable, Change::Transfer(asked.to)).await
}

pub async fn accept(State(served): State<Served>, writable: WritableRoom) -> Result<StatusCode, Refusal> {
  made(&served, &writable, Change::Accept).await
}

#[derive(Deserialize)]
struct Voting {
  candidate: UserId,
}

pub async fn vote(State(served): State<Served>, writable: WritableRoom) -> Result<StatusCode, Refusal> {
  let asked = read::<Voting>(writable.writer.body())?;

  made(&served, &writable, Change::Vote(asked.candidate)).await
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

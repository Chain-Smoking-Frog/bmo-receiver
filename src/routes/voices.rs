//! The voices saved for an account (docs/messages.md, 「Claiming a voice」): listed for its settings, and deleted
//! with their links in the agents' brains. They are the voices claimed in the account's talks and the print under
//! the account's own number.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use receiver_ports::http::PortFailure;
use receiver_ports::voice::VoiceEngine;
use serde_json::{Value, json};

use super::accounts::account_key;
use super::{Answered, Refusal, Served, answered, refused, store};
use crate::chat::voices;
use crate::receiver::Receiver;
use crate::{all, run};

fn unreached(why: PortFailure) -> Refusal {
  refused(StatusCode::BAD_GATEWAY, "upstream-failed", &why.to_string())
}

fn engine(receiver: &Receiver) -> Result<Arc<dyn VoiceEngine>, Refusal> {
  receiver
    .units()
    .voice
    .clone()
    .ok_or_else(|| refused(StatusCode::BAD_GATEWAY, "upstream-failed", "No voice engine is configured."))
}

/// `GET /accounts/{account}/voices`.
pub async fn list(State(served): State<Served>, Path(account): Path<String>) -> Answered {
  let account = account_key(&account)?;
  let receiver: &Receiver = &served.receiver;
  let voice = engine(receiver)?;
  let linked = all(
    receiver.db(),
    r#"SELECT "print_key" FROM "voice_links" WHERE "account" = $1
       GROUP BY "print_key" ORDER BY MIN("created_at"), "print_key""#,
    vec![account.into()],
  )
  .await
  .map_err(store)?;
  let mut keys: Vec<String> = linked
    .iter()
    .map(|row| row.try_get("", "print_key"))
    .collect::<Result<_, _>>()
    .map_err(|why| store(why.into()))?;
  let own = account.to_string();

  if !keys.contains(&own) {
    keys.insert(0, own);
  }

  let mut listed: Vec<Value> = vec![];

  for key in keys {
    let Some(print) = voice.print(&key).await.map_err(unreached)? else {
      continue;
    };
    let name = voices::named(receiver, &key).await.unwrap_or_else(|| key.clone());

    listed.push(json!({
      "key": key,
      "name": name,
      "seconds": print.seconds,
      "consentedAt": print.consented_at,
    }));
  }

  answered(json!({ "voices": listed }))
}

/// `DELETE /accounts/{account}/voices/{key}`: the brains' links end first and the link rows go last, so a delete
/// that failed part of the way is still listed or can be asked again.
pub async fn delete(
  State(served): State<Served>,
  Path((account, key)): Path<(String, String)>,
) -> Result<Response, Refusal> {
  let account = account_key(&account)?;
  let receiver: &Receiver = &served.receiver;
  let voice = engine(receiver)?;
  let db = receiver.db();
  let links = all(
    db,
    r#"SELECT "account", "agent" FROM "voice_links" WHERE "print_key" = $1"#,
    vec![key.clone().into()],
  )
  .await
  .map_err(store)?;
  let mut theirs = false;
  let mut agents: Vec<String> = vec![];

  for row in &links {
    theirs |= row.try_get::<i64>("", "account").map_err(|why| store(why.into()))? == account;
    agents.push(row.try_get("", "agent").map_err(|why| store(why.into()))?);
  }

  // The print under the account's own number is its own with or without a link.
  if !theirs && (key != account.to_string() || voice.print(&key).await.map_err(unreached)?.is_none()) {
    return Err(refused(
      StatusCode::NOT_FOUND,
      "not-found",
      "The account has no saved voice under that key.",
    ));
  }

  if let Some(brain) = receiver.units().brain.clone() {
    for agent in &agents {
      brain.unlink_voice(agent, &key).await.map_err(unreached)?;
    }
  }

  voice.delete_print(&key).await.map_err(unreached)?;
  run(db, r#"DELETE FROM "voice_links" WHERE "print_key" = $1"#, vec![key.into()])
    .await
    .map_err(store)?;

  Ok(StatusCode::NO_CONTENT.into_response())
}

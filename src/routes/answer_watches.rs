//! A supervisor's answer watches (docs/api.md, 「Supervisors」): one opened on a person in a room, those that
//! stand, and one closed. The receiver closes none itself.

use axum::{
  body::Bytes,
  extract::{Path, RawQuery, State},
  http::StatusCode,
};
use serde::Deserialize;
use serde_json::json;

use receiver_client::{AnswerWatch, AnswerWatchRequest};

use super::accounts::reached;
use super::instructions::absent;
use super::supervisors::seatable;
use super::{Accepted, Answered, Refusal, Served, answered, query, read, refused, store};
use crate::answer_watches::{self, Opening, Watch};
use crate::receiver::rows;
use crate::receiver::wake::agents;

#[derive(Deserialize, Default)]
pub struct Listing {
  #[serde(default)]
  chat: Option<i64>,
}

fn shown(watch: Watch) -> AnswerWatch {
  AnswerWatch {
    id: watch.id,
    agent: watch.agent,
    chat: watch.chat_id,
    person: watch.person,
    asked: watch.asked,
    awaited: watch.awaited,
    why: watch.why,
    then: watch.then,
    made_at: watch.made_at,
  }
}

// A field of a watch, which says nothing where it is blank.
fn said(name: &str, value: String) -> Result<String, Refusal> {
  let value = value.trim();

  if value.is_empty() {
    return Err(refused(StatusCode::BAD_REQUEST, "bad-request", &format!("{name} is empty.")));
  }

  Ok(value.to_owned())
}

/// `POST /supervisors/{supervisorName}/watches`: a watch opened on a room the receiver holds.
pub async fn open(State(served): State<Served>, Path(agent): Path<String>, body: Bytes) -> Accepted {
  let asked = read::<AnswerWatchRequest>(&body)?;
  let opening = Opening {
    agent,
    chat_id: asked.chat,
    person: said("person", asked.person)?,
    asked: said("asked", asked.asked)?,
    awaited: said("awaited", asked.awaited)?,
    why: said("why", asked.why)?,
    then: said("then", asked.then)?,
  };
  let bound = agents::bound_room(&served.receiver, &opening.agent).await.map_err(reached)?;

  seatable(&opening.agent, bound, opening.chat_id)?;

  let db = served.receiver.db();

  if !rows::is_registered(db, opening.chat_id).await.map_err(store)? {
    return Err(absent(&format!("room {}", opening.chat_id)));
  }

  let id = answer_watches::open(db, &opening).await.map_err(store)?;
  let watch = answer_watches::list(db, &opening.agent, Some(opening.chat_id))
    .await
    .map_err(store)?
    .into_iter()
    .find(|watch| watch.id == id)
    .ok_or_else(|| absent(&format!("watch {id}")))?;

  Ok((StatusCode::CREATED, axum::Json(json!(shown(watch)))))
}

/// `GET /supervisors/{supervisorName}/watches`: the supervisor's standing watches, those of one room where one is
/// named, oldest first.
pub async fn list(State(served): State<Served>, Path(agent): Path<String>, raw: RawQuery) -> Answered {
  let asked = query::<Listing>(raw)?;
  let items: Vec<AnswerWatch> = answer_watches::list(served.receiver.db(), &agent, asked.chat)
    .await
    .map_err(store)?
    .into_iter()
    .map(shown)
    .collect();

  answered(json!({ "items": items, "more": false }))
}

/// `DELETE /supervisors/{supervisorName}/watches/{watchId}`: one of the supervisor's watches closed.
pub async fn close(State(served): State<Served>, Path((agent, id)): Path<(String, i64)>) -> Answered {
  if !answer_watches::close(served.receiver.db(), &agent, id).await.map_err(store)? {
    return Err(absent(&format!("watch {id}")));
  }

  answered(json!({ "closed": true }))
}

//! A room linked to another room's program (docs/api.md, 「Rooms」): the link set, taken away, read and listed.

use axum::{
  Extension,
  extract::{Path, RawQuery, State},
  http::StatusCode,
};
use receiver_codes::ProgramRoomRefusal;
use serde::Deserialize;
use serde_json::{Value, json};

use super::keys::Kind;
use super::say::known;
use super::writable::WritableRoom;
use super::{Answered, Credential, Refusal, Served, answered, code, query, read, refused, store};
use crate::receiver::{Receiver, reads};
use crate::roads::{added, archived, held, program_room};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Linking {
  program_room: i64,
  #[serde(default)]
  brief: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Unlinking {
  program_room: Option<i64>,
}

// The receiver judges the room linked and takes the caller's word on the other, so only a unit that holds the
// relation on links makes one; where no permission is judged the receiver's own token does.
fn links(receiver: &Receiver, credential: Credential) -> Result<(), Refusal> {
  let held = credential == Credential::Key(Kind::ProgramRoom)
    || credential == Credential::Receiver && !receiver.platform_mode().judges();

  match held {
    true => Ok(()),
    false => Err(refused(
      StatusCode::FORBIDDEN,
      "forbidden",
      "A room is linked under the key of a unit that holds the relation on links.",
    )),
  }
}

async fn standing(receiver: &Receiver, room: i64) -> Result<(), Refusal> {
  if known(receiver, room).await? || added::is_added(receiver.db(), room).await.map_err(store)? {
    return Ok(());
  }

  Err(refused(StatusCode::NOT_FOUND, "not-found", &format!("no chat {room} is held")))
}

async fn governed(receiver: &Receiver, by: i64, room: i64) -> Result<(), Refusal> {
  match super::governs_room(receiver, &by.to_string(), room).await? {
    true => Ok(()),
    false => Err(super::not_room_leader("a room is linked or unlinked")),
  }
}

// The room's link as it stands, and whether its program serves more than the room.
async fn view(receiver: &Receiver, room: i64) -> Result<Value, Refusal> {
  let db = receiver.db();
  let home = program_room::link_of(db, room).await.map_err(store)?.map(|link| link.home);
  let shared = home.is_some() || !program_room::linked_to(db, room).await.map_err(store)?.is_empty();

  Ok(json!({ "programRoom": home, "shared": shared }))
}

/// `PUT /rooms/{roomId}/program-room`: the room linked to another room's program, for an account that governs it.
pub async fn link(
  State(served): State<Served>,
  Extension(credential): Extension<Credential>,
  writable: WritableRoom,
) -> Answered {
  let receiver: Receiver = (*served.receiver).clone();
  let room = writable.room;

  links(&receiver, credential)?;

  let Some(by) = writable.writer.account() else {
    return Err(refused(
      StatusCode::BAD_REQUEST,
      "bad-request",
      "by names the account that links the room",
    ));
  };
  let asked = read::<Linking>(writable.writer.body())?;
  let home = asked.program_room;
  let db = receiver.db();

  standing(&receiver, room).await?;
  standing(&receiver, home).await?;
  governed(&receiver, by, room).await?;

  if room == home {
    return Err(code(&ProgramRoomRefusal::SameRoom));
  }

  if held::holder(db, room).await.map_err(store)?.is_some() {
    return Err(code(&ProgramRoomRefusal::RoomHeld));
  }

  if archived::archived(db, room).await.map_err(store)?.is_some() {
    return Err(code(&ProgramRoomRefusal::LinkedRoomArchived));
  }

  let brief = asked.brief.as_deref().map(str::trim).filter(|brief| !brief.is_empty());

  if !program_room::set(db, room, home, brief, crate::now_ms()).await.map_err(store)? {
    let home_linked = program_room::link_of(db, home).await.map_err(store)?.is_some();

    return Err(code(&match home_linked {
      true => ProgramRoomRefusal::ProgramRoomLinked,
      false => ProgramRoomRefusal::RoomLinked,
    }));
  }

  answered(view(&receiver, room).await?)
}

/// `DELETE /rooms/{roomId}/program-room`: the room's link taken away, for an account that governs the room, or for
/// a unit that names the room it is linked to.
pub async fn unlink(State(served): State<Served>, raw: RawQuery, writable: WritableRoom) -> Answered {
  let receiver: Receiver = (*served.receiver).clone();
  let room = writable.room;
  let asked = query::<Unlinking>(raw)?;

  standing(&receiver, room).await?;

  match (writable.writer.account(), asked.program_room) {
    (Some(by), _) => governed(&receiver, by, room).await?,
    (None, Some(home)) => {
      let linked = program_room::link_of(receiver.db(), room).await.map_err(store)?;

      if linked.is_none_or(|link| link.home != home) {
        return Err(code(&ProgramRoomRefusal::ProgramRoomDiffers));
      }
    }
    (None, None) => {
      return Err(refused(
        StatusCode::BAD_REQUEST,
        "bad-request",
        "by names the account that unlinks the room, or programRoom the room it is linked to",
      ));
    }
  }

  program_room::unset(receiver.db(), room).await.map_err(store)?;

  answered(view(&receiver, room).await?)
}

/// `GET /rooms/{roomId}/program-room`: the room it is linked to, and whether its program serves several rooms.
pub async fn linked(State(served): State<Served>, Path(room): Path<i64>) -> Answered {
  answered(view(&served.receiver, room).await?)
}

/// `GET /rooms/{roomId}/program-rooms`: the rooms linked to the room's program.
pub async fn linking(State(served): State<Served>, Path(room): Path<i64>) -> Answered {
  let db = served.receiver.db();
  let mut items = vec![];

  for linked in program_room::linked_to(db, room).await.map_err(store)? {
    let title = reads::line(db, linked).await.map_err(store)?.title;

    items.push(json!({ "id": linked, "title": title }));
  }

  answered(json!({ "items": items, "more": false }))
}

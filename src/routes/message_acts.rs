//! A signed-in person's acts on a room's message from the console (docs/api.md, 「Messages」; docs/messages.md,
//! 「What an agent can send back」): a reaction of their own, a pin, an edit and a delete of their own message, the
//! delete of any by one who governs the room, a sticker of the record's set, and the room's pinned messages. The
//! record keeps each act and tells `message.changed`; every account's acts, the owner's among them, go on where the message
//! stands on the room's other providers, in the account's own messenger account where it set one and in the
//! provider's own voice otherwise. An act a provider did not carry is named under `notCarried` beside the message's own fields,
//! and the record keeps the act the same. Every act reaches its room through the write guard, so none is taken in
//! another account's private room.

use axum::{
  Json,
  extract::{Path, State},
  http::{HeaderMap, StatusCode},
};
use bmo_chat_client::{ChatSend, ChatSticker};
use receiver_codes::MessageActRefusal;
use receiver_policy::roads::ROADS;
use serde::Deserialize;
use serde_json::{Value, json};

use super::rooms::message_shape;
use super::say::locked;
use super::writable::WritableRoom;
use super::{Answered, Refusal, Served, answered, code, read, refused, room_unread, store};
use crate::all;
use crate::receiver::agent_pictures::People;
use crate::receiver::{Receiver, reads, resends, rows};
use crate::roads::providers::{self, ActCarriage, Carriage, Carried, Delivery, SaidBy};
use crate::roads::{Road, record};

/// Who the console relay names: the user, the number the person acts under in the room, and every sender the web
/// unit links to them.
struct Caller {
  user: String,
  number: i64,
  senders: Vec<i64>,
}

impl Caller {
  // Whether one of the caller's senders said the message.
  fn said(&self, kept: &reads::Page) -> bool {
    kept.sender_id.is_some_and(|sender| self.senders.contains(&sender))
  }

  // Who the caller is as the room's other providers are handed their words and acts, under the name they are shown
  // by, the owner as any account; none for a user the web unit keys by no number, who is no account.
  fn said_by(&self, name: &str) -> Option<SaidBy> {
    self.user.parse::<i64>().ok().map(|account| SaidBy::Account {
      account,
      name: name.to_owned(),
    })
  }
}

// The caller the relay's `Owner-Key` names: the user's sender that stands in the room, else the first of the user's
// senders.
async fn caller(receiver: &Receiver, asked: &HeaderMap, room: i64) -> Result<Caller, Refusal> {
  let header =
    |name: &str| asked.get(name).and_then(|value| value.to_str().ok()).map(str::trim).unwrap_or_default();
  let user = header("owner-key");

  if user.is_empty() {
    return Err(code(&MessageActRefusal::NoCaller));
  }

  let senders = receiver.units().web.senders_of_user(user).await.unwrap_or_default();
  let Some(first) = senders.first().copied() else {
    return Err(code(&MessageActRefusal::NoCaller));
  };
  let standing = all(
    receiver.db(),
    r#"SELECT DISTINCT "sender_id" FROM "messages" WHERE "chat_id" = $1 AND "sender_id" IS NOT NULL"#,
    vec![room.into()],
  )
  .await
  .map_err(store)?
  .iter()
  .filter_map(|row| row.try_get::<i64>("", "sender_id").ok())
  .collect::<Vec<i64>>();
  let number = senders.iter().copied().find(|sender| standing.contains(sender)).unwrap_or(first);

  Ok(Caller {
    user: user.to_owned(),
    number,
    senders,
  })
}

// The message as the record keeps it, refused where the room keeps none or it was deleted.
async fn standing(receiver: &Receiver, room: i64, message: i64) -> Result<reads::Page, Refusal> {
  let Some(kept) = reads::message_of(receiver.db(), room, message).await.map_err(store)? else {
    return Err(code(&MessageActRefusal::MessageUnknown { room, message }));
  };

  if kept.deleted_at.is_some() {
    return Err(code(&MessageActRefusal::MessageDeleted { room, message }));
  }

  Ok(kept)
}

// One provider the act did not go to, as the answer names it (docs/api.md, 「Messages」); nothing where it went.
fn not_carried(taken: ActCarriage) -> Option<Value> {
  let mut named = json!({ "provider": taken.provider, "reason": taken.took.reason()? });

  for (field, held) in [("code", taken.took.code()), ("detail", taken.took.detail())] {
    if let Some(held) = held {
      named[field] = Value::String(held.to_owned());
    }
  }

  Some(named)
}

// The act kept and told, and carried in the caller's voice where they have one; the message answered as it now
// stands, with every provider that did not carry the act named beside it.
async fn acted(
  receiver: &Receiver,
  by: &Caller,
  (room, message): (i64, i64),
  act: record::Act<'_>,
  send: ChatSend,
) -> Answered {
  // A messenger the message still waits for holds no copy of it, and will be sent it as it then stands: that it
  // took no edit or delete is not told. Read before the act, since a delete takes the rows.
  let waiting = if matches!(act, record::Act::Edit { .. } | record::Act::Delete { .. }) {
    resends::waiting_for(receiver.db(), (room, message)).await.map_err(store)?
  } else {
    Default::default()
  };

  record::act(receiver.db(), room, message, act).await.map_err(store)?;
  receiver.news().publish(&crate::events::message_changed(room, message));
  let mut held_back: Vec<Value> = vec![];

  if let Some(by) = by.said_by("") {
    let tags = crate::receiver::wake::agents::name_tags(receiver).await;
    let holders = crate::receiver::wake::agents::service_holders(receiver, room)
      .await
      .map_err(room_unread)?;

    held_back = providers::carry_act(
      receiver.db(),
      receiver.roads(),
      (room, message),
      &send,
      Some(&by),
      &holders,
      |agent| crate::receiver::wake::agents::prefix_in(&tags, agent),
    )
    .await
    .into_iter()
    .filter(|taken| taken.took != Carriage::NoCopy || !waiting.contains(&taken.provider))
    .filter_map(not_carried)
    .collect();
  }

  let shaped = message_shape(receiver, room, message).await.map_err(store)?;
  let mut answer = shaped.unwrap_or_else(|| json!({}));

  if !held_back.is_empty()
    && let Some(fields) = answer.as_object_mut()
  {
    fields.insert("notCarried".to_owned(), Value::Array(held_back));
  }

  answered(answer)
}

#[derive(Deserialize)]
pub struct Emoji {
  emoji: String,
}

/// The caller's reaction put on a message.
pub async fn react(
  State(served): State<Served>,
  Path((_, message)): Path<(i64, i64)>,
  asked: HeaderMap,
  writable: WritableRoom,
) -> Answered {
  let room = writable.room;
  let receiver: Receiver = (*served.receiver).clone();
  let wanted = read::<Emoji>(writable.writer.body())?;

  if wanted.emoji.trim().is_empty() {
    return Err(refused(StatusCode::BAD_REQUEST, "bad-request", "A reaction names an emoji."));
  }

  let by = caller(&receiver, &asked, room).await?;

  standing(&receiver, room, message).await?;

  let reactor = by.number.to_string();
  let send = ChatSend::Reaction {
    message_id: message,
    emoji: wanted.emoji.trim().to_owned(),
  };

  acted(
    &receiver,
    &by,
    (room, message),
    record::Act::Reaction {
      by: &reactor,
      emoji: wanted.emoji.trim(),
    },
    send,
  )
  .await
}

/// The caller's reaction taken off a message.
pub async fn unreact(
  State(served): State<Served>,
  Path((_, message)): Path<(i64, i64)>,
  asked: HeaderMap,
  writable: WritableRoom,
) -> Answered {
  let room = writable.room;
  let receiver: Receiver = (*served.receiver).clone();

  let by = caller(&receiver, &asked, room).await?;

  standing(&receiver, room, message).await?;

  let reactor = by.number.to_string();
  let send = ChatSend::Reaction {
    message_id: message,
    emoji: String::new(),
  };

  acted(
    &receiver,
    &by,
    (room, message),
    record::Act::Reaction {
      by: &reactor,
      emoji: "",
    },
    send,
  )
  .await
}

#[derive(Deserialize)]
pub struct Pinned {
  on: bool,
}

/// A message pinned, or unpinned, by anyone signed in.
pub async fn pin(
  State(served): State<Served>,
  Path((_, message)): Path<(i64, i64)>,
  asked: HeaderMap,
  writable: WritableRoom,
) -> Answered {
  let room = writable.room;
  let receiver: Receiver = (*served.receiver).clone();
  let wanted = read::<Pinned>(writable.writer.body())?;

  let by = caller(&receiver, &asked, room).await?;

  standing(&receiver, room, message).await?;

  let send = ChatSend::Pin {
    message_id: message,
    on: wanted.on,
    silent: true,
  };

  acted(&receiver, &by, (room, message), record::Act::Pin { on: wanted.on }, send).await
}

#[derive(Deserialize)]
pub struct Edited {
  text: String,
}

/// The caller's own message edited.
pub async fn edit(
  State(served): State<Served>,
  Path((_, message)): Path<(i64, i64)>,
  asked: HeaderMap,
  writable: WritableRoom,
) -> Answered {
  let room = writable.room;
  let receiver: Receiver = (*served.receiver).clone();
  let wanted = read::<Edited>(writable.writer.body())?;

  if wanted.text.trim().is_empty() {
    return Err(refused(
      StatusCode::BAD_REQUEST,
      "bad-request",
      "An edit names the message's new words.",
    ));
  }

  let by = caller(&receiver, &asked, room).await?;
  let kept = standing(&receiver, room, message).await?;

  if !by.said(&kept) {
    return Err(code(&MessageActRefusal::MessageForbidden { room, message }));
  }

  let text = wanted.text;
  let send = ChatSend::Edit {
    message_id: message,
    text: text.clone(),
  };

  acted(&receiver, &by, (room, message), record::Act::Edit { text: &text }, send).await
}

/// The caller's own message deleted, or any where the caller governs the room (docs/receiver.md, 「Who governs a
/// room」), never in another account's private room.
pub async fn delete(
  State(served): State<Served>,
  Path((_, message)): Path<(i64, i64)>,
  asked: HeaderMap,
  writable: WritableRoom,
) -> Answered {
  let room = writable.room;
  let receiver: Receiver = (*served.receiver).clone();

  let by = caller(&receiver, &asked, room).await?;
  let kept = standing(&receiver, room, message).await?;

  if !by.said(&kept) && !super::governs_room(&receiver, &by.user, room).await? {
    return Err(code(&MessageActRefusal::MessageForbidden { room, message }));
  }

  let resends = receiver.data_root().resends();

  acted(
    &receiver,
    &by,
    (room, message),
    record::Act::Delete { resends: &resends },
    ChatSend::Delete {
      message_id: message,
    },
  )
  .await
}

/// The caller's own message sent again to each messenger its send is held for, each claimed once however often it
/// is asked; answered as the message stands, the sends going on behind the answer.
pub async fn resend(
  State(served): State<Served>,
  Path((_, message)): Path<(i64, i64)>,
  asked: HeaderMap,
  writable: WritableRoom,
) -> Answered {
  let room = writable.room;
  let receiver: Receiver = (*served.receiver).clone();

  let by = caller(&receiver, &asked, room).await?;
  let kept = standing(&receiver, room, message).await?;

  if !by.said(&kept) {
    return Err(code(&MessageActRefusal::MessageForbidden { room, message }));
  }

  locked(&receiver, room).await?;
  resends::again(&receiver, room, message).await.map_err(store)?;

  let shaped = message_shape(&receiver, room, message).await.map_err(store)?;

  answered(shaped.unwrap_or_else(|| json!({})))
}

/// The stickers the record keeps, each by its emoji.
pub async fn stickers() -> Answered {
  let items: Vec<Value> = ROADS.record.stickers.iter().map(|emoji| json!({ "emoji": emoji })).collect();

  answered(json!({ "items": items }))
}

/// A sticker of the record's set sent as the caller: a message of their own, carried as their words are.
pub async fn sticker(
  State(served): State<Served>,
  asked: HeaderMap,
  writable: WritableRoom,
) -> Result<(StatusCode, Json<Value>), Refusal> {
  let room = writable.room;
  let receiver: Receiver = (*served.receiver).clone();
  let wanted = read::<Emoji>(writable.writer.body())?;

  let by = caller(&receiver, &asked, room).await?;
  let emoji = wanted.emoji.trim().to_owned();

  if !ROADS.record.stickers.contains(&emoji) {
    return Err(code(&MessageActRefusal::UnknownSticker { emoji }));
  }

  let name = rows::shown_name(receiver.db(), room, by.number, Road::Record.key())
    .await
    .map_err(store)?
    .unwrap_or_else(|| by.number.to_string());
  let kept = record::Kept {
    chat_id: room,
    number: None,
    text: &emoji,
    reply_to: None,
    via: Road::Record.key(),
    sender_id: Some(by.number),
    name: &name,
    agent: None,
    voice: None,
    line: None,
    files_follow: false,
  };
  let message = record::keep(receiver.db(), receiver.news(), &People::of(&receiver), kept)
    .await
    .map_err(store)?;

  record::mark_sticker(receiver.db(), room, message).await.map_err(store)?;

  if let Some(said_by) = by.said_by(&name) {
    let delivery = Delivery {
      quoted_passage: None,
      chat_id: room,
      message_id: message,
      reply_to: None,
      said_by,
      prefix: None,
      standing: vec![Road::Record.key().to_owned()],
      barred: vec![],
      carried: Carried::Send(ChatSend::Sticker(ChatSticker::Emoji {
        emoji: emoji.clone(),
      })),
    };

    receiver.speech().deliver(&delivery).await;
  }

  let shaped = message_shape(&receiver, room, message).await.map_err(store)?;

  Ok((StatusCode::CREATED, Json(shaped.unwrap_or(Value::Null))))
}

/// The room's pinned messages, newest pin first.
pub async fn pins(State(served): State<Served>, Path(room): Path<i64>) -> Answered {
  let receiver: Receiver = (*served.receiver).clone();
  let pinned = all(
    receiver.db(),
    r#"SELECT "message_id" FROM "messages" WHERE "chat_id" = $1 AND "pinned_at" IS NOT NULL AND "deleted_at" IS NULL
       ORDER BY "pinned_at" DESC, "rowid" DESC"#,
    vec![room.into()],
  )
  .await
  .map_err(store)?;
  let mut items: Vec<Value> = vec![];

  for row in pinned {
    let Ok(message) = row.try_get::<i64>("", "message_id") else { continue };

    if let Some(shaped) = message_shape(&receiver, room, message).await.map_err(store)? {
      items.push(shaped);
    }
  }

  answered(json!({ "items": items }))
}

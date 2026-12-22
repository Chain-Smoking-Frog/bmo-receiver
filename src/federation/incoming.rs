//! What a federated room's kept events come to here: the messages they carry opened and kept in the room as
//! words that arrived in it, deletions and removals taken out of it, and the profiles of the other servers'
//! people and supervisors put on their numbers. Every pass reads the whole room and does what is not yet done,
//! so an event that counts only later, or whose key arrives later, is shown then.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use ::federation::crypto::{self, FileRef, MessageContent, Plaintext};
use ::federation::events::{EpochKeyContent, Event, Kind, RedactContent};
use ::federation::ids::{EventId, Local, RoomId, ServerName, UserId};
use ::federation::resolve::{Resolution, resolve};
use bmo_chat_client::ChatFileKind;
use receiver_policy::roads::ROADS;

use super::intake::NotTaken;
use super::{Federation, governance, profiles, store};
use crate::accounts;
use crate::now_ms;
use crate::receiver::files::{Handed, Source, placed};
use crate::receiver::{Context, Inbound, Receiver, ownership, rows};
use crate::roads::record;
use crate::store::{Fault, one};

/// The record's sender number for a person or a supervisor of another server, made where it has none.
pub async fn number_of(receiver: &Receiver, user: &UserId) -> Result<i64, Fault> {
  let key = match user.local() {
    Local::Account(_) => format!("{}{user}", ownership::REMOTE_PERSON),
    _ => format!("federation:agent:{user}"),
  };

  accounts::numbered(receiver.db(), &key).await
}

/// The blob named `hash`, from what this server keeps or else from the first of `servers` that serves it.
pub async fn blob(
  receiver: &Receiver,
  federation: &Federation,
  room: RoomId,
  file: &FileRef,
  servers: &[ServerName],
) -> Result<Vec<u8>, NotTaken> {
  let hash = file.hash.to_string();
  let kept = tokio::fs::read(federation.folder.join("media").join(&hash)).await;
  if let Ok(blob) = kept {
    return Ok(crypto::decrypt_file(file.hash, &file.key, &blob)?);
  }
  let secret = federation.keys()?.current();
  let path = format!("/federation/v1/media/{hash}");
  for server in servers.iter().filter(|server| **server != federation.name) {
    let method = reqwest::Method::GET;
    let Ok(blob) = federation.client.send(server, method, &path, None, &secret).await else {
      continue;
    };
    let Ok(opened) = crypto::decrypt_file(file.hash, &file.key, &blob) else { continue };
    super::outgoing::keep_blob(receiver.db(), federation, room, &hash, &blob).await?;

    return Ok(opened);
  }

  Err(NotTaken::Store(Fault::new(format!("no server of the room served the file {hash}"))))
}

// A file of another server's message, opened.
struct Opened {
  name: String,
  mime: String,
  bytes: Vec<u8>,
}

impl Handed for Opened {
  fn id(&self) -> &str {
    "0"
  }

  fn name(&self) -> &str {
    &self.name
  }

  fn mime(&self) -> &str {
    &self.mime
  }

  fn kind(&self) -> Option<ChatFileKind> {
    None
  }

  async fn bytes(&self) -> io::Result<Vec<u8>> {
    Ok(self.bytes.clone())
  }

  async fn filed_at(&self, path: &Path, _spool: &Path) -> io::Result<()> {
    placed(path, Source::Bytes(&self.bytes)).await
  }
}

/// The servers a file of the room is asked of: `first`, whose it is, then every other that may keep a copy.
pub fn holders(known: &Resolution, first: &ServerName) -> Vec<ServerName> {
  let others = known.state.current_servers().into_iter().filter(|server| *server != first).cloned();

  std::iter::once(first.clone()).chain(others).collect()
}

// Opens the keys of the epochs this server does not hold yet.
async fn open_epochs(
  receiver: &Receiver,
  federation: &Federation,
  room: RoomId,
  events: &BTreeMap<EventId, &Event>,
  known: &Resolution,
) -> Result<(), NotTaken> {
  let mut held = store::epoch_keys(receiver.db(), room).await?;
  let secrets = federation.keys()?.opening();
  for id in &known.order {
    let Some(event) = events.get(id).filter(|event| event.body.kind == Kind::EpochKey) else {
      continue;
    };
    if held.contains_key(id) || !known.is_authentic(id) {
      continue;
    }
    let Ok(content) = serde_json::from_value::<EpochKeyContent>(event.body.content.clone()) else {
      continue;
    };
    let opened = secrets
      .iter()
      .find_map(|secret| crypto::open_epoch(room, *id, &content, &federation.name, secret).ok());
    for (epoch, key) in opened.into_iter().flatten() {
      store::keep_epoch(receiver.db(), room, epoch, &key).await?;
      held.insert(epoch, key);
    }
  }

  Ok(())
}

// The message let go from the room, where it still stands.
async fn delete(receiver: &Receiver, chat: i64, message: i64) -> Result<(), Fault> {
  let standing = one(
    receiver.db(),
    r#"SELECT 1 FROM "messages" WHERE "chat_id" = $1 AND "message_id" = $2 AND "deleted_at" IS NULL"#,
    vec![chat.into(), message.into()],
  )
  .await?;
  if standing.is_some() {
    let resends = receiver.data_root().resends();

    record::act(receiver.db(), chat, message, record::Act::Delete { resends: &resends }).await?;
    receiver.news().publish(&crate::events::message_changed(chat, message));
  }

  Ok(())
}

// Another server's message kept in the room as words that arrived in it, and the agents it calls for woken.
async fn arrived(
  receiver: &Receiver,
  federation: &Federation,
  (room, known): (RoomId, &Resolution),
  chat: i64,
  (id, event): (EventId, &Event),
  plaintext: Plaintext,
  reply_to: Option<i64>,
) -> Result<Option<i64>, NotTaken> {
  let file = match &plaintext.file {
    Some(named) => {
      let servers = holders(known, &event.body.origin);
      // A file that cannot be had now leaves its name in the message's place.
      Some(match blob(receiver, federation, room, named, &servers).await {
        Ok(bytes) => Ok(Opened {
          name: named.name.clone(),
          mime: named.mime.clone(),
          bytes,
        }),
        Err(why) => {
          eprintln!("bmo-receiver: federated room {room}: {why}");

          Err(named.name.clone())
        }
      })
    }
    None => None,
  };
  let (file, missing) = match file {
    Some(Ok(file)) => (Some(file), None),
    Some(Err(name)) => (None, Some(name)),
    None => (None, None),
  };
  let message = record::next_number(receiver.db(), chat).await?;
  if !store::claim(receiver.db(), room, id, chat, message).await? {
    return Ok(None);
  }
  let sender = number_of(receiver, &event.body.sender).await?;
  let name = profiles::name_of(receiver, sender, &event.body.sender).await?;
  let text = match missing {
    Some(name) if plaintext.text.is_empty() => format!("[{name}]"),
    Some(name) => format!("{}\n[{name}]", plaintext.text),
    None => plaintext.text,
  };
  let inbound = Inbound {
    chat_id: chat,
    message_id: message,
    sender_id: Some(sender),
    sender_name: name,
    sent_at: event.body.origin_ts.min(now_ms()),
    text,
    image_path: None,
    image_state: None,
    transcript: None,
    voice_seconds: None,
    voice_state: None,
    reply_to_message_id: reply_to,
    quoted_passage: None,
    via: ROADS.federation.key.clone(),
    reader_account: None,
    mode: None,
    via_reader: None,
    agents_own: None,
    album: None,
  };
  let context = Context {
    carries_file: file.is_some(),
    ..Context::default()
  };
  let facts = receiver.roads().room_facts(chat).await.map_err(Fault::new)?;
  let woken = match receiver.message_kept(&inbound, &context, facts).await {
    Ok(woken) => woken,
    Err(why) => {
      store::unclaim(receiver.db(), room, id).await?;

      return Err(shown(why));
    }
  };
  if let Some(file) = file {
    crate::receiver::files::keep(receiver.db(), receiver.data_root(), &inbound, &[file]).await?;
  }
  receiver.news().message(chat, message);
  // Another server's supervisor wakes nobody where the room's supervisors do not answer each other.
  let silent = matches!(event.body.sender.local(), Local::Supervisor(_))
    && !known.state.settings.supervisors_answer_each_other;
  if woken && !silent {
    // As the row now stands, its picture with it.
    let kept = rows::message(receiver.db(), chat, message, &inbound.via).await?;
    receiver.message_woken(&kept.unwrap_or(inbound), facts).await.map_err(shown)?;
  }

  Ok(Some(message))
}

fn shown(why: crate::receiver::NotReceived) -> NotTaken {
  NotTaken::Store(Fault::new(why.to_string()))
}

/// Shows what a federated room's events come to; nothing for a room this server has not come into yet.
pub async fn apply(receiver: &Receiver, room: RoomId) -> Result<(), NotTaken> {
  let Some(federation) = receiver.federation() else { return Ok(()) };
  let _one_at_a_time = federation.showing.lock().await;
  let Some(chat) = store::chat_of(receiver.db(), room).await? else { return Ok(()) };
  let all = store::events(receiver.db(), room).await?;
  let known = resolve(room, &all)?;
  let mut events = BTreeMap::new();
  for event in &all {
    events.insert(event.id()?, event);
  }
  governance::settle(receiver, federation, chat, &all, &known).await?;
  open_epochs(receiver, federation, room, &events, &known).await?;
  profiles::apply(receiver, federation, room, &events, &known).await?;

  let held = store::epoch_keys(receiver.db(), room).await?;
  let mut mapped = store::mapped(receiver.db(), room).await?;
  for id in &known.order {
    let Some(event) = events.get(id).filter(|_| known.is_valid(id)) else { continue };
    match event.body.kind {
      // This server's own messages were kept as they were written.
      Kind::Message if event.body.origin != federation.name && !mapped.contains_key(id) => {
        let Ok(content) = serde_json::from_value::<MessageContent>(event.body.content.clone()) else {
          continue;
        };
        let Some(key) = held.get(&content.epoch) else { continue };
        let Ok(plaintext) = crypto::decrypt_message(room, &event.body.sender, &content, key) else {
          continue;
        };
        let reply_to = plaintext.reply_to.and_then(|replied| mapped.get(&replied).copied());
        let said = (*id, *event);
        if let Some(message) =
          arrived(receiver, federation, (room, &known), chat, said, plaintext, reply_to).await?
        {
          mapped.insert(*id, message);
        }
      }
      Kind::Redact => {
        let target = serde_json::from_value::<RedactContent>(event.body.content.clone()).ok();
        if let Some(message) = target.and_then(|target| mapped.get(&target.event)) {
          delete(receiver, chat, *message).await?;
        }
      }
      _ => {}
    }
  }
  // A removal that arrives late voids what was already shown.
  for (event, message) in &mapped {
    if !known.is_valid(event) {
      delete(receiver, chat, *message).await?;
    }
  }

  Ok(())
}

//! A kept message of this server's people and supervisors written to its federated room: encrypted under the
//! room's current key, signed as who said it and queued for the other servers. A file goes as an encrypted blob
//! the message names, served to them.

use std::sync::Arc;

use ::federation::crypto::{self, FileRef, Plaintext, RoomKey};
use ::federation::events::Kind;
use ::federation::ids::{EventId, RoomId, UserId};
use ::federation::resolve::{Resolution, resolve};
use bmo_chat_client::{ChatSend, ChatSticker};
use futures_util::future::BoxFuture;
use receiver_codes::{Code, FederationRefusal};
use receiver_policy::roads::ROADS;
use sea_orm::DatabaseConnection;
use serde_json::json;

use super::intake::{self, NotTaken};
use super::keys::drawn;
use super::{Federation, store, supervisors};
use crate::now_ms;
use crate::roads::Federated;
use crate::roads::providers::{self, Carriage, Carried, Delivery, Outcome, SaidBy};
use crate::store::Fault;

/// What carries a federated room's lines, for the roads.
pub struct Outgoing {
  pub db: DatabaseConnection,
  pub federation: Arc<Federation>,
}

// A file as a message carries it, before it is encrypted.
struct Attached {
  name: String,
  mime: String,
  bytes: Vec<u8>,
}

#[derive(Debug, thiserror::Error)]
enum Unwritten {
  #[error(transparent)]
  NotTaken(#[from] NotTaken),
  #[error("{0}")]
  Other(String),
  #[error("{0}")]
  Spent(FederationRefusal),
}

impl From<Fault> for Unwritten {
  fn from(why: Fault) -> Self {
    Self::NotTaken(why.into())
  }
}

impl From<::federation::Error> for Unwritten {
  fn from(why: ::federation::Error) -> Self {
    Self::NotTaken(why.into())
  }
}

impl From<std::io::Error> for Unwritten {
  fn from(why: std::io::Error) -> Self {
    Self::Other(why.to_string())
  }
}

fn carried(written: Result<(), Unwritten>) -> Carriage {
  match written {
    Ok(()) => Carriage::Carried,
    Err(why) => Carriage::Refused {
      outcome: Outcome::Unsure,
      code: match &why {
        Unwritten::Spent(refusal) => refusal.code(),
        _ => "federation-denied",
      }
      .to_owned(),
      why: why.to_string(),
      files: Vec::new(),
    },
  }
}

impl Federated for Outgoing {
  fn deliver<'a>(&'a self, delivery: &'a Delivery) -> BoxFuture<'a, Carriage> {
    Box::pin(async move { carried(self.write(delivery).await) })
  }

  fn delete<'a>(&'a self, chat_id: i64, message_id: i64, by: &'a SaidBy) -> BoxFuture<'a, Carriage> {
    Box::pin(async move { carried(self.redact(chat_id, message_id, by).await) })
  }
}

/// Draws the room's next key, sealed to each of its servers, and writes it as `sender`: the epoch and its key.
pub async fn epoch(
  db: &DatabaseConnection,
  federation: &Federation,
  room: RoomId,
  known: &Resolution,
  sender: UserId,
) -> Result<(EventId, RoomKey), NotTaken> {
  let held = store::epoch_keys(db, room).await?;
  let key = RoomKey(drawn());
  let content = crypto::new_epoch(&known.state, &key, &held, &mut drawn)?;
  let content =
    serde_json::to_value(content).map_err(|why| NotTaken::Store(Fault::new(why.to_string())))?;
  let id = intake::emit(db, federation, room, sender, Kind::EpochKey, content).await?;
  store::keep_epoch(db, room, id, &key).await?;

  Ok((id, key))
}

/// Encrypts a file, keeps the blob where the room's other servers ask for it and answers what names it.
pub async fn attach(
  db: &DatabaseConnection,
  federation: &Federation,
  room: RoomId,
  name: String,
  mime: String,
  bytes: &[u8],
) -> Result<FileRef, NotTaken> {
  if bytes.len() as u64 > ROADS.federation.file_bytes {
    return Err(NotTaken::Store(Fault::new(format!("{name} is larger than a federated room takes"))));
  }
  let key = RoomKey(drawn());
  let mut nonce = [0; 24];
  nonce.copy_from_slice(&drawn()[..24]);
  let (hash, blob) = crypto::encrypt_file(&key, bytes, nonce)?;
  keep_blob(db, federation, room, &hash.to_string(), &blob).await?;

  Ok(FileRef {
    hash,
    key,
    name,
    mime,
  })
}

/// Keeps an encrypted blob of a room, to be served to its servers.
pub async fn keep_blob(
  db: &DatabaseConnection,
  federation: &Federation,
  room: RoomId,
  hash: &str,
  blob: &[u8],
) -> Result<(), NotTaken> {
  let folder = federation.folder.join("media");
  let failed = |why: std::io::Error| NotTaken::Store(Fault::new(why.to_string()));
  tokio::fs::create_dir_all(&folder).await.map_err(failed)?;
  tokio::fs::write(folder.join(hash), blob).await.map_err(failed)?;
  store::keep_media(db, room, hash, now_ms()).await?;

  Ok(())
}

impl Outgoing {
  // Who the room knows the message's author as; none for a line of the receiver's own, which stays here.
  async fn author(&self, chat_id: i64, message_id: i64, by: &SaidBy) -> Result<Option<UserId>, Unwritten> {
    let server = self.federation.name.clone();

    Ok(match by {
      SaidBy::Account { account, .. } | SaidBy::Person { account } => {
        Some(UserId::account(*account, server)?)
      }
      SaidBy::Agent { .. } => {
        let agent = providers::message_agent(&self.db, chat_id, message_id)
          .await
          .ok_or_else(|| Unwritten::Other("the message names no agent".to_owned()))?;

        Some(UserId::supervisor(&agent, server)?)
      }
      SaidBy::Room => None,
    })
  }

  async fn room(&self, chat_id: i64) -> Result<(RoomId, Resolution), Unwritten> {
    let room = store::room_of(&self.db, chat_id).await?.ok_or(NotTaken::NoRoom)?;
    let known = resolve(room, &store::events(&self.db, room).await?)?;

    Ok((room, known))
  }

  // The message's own words and the files it carries.
  async fn parts(&self, delivery: &Delivery) -> Result<(String, Vec<Attached>), Unwritten> {
    let attached = |name: &str, mime: &str, bytes: Vec<u8>| Attached {
      name: name.to_owned(),
      mime: mime.to_owned(),
      bytes,
    };
    let typed = |name: &str| mime_guess::from_path(name).first_or_octet_stream().to_string();

    Ok(match &delivery.carried {
      Carried::Files { files, caption } => {
        let mut read = Vec::new();
        for file in files {
          read.push(attached(&file.name, &file.mime, file.bytes.read().await?));
        }

        (caption.clone(), read)
      }
      Carried::Voice { audio, caption } => {
        (caption.clone(), vec![attached("voice.ogg", "audio/ogg", audio.read().await?)])
      }
      Carried::Send(send) => match send {
        ChatSend::Text { text, .. } => (text.clone(), Vec::new()),
        ChatSend::Sticker(ChatSticker::Emoji { emoji }) => (emoji.clone(), Vec::new()),
        ChatSend::Document { bytes, file_name } => {
          (String::new(), vec![attached(file_name, &typed(file_name), bytes.read().await?)])
        }
        ChatSend::Audio { audio, file_name } => {
          (String::new(), vec![attached(file_name, &typed(file_name), audio.read().await?)])
        }
        ChatSend::Voice {
          audio,
          said,
          caption,
          ..
        } => (
          caption.clone().unwrap_or_else(|| said.clone()),
          vec![attached("voice.ogg", "audio/ogg", audio.read().await?)],
        ),
        ChatSend::Photo { caption, .. } | ChatSend::Album { caption, .. } => (
          caption.clone().unwrap_or_default(),
          self.pictures(delivery.chat_id, delivery.message_id).await?,
        ),
        _ => return Err(Unwritten::Other("a federated room carries no such send".to_owned())),
      },
    })
  }

  // A picture send names its pictures by address, so they are read as the record keeps them.
  async fn pictures(&self, chat_id: i64, message_id: i64) -> Result<Vec<Attached>, Unwritten> {
    let row = crate::receiver::rows::message(&self.db, chat_id, message_id, &ROADS.federation.key).await?;
    let first = row
      .and_then(|row| row.image_path)
      .ok_or_else(|| Unwritten::Other("the message keeps no picture".to_owned()))?;
    let mut read = Vec::new();
    for path in crate::receiver::files::pictures_of(&first, message_id) {
      let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
      let mime = mime_guess::from_path(&path).first_or_octet_stream().to_string();
      read.push(Attached {
        bytes: tokio::fs::read(&path).await?,
        name,
        mime,
      });
    }

    Ok(read)
  }

  async fn write(&self, delivery: &Delivery) -> Result<(), Unwritten> {
    let (chat_id, message_id) = (delivery.chat_id, delivery.message_id);
    let Some(sender) = self.author(chat_id, message_id, &delivery.said_by).await? else {
      return Ok(());
    };
    let (room, known) = self.room(chat_id).await?;
    if !known.state.members.contains_key(&sender) {
      return Err(Unwritten::Other(format!("{sender} is no member of the federated room")));
    }
    if let Some(limit) = supervisors::spent(&self.db, room, &sender).await? {
      return Err(Unwritten::Spent(FederationRefusal::FederationSupervisorLimit { limit }));
    }
    let (text, files) = self.parts(delivery).await?;
    let held = store::epoch_keys(&self.db, room).await?;
    let standing = known
      .state
      .epoch
      .as_ref()
      .filter(|_| !known.state.needs_epoch())
      .and_then(|(id, _)| Some((*id, held.get(id)?.clone())));
    let (epoch, key) = match standing {
      Some(standing) => standing,
      None => epoch(&self.db, &self.federation, room, &known, sender.clone()).await?,
    };
    let reply_to = match delivery.reply_to {
      Some(replied) => store::events_of(&self.db, chat_id, replied).await?.first().copied(),
      None => None,
    };

    // The words go with the first file, and each further file as a message of its own.
    let mut files = files.into_iter().map(Some).collect::<Vec<_>>();
    if files.is_empty() {
      files.push(None);
    }
    for (place, file) in files.into_iter().enumerate() {
      let file = match file {
        Some(file) => {
          Some(attach(&self.db, &self.federation, room, file.name, file.mime, &file.bytes).await?)
        }
        None => None,
      };
      let plaintext = Plaintext {
        text: if place == 0 { text.clone() } else { String::new() },
        reply_to: reply_to.filter(|_| place == 0),
        file,
      };
      let mut nonce = [0; 24];
      nonce.copy_from_slice(&drawn()[..24]);
      let content = crypto::encrypt_message(room, &sender, epoch, &key, &plaintext, nonce)?;
      let content = serde_json::to_value(content).map_err(|why| Unwritten::Other(why.to_string()))?;
      let id =
        intake::emit(&self.db, &self.federation, room, sender.clone(), Kind::Message, content).await?;
      store::claim(&self.db, room, id, chat_id, message_id).await?;
    }

    Ok(())
  }

  async fn redact(&self, chat_id: i64, message_id: i64, by: &SaidBy) -> Result<(), Unwritten> {
    let Some(sender) = self.author(chat_id, message_id, by).await? else {
      return Ok(());
    };
    let (room, _) = self.room(chat_id).await?;
    for event in store::events_of(&self.db, chat_id, message_id).await? {
      let content = json!({ "event": event });
      intake::emit(&self.db, &self.federation, room, sender.clone(), Kind::Redact, content).await?;
    }

    Ok(())
  }
}

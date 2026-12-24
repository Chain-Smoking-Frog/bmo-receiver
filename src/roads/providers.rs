//! A room's chat providers (docs/receiver.md, 「A room's chat providers」): which of the roads a room is on, as one
//! setting of its registration, and every message kept in the room carried to each of them it does not already
//! stand on. The room's record is a provider like any other and holds every kept message by being the archive;
//! each chat service on the list is handed the message through its own `POST /sends`, tagged, and the number it
//! gave its copy is kept, so its echo is known for the message already kept. Nothing here names a provider.

use std::path::Path;

use bmo_chat_client::{
  AlbumItem, ChatCapability, ChatMention, ChatSend, ChatSendRequest, ChatVoice, ClientFailure, ErrorCode,
  FileBody, FileItem,
};
use receiver_client::UnsentFile;
use receiver_codes::OwnerSendRefusal;
use receiver_ports::chat::Chat;
use sea_orm::{ConnectionTrait, DatabaseConnection, TransactionTrait};

use super::added;
use super::{Facts, Road, Roads};
use crate::receiver::rows::stands_after;
use crate::{Fault, all, now_ms, one, run};

/// A provider a room may be on: its key, what it is called, the verbs it performs, whether it lists the rooms and the
/// contacts of its account, finds people by name beyond them, and starts a one-to-one or a group (docs/receiver.md, 「Adding a room」), and the largest file it takes, where it declares one (docs/api.md, 「Sends」).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Provider {
  pub key: String,
  pub label: String,
  pub can: Vec<String>,
  pub lists_rooms: bool,
  pub lists_contacts: bool,
  pub finds_people: bool,
  pub starts_chats: bool,
  pub starts_groups: bool,
  pub file_bytes: Option<u64>,
  /// The app registration a person's own account needs on it, as it declares one.
  pub registration: Option<bmo_chat_client::ChatRegistration>,
  /// How a person's node is asked whether it holds what the provider reads a person's account through there.
  pub node_probe: Option<bmo_chat_client::ChatNodeProbe>,
  /// What a person's own account signs in with on it, as it declares that.
  pub sign_in: Option<bmo_chat_client::ChatSignIn>,
  /// The ways a person's messenger account on it is read, as it declares them; none offers both.
  pub account_ways: Vec<String>,
}

/// Every provider a room may be on: the room's record, which lists no rooms and takes no mode, then each chat
/// service the configuration lists, as it declares itself now.
pub async fn every(roads: &Roads) -> Vec<Provider> {
  let record = roads.facts(&Road::Record).await;
  let mut providers = vec![Provider {
    key: Road::Record.key().to_owned(),
    label: record.label,
    can: record.can,
    lists_rooms: false,
    lists_contacts: false,
    finds_people: false,
    starts_chats: false,
    starts_groups: false,
    file_bytes: record.file_bytes,
    registration: None,
    node_probe: None,
    sign_in: None,
    account_ways: Vec::new(),
  }];

  for key in roads.chats().names() {
    let declared = roads.declaration_now(key).await;

    providers.push(Provider {
      key: key.to_owned(),
      label: declared.as_ref().map_or_else(|| key.to_owned(), |declared| declared.label.clone()),
      can: declared.as_ref().map(|declared| Facts::of(declared).can).unwrap_or_default(),
      lists_rooms: declared.as_ref().is_some_and(added::lists_rooms),
      lists_contacts: declared
        .as_ref()
        .is_some_and(|declared| added::can(declared, ChatCapability::ContactList)),
      finds_people: declared
        .as_ref()
        .is_some_and(|declared| added::can(declared, ChatCapability::FindPeople)),
      starts_chats: declared
        .as_ref()
        .is_some_and(|declared| added::can(declared, ChatCapability::StartChat)),
      starts_groups: declared
        .as_ref()
        .is_some_and(|declared| added::can(declared, ChatCapability::StartGroup)),
      file_bytes: declared.as_ref().and_then(|declared| declared.dialect.limits.file_bytes),
      registration: declared.as_ref().and_then(|declared| declared.registration.clone()),
      node_probe: declared.as_ref().and_then(|declared| declared.node_probe.clone()),
      sign_in: declared.as_ref().and_then(|declared| declared.sign_in.clone()),
      account_ways: declared.as_ref().map(|declared| declared.account_ways.clone()).unwrap_or_default(),
    });
  }

  if roads.federation().is_some() {
    let facts = Facts::federation();

    providers.push(Provider {
      key: facts.key,
      label: facts.label,
      can: facts.can,
      file_bytes: facts.file_bytes,
      ..providers[0].clone()
    });
  }

  providers
}

/// Whether a key names a provider a room may be on.
pub fn stands(roads: &Roads, key: &str) -> bool {
  key == Road::Record.key()
    || (key == Road::Federation.key() && roads.federation().is_some())
    || roads.chats().road(key).is_some()
}

/// A room's providers in order, and whether the list was set rather than read off what the room holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
  pub providers: Vec<String>,
  pub chosen: bool,
}

/// The providers a room is on: the list set for it, or, where none was, every provider that handed it a message
/// or kept one in it, in the order each first did, and the chat service that says the room is its own.
pub async fn listed(db: &DatabaseConnection, roads: &Roads, chat_id: i64) -> Result<Listed, Fault> {
  let chosen: Vec<String> = all(
    db,
    r#"SELECT "provider" FROM "room_providers" WHERE "chat_id" = $1 ORDER BY "place""#,
    vec![chat_id.into()],
  )
  .await?
  .iter()
  .map(|row| row.try_get::<String>("", "provider"))
  .collect::<Result<_, _>>()?;

  if !chosen.is_empty() {
    return Ok(Listed {
      providers: chosen,
      chosen: true,
    });
  }

  let held: Vec<String> = all(
    db,
    r#"SELECT "via" FROM "messages" WHERE "chat_id" = $1 AND "via" IS NOT NULL
       GROUP BY "via" ORDER BY MIN("rowid")"#,
    vec![chat_id.into()],
  )
  .await?
  .iter()
  .map(|row| row.try_get::<String>("", "via"))
  .collect::<Result<_, _>>()?;

  let mut providers: Vec<String> = held.into_iter().filter(|key| stands(roads, key)).collect();

  if let Some(own) = roads.room_road(chat_id).await?
    && !providers.contains(&own)
  {
    providers.push(own);
  }

  Ok(Listed {
    providers,
    chosen: false,
  })
}

/// The largest file a room takes: the chat service on its list declaring the smallest limit, and that limit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileLimit {
  pub provider: String,
  pub bytes: u64,
}

impl FileLimit {
  /// Why a file of `size` bytes is turned away before anything is kept or goes: past the limit.
  pub fn turns_away(&self, name: &str, size: u64) -> Option<OwnerSendRefusal> {
    (size > self.bytes).then(|| OwnerSendRefusal::TooLarge {
      name: name.to_owned(),
      size_bytes: size,
      largest_bytes: self.bytes,
      provider: self.provider.clone(),
    })
  }
}

/// The largest file a room takes (docs/api.md, 「Sends」): the smallest any chat service on its list of providers
/// declares, as its kept declaration says; none where none of them declares one, so the room takes any size.
pub async fn file_limit(
  db: &DatabaseConnection,
  roads: &Roads,
  chat_id: i64,
) -> Result<Option<FileLimit>, Fault> {
  let listed = listed(db, roads, chat_id).await?;
  let mut limit: Option<FileLimit> = None;

  for key in listed.providers {
    let Some(bytes) = roads.facts(&Road::of(&key)).await.file_bytes else { continue };

    if limit.as_ref().is_none_or(|smallest| bytes < smallest.bytes) {
      limit = Some(FileLimit {
        provider: key,
        bytes,
      });
    }
  }

  Ok(limit)
}

/// Whether a kept message in a room goes on to any chat service: its list of providers names one the
/// configuration lists.
pub async fn carries(db: &DatabaseConnection, roads: &Roads, chat_id: i64) -> Result<bool, Fault> {
  let listed = listed(db, roads, chat_id).await?;

  Ok(
    listed
      .providers
      .iter()
      .any(|key| key == Road::Federation.key() || roads.chats().road(key).is_some()),
  )
}

/// Whether a room is read-only (docs/receiver.md, 「A read-only room」): its list of providers names at least one
/// chat service, and every chat service on it reads the room in the owner's account alone. The record on the list
/// changes nothing either way. To the roads reading strictly, a service that did not answer is an error where no
/// other on the list can speak.
pub async fn read_only(db: &DatabaseConnection, roads: &Roads, chat_id: i64) -> Result<bool, Fault> {
  let listed = listed(db, roads, chat_id).await?;
  let mut services = 0;
  let mut unread = None;

  for key in &listed.providers {
    if roads.chats().road(key).is_none() {
      continue;
    }

    if roads.or_unread(roads.reads_only(key, chat_id).await, &mut unread)? == Some(false) {
      return Ok(false);
    }

    services += 1;
  }

  match unread {
    Some(why) => Err(why.into()),
    None => Ok(services > 0),
  }
}

/// Whether the receiver asks the chat service under `key` to read the people's words of a room
/// (docs/receiver.md, 「A read-only room」): the room was added, in whatever mode, and it is still on that
/// service's list of providers.
pub async fn read_asked(
  db: &DatabaseConnection,
  roads: &Roads,
  chat_id: i64,
  key: &str,
) -> Result<bool, Fault> {
  if !added::is_added(db, chat_id).await? {
    return Ok(false);
  }

  Ok(listed(db, roads, chat_id).await?.providers.iter().any(|listed| listed == key))
}

/// A room's list of providers set whole, in the order given.
pub async fn choose(db: &DatabaseConnection, chat_id: i64, providers: &[String]) -> Result<(), Fault> {
  let transaction = db.begin().await.map_err(Fault::from)?;

  write_list(&transaction, chat_id, providers).await?;
  transaction.commit().await.map_err(Fault::from)
}

/// A room's list of providers written whole, in the order given, on a connection the caller holds.
pub async fn write_list<C: ConnectionTrait>(
  conn: &C,
  chat_id: i64,
  providers: &[String],
) -> Result<(), Fault> {
  run(conn, r#"DELETE FROM "room_providers" WHERE "chat_id" = $1"#, vec![chat_id.into()]).await?;

  for (place, provider) in providers.iter().enumerate() {
    run(
      conn,
      r#"INSERT INTO "room_providers" ("chat_id", "provider", "place") VALUES ($1, $2, $3)"#,
      vec![chat_id.into(), provider.clone().into(), i64::try_from(place).unwrap_or(i64::MAX).into()],
    )
    .await?;
  }

  Ok(())
}

/// What a kept message carries to another provider: one send as it stands, or the files it carried with the words
/// typed beside them.
#[derive(Clone, Debug)]
pub enum Carried {
  Send(ChatSend),
  Files {
    files: Vec<FileItem>,
    caption: String,
  },
  /// One recording, kept in the room's record, that the room's other providers are handed as a voice message.
  Voice {
    audio: FileBody,
    caption: String,
  },
}

impl Carried {
  /// Words, as a person or an agent said them, unfolded: a fold is asked by the send that carries one
  /// (docs/wake.md, 「Folds」).
  pub fn words(text: &str) -> Self {
    Self::words_naming(text, Vec::new())
  }

  /// Words that name people: each mention is a span of the text, which a provider with real mentions makes one.
  pub fn words_naming(text: &str, mentions: Vec<ChatMention>) -> Self {
    Self::Send(ChatSend::Text {
      text: text.to_owned(),
      silent: false,
      fold: false,
      mentions,
    })
  }
}

/// Who said a kept message, as its carriage to a chat service reads it (docs/receiver.md, 「A room's chat
/// providers」, 「Console rooms and accounts」).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaidBy {
  /// An account in the console, the owner's as any other: its key and the name it is shown by.
  Account { account: i64, name: String },
  /// Another person a chat service handed over, linked to the account.
  Person { account: i64 },
  /// An agent, with the account that owns it; none where its registration names none.
  Agent { account: Option<i64> },
  /// Anyone else: a person linked to no account, a line of the receiver's own.
  Room,
}

/// One kept message on its way to the room's providers: the room, the number it is kept under, the message it
/// answers, who said it, the providers it already stands on, those its speaker is kept from, and what it carries.
#[derive(Clone, Debug)]
pub struct Delivery {
  pub chat_id: i64,
  pub message_id: i64,
  pub reply_to: Option<i64>,
  pub said_by: SaidBy,
  pub standing: Vec<String>,
  /// The providers the delegation chain keeps its speaker from: none is handed it, and it stands on none of them.
  pub barred: Vec<String>,
  pub carried: Carried,
  /// The speaking agent's name tag with its line break, which its words carry where they go out in the owner's
  /// own account; none for a person's words.
  pub prefix: Option<String>,
  /// The part of the message answered that the words quote: a service that declares `quote` takes it as the quote of
  /// the answer, any other has it put before the words as a block quote (docs/api.md, 「Messages」).
  pub quoted_passage: Option<String>,
}

impl Delivery {
  /// Whether what did not go is kept to be sent again: a console account's words said on this side.
  pub fn resendable(&self) -> bool {
    matches!(self.said_by, SaidBy::Account { .. }) && self.said_here()
  }

  /// Whether the message was said on this side, standing on no chat service yet.
  pub fn said_here(&self) -> bool {
    self.standing.iter().all(|key| key == Road::Record.key())
  }
}

/// One way a kept message goes to a chat service: the voice, the speaker and the account its sends name, and what has
/// the next way taken in its place.
struct Way {
  voice: Option<ChatVoice>,
  speaker: Option<String>,
  account: Option<i64>,
  yields: Yields,
}

/// The refusal of a way's first send that hands the message on to the next way.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Yields {
  /// None: what is refused stays refused.
  Never,
  /// Any refusal the service answers.
  ToAny,
}

impl Yields {
  fn to(self, failure: &ClientFailure) -> bool {
    match self {
      Self::Never => false,
      Self::ToAny => matches!(
        failure,
        ClientFailure::Answered {
          answer: Some(_),
          ..
        }
      ),
    }
  }
}

impl Way {
  /// A person's own words in their own account.
  fn persons(account: Option<i64>) -> Self {
    Self {
      account,
      ..Self::voiced(Some(ChatVoice::HumanReader))
    }
  }

  /// The voice given and nothing else.
  fn voiced(voice: Option<ChatVoice>) -> Self {
    Self {
      voice,
      speaker: None,
      account: None,
      yields: Yields::Never,
    }
  }
}

/// What a file is to a road.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
  Picture,
  Video,
  Sound,
  Document,
}

/// A file's kind: by its type where one was given, and by the extension of its name where it was not.
pub fn kind_of(name: &str, mime: &str) -> Kind {
  let given = mime.trim().to_lowercase();
  let named = Path::new(name)
    .extension()
    .map(|held| held.to_string_lossy().into_owned())
    .unwrap_or_default()
    .to_lowercase();
  let guessed = if given.is_empty() { named } else { given };

  match guessed.as_str() {
    "mp4" | "mov" | "webm" | "avi" | "mkv" => Kind::Video,
    "mp3" | "wav" | "ogg" | "m4a" | "flac" | "aac" => Kind::Sound,
    "jpg" | "jpeg" | "png" | "gif" | "webp" | "heic" | "heif" | "tif" | "tiff" | "bmp" => Kind::Picture,
    other if other.starts_with("video/") => Kind::Video,
    other if other.starts_with("audio/") => Kind::Sound,
    other if other.starts_with("image/") => Kind::Picture,
    _ => Kind::Document,
  }
}

// Which files stand together in one album: pictures and videos, sounds; a document stands as a send of its own.
fn album_of(kind: Kind) -> Option<u8> {
  match kind {
    Kind::Picture | Kind::Video => Some(0),
    Kind::Sound => Some(1),
    Kind::Document => None,
  }
}

/// What one chat service takes for the files a message carries, read off its own declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Takes {
  /// Whether it takes several files as one album.
  pub album: bool,
  /// The most files one album carries, where its dialect gives a number.
  pub album_photos: Option<u64>,
  /// Whether it takes a sound of its own, beside an album's.
  pub audio: bool,
  /// Whether it takes one file of bytes as a document.
  pub document: bool,
}

impl Takes {
  /// A road's takes, as the receiver reads what it declares of itself.
  pub fn of(road: &Facts) -> Self {
    Self {
      album: road.can("album"),
      album_photos: road.album_photos,
      audio: road.can("audio"),
      document: road.can("document"),
    }
  }
}

/// One send of files and the files it carries, each named and measured, so a refusal of one of several says
/// which did not go and how large each one was. The size stands with the file rather than under its name: a
/// message can carry two files of one name, and each keeps the number it was measured at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileSend {
  pub send: ChatSend,
  pub files: Vec<UnsentFile>,
}

/// One file of a message with the size the receiver measured for it before the sends were stood.
#[derive(Clone, Debug)]
pub struct Weighed {
  pub item: FileItem,
  pub bytes: Option<u64>,
}

impl Weighed {
  fn unsent(&self) -> UnsentFile {
    UnsentFile {
      name: self.item.name.clone(),
      bytes: self.bytes,
    }
  }
}

/// Whether a send of this shape carries words of its own, which is where the caption may stand.
fn takes_caption(send: &ChatSend) -> bool {
  matches!(send, ChatSend::Album { .. } | ChatSend::Photo { .. } | ChatSend::Voice { .. })
}

// The caption set on a send that takes one.
fn put_caption(held: &mut ChatSend, caption: &str) {
  match held {
    ChatSend::Album { caption: words, .. } | ChatSend::Photo { caption: words, .. } => {
      *words = Some(caption.to_owned())
    }
    ChatSend::Voice { caption: words, .. } => *words = Some(caption.to_owned()),
    other => eprintln!("bmo-receiver: a caption was asked of a send that takes none: {other:?}"),
  }
}

// Several files as one album.
fn album(files: Vec<Weighed>) -> FileSend {
  FileSend {
    send: ChatSend::Album {
      items: files.iter().map(|one| AlbumItem::File(one.item.clone())).collect(),
      caption: None,
    },
    files: files.iter().map(Weighed::unsent).collect(),
  }
}

// One file, sent as the verb of the service it goes to that stands under its kind. A sound takes a sound send
// where the service has one; every other file takes the document send where it has that; a service that holds
// neither is offered the file as an album of one, so what the person is told is the service's own refusal naming
// the verb it lacks, and no file is dropped for want of a shape.
fn one_file(file: Weighed, takes: Takes) -> FileSend {
  let unsent = file.unsent();
  let name = file.item.name.clone();
  let send = if kind_of(&name, &file.item.mime) == Kind::Sound && takes.audio {
    ChatSend::Audio {
      audio: file.item.bytes,
      file_name: name,
    }
  } else if takes.document {
    ChatSend::Document {
      bytes: file.item.bytes,
      file_name: name,
    }
  } else {
    ChatSend::Album {
      items: vec![AlbumItem::File(file.item)],
      caption: None,
    }
  };

  FileSend {
    send,
    files: vec![unsent],
  }
}

// An album's files, divided into parts no larger than `most`, in their order; whole where no number is given or
// one part holds them all.
fn parts(files: Vec<Weighed>, most: Option<u64>) -> Vec<Vec<Weighed>> {
  let Ok(most) = most.map(usize::try_from).transpose() else {
    return vec![files];
  };

  match most.filter(|most| *most >= 1 && files.len() > *most) {
    Some(most) => files.chunks(most).map(|part| part.to_vec()).collect(),
    None => vec![files],
  }
}

/// The sends the files a message carried go as, each with the files it holds, named and measured as they were
/// weighed (docs/receiver.md, 「Words from the console」). Where the service takes an album they stand the way a phone
/// sends several at once: pictures and videos as one album, sounds as another and each document on its own, an
/// album no larger than the number the room's dialect gives one and divided into several past it. Where it takes
/// no album, each file goes on its own as the verb of that service standing under its kind. The caption stands
/// once, on the first send that takes a caption and fits under `limit`; otherwise it goes ahead of the files as
/// words.
pub fn file_sends(files: &[Weighed], caption: &str, limit: Option<u64>, takes: Takes) -> Vec<FileSend> {
  // What stands together, in the order each group was first met: an album's files from the first of them, and a
  // file that goes on its own in the place it was given.
  enum Standing {
    Album(u8, Vec<Weighed>),
    Single(Weighed),
  }

  let mut stood: Vec<Standing> = vec![];

  for file in files {
    let group = takes.album.then(|| album_of(kind_of(&file.item.name, &file.item.mime))).flatten();
    let joined = group.and_then(|wanted| {
      stood
        .iter()
        .position(|unit| matches!(unit, Standing::Album(held, _) if *held == wanted))
    });

    match (group, joined) {
      (Some(_), Some(at)) => {
        if let Some(Standing::Album(_, held)) = stood.get_mut(at) {
          held.push(file.clone());
        }
      }
      (Some(wanted), None) => stood.push(Standing::Album(wanted, vec![file.clone()])),
      (None, _) => stood.push(Standing::Single(file.clone())),
    }
  }

  let mut sends: Vec<FileSend> = vec![];

  for unit in stood {
    match unit {
      Standing::Single(file) => sends.push(one_file(file, takes)),
      Standing::Album(_, held) => sends.extend(parts(held, takes.album_photos).into_iter().map(album)),
    }
  }

  let fits =
    limit.is_none_or(|limit| u64::try_from(caption.encode_utf16().count()).unwrap_or(u64::MAX) <= limit);

  if caption.trim().is_empty() {
    return sends;
  }

  match sends.first_mut().filter(|_| fits) {
    Some(first) if takes_caption(&first.send) => put_caption(&mut first.send, caption),
    _ => sends.insert(
      0,
      FileSend {
        send: ChatSend::Text {
          text: caption.to_owned(),
          silent: false,
          fold: false,
          mentions: Vec::new(),
        },
        files: vec![],
      },
    ),
  }

  sends
}

// The number a message stands under on a provider, where it stands there: its own where it came in on that
// provider, and the one the provider gave the copy carried to it otherwise.
async fn number_on(db: &DatabaseConnection, chat_id: i64, message_id: i64, key: &str) -> Option<i64> {
  let via = one(
    db,
    r#"SELECT "via" FROM "messages" WHERE "chat_id" = $1 AND "message_id" = $2"#,
    vec![chat_id.into(), message_id.into()],
  )
  .await
  .ok()
  .flatten()
  .and_then(|row| row.try_get::<Option<String>>("", "via").ok().flatten());

  if via.as_deref() == Some(key) {
    return Some(message_id);
  }

  one(
    db,
    r#"SELECT "provider_message_id" FROM "room_deliveries" WHERE "chat_id" = $1 AND "message_id" = $2
       AND "provider" = $3 AND "provider_message_id" IS NOT NULL ORDER BY "id" LIMIT 1"#,
    vec![chat_id.into(), message_id.into(), key.into()],
  )
  .await
  .ok()
  .flatten()
  .and_then(|row| row.try_get::<i64>("", "provider_message_id").ok())
}

/// A copy a provider already holds of a kept message, kept beside it: the send that carried the message there
/// went out some other way, under the number the provider gave it where it gave one.
pub async fn stood(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
  key: &str,
  copy: Option<i64>,
) -> Result<i64, Fault> {
  let row = one(
    db,
    r#"INSERT INTO "room_deliveries" ("chat_id", "message_id", "provider", "provider_message_id", "delivered_at",
       "outcome") VALUES ($1, $2, $3, $4, $5, 'taken') RETURNING "id""#,
    vec![chat_id.into(), message_id.into(), key.into(), copy.into(), now_ms().into()],
  )
  .await?;

  Ok(row.map(|row| row.try_get::<i64>("", "id")).transpose()?.unwrap_or_default())
}

/// The kept message a provider's number names in a room, where it is the number that provider gave its copy of one:
/// a reply the provider hands over to its copy answers the kept message.
pub async fn copied(
  db: &DatabaseConnection,
  chat_id: i64,
  key: &str,
  number: i64,
) -> Result<Option<i64>, Fault> {
  let row = one(
    db,
    r#"SELECT "message_id" FROM "room_deliveries" WHERE "chat_id" = $1 AND "provider" = $2
       AND "provider_message_id" = $3 ORDER BY "id" LIMIT 1"#,
    vec![chat_id.into(), key.into(), number.into()],
  )
  .await?;

  Ok(row.map(|row| row.try_get::<i64>("", "message_id")).transpose()?)
}

/// Whether a message a provider hands over is its copy of a message the room already keeps: one whose tag names a
/// send carried to that provider in that room, or one under the number that provider gave such a send. A send the
/// provider answered no number for stands from then on under the number its echo carries.
pub async fn echo(
  db: &DatabaseConnection,
  chat_id: i64,
  key: &str,
  message_id: i64,
  tag: Option<&str>,
) -> Result<bool, Fault> {
  if let Some(tag) = tag.and_then(|tag| tag.trim().parse::<i64>().ok())
    && one(
      db,
      r#"UPDATE "room_deliveries" SET "provider_message_id" = COALESCE("provider_message_id", $4), "outcome" = 'taken'
         WHERE "id" = $1 AND "chat_id" = $2 AND "provider" = $3 RETURNING 1 AS "one""#,
      vec![tag.into(), chat_id.into(), key.into(), message_id.into()],
    )
    .await?
    .is_some()
  {
    return Ok(true);
  }

  Ok(
    one(
      db,
      r#"SELECT 1 AS "one" FROM "room_deliveries" WHERE "chat_id" = $1 AND "provider" = $2
         AND "provider_message_id" = $3 LIMIT 1"#,
      vec![chat_id.into(), key.into(), message_id.into()],
    )
    .await?
    .is_some(),
  )
}

/// The words of each kept message whose send to a provider in a room is on its way: begun at `since` or later,
/// with no number and no outcome yet, and not given up for a later way of the same part.
pub async fn on_their_way(
  db: &DatabaseConnection,
  chat_id: i64,
  key: &str,
  since: i64,
) -> Result<Vec<String>, Fault> {
  let rows = all(
    db,
    r#"SELECT COALESCE("m"."text", '') AS "text" FROM "room_deliveries" "d"
       LEFT JOIN "messages" "m" ON "m"."chat_id" = "d"."chat_id" AND "m"."message_id" = "d"."message_id"
       WHERE "d"."chat_id" = $1 AND "d"."provider" = $2 AND "d"."delivered_at" >= $3
         AND "d"."outcome" IS NULL AND "d"."provider_message_id" IS NULL
         AND NOT EXISTS (SELECT 1 FROM "room_deliveries" "later" WHERE "later"."chat_id" = "d"."chat_id"
           AND "later"."message_id" = "d"."message_id" AND "later"."provider" = "d"."provider"
           AND "later"."place" IS NOT DISTINCT FROM "d"."place" AND "later"."id" > "d"."id")"#,
    vec![chat_id.into(), key.into(), since.into()],
  )
  .await?;

  rows.iter().map(|row| row.try_get::<String>("", "text").map_err(Fault::from)).collect()
}

// What a message's number stands on beside its own row. A copy folded into the message it copies hands each over:
// these move where the kept message has none under the same key, and are dropped where it has one.
const KEYED: [(&str, &str); 4] = [
  ("message_reactions", "by"),
  ("message_read_counts", "provider"),
  ("message_undelivered", "provider"),
  ("people_reads", "agent"),
];
// These move as they are.
const MOVED: [(&str, &str); 5] = [
  ("messages", "reply_to_message_id"),
  ("room_deliveries", "message_id"),
  ("say_relays", "reply_to"),
  ("random_draws", "message_id"),
  ("federation_messages", "message_id"),
];
// These are the copy's own reading of what the kept message already holds, and go with it.
const DROPPED: [&str; 4] = ["message_metadata", "message_file_asks", "collected_items", "messages"];

/// The message kept from a provider's hand-over under `number`, where `number` is the one that provider gave its
/// copy of another kept message, folded into that message: what names the copy names the message, and the copy
/// goes. Nothing is asked of the provider. Whether there was one.
pub async fn fold_copy(
  db: &DatabaseConnection,
  chat_id: i64,
  key: &str,
  number: i64,
) -> Result<bool, Fault> {
  let tx = db.begin().await.map_err(Fault::from)?;
  // The copy's row is locked, so of two that find it one folds it and the other finds nothing.
  let kept = one(
    &tx,
    r#"SELECT "d"."message_id" FROM "room_deliveries" "d"
       JOIN "messages" "m" ON "m"."chat_id" = "d"."chat_id" AND "m"."message_id" = "d"."message_id"
       JOIN "messages" "n" ON "n"."chat_id" = "d"."chat_id" AND "n"."message_id" = "d"."provider_message_id"
         AND "n"."via" = "d"."provider"
       WHERE "d"."chat_id" = $1 AND "d"."provider" = $2 AND "d"."provider_message_id" = $3
         AND "d"."message_id" <> "d"."provider_message_id"
       ORDER BY "d"."id" LIMIT 1 FOR UPDATE OF "n""#,
    vec![chat_id.into(), key.into(), number.into()],
  )
  .await?;
  let Some(kept) = kept else { return Ok(false) };
  let kept = kept.try_get::<i64>("", "message_id")?;
  let both = || vec![chat_id.into(), number.into(), kept.into()];

  // The read position goes to where the messages still standing no later than the copy put it (`rows::mark_of`),
  // so nothing read turns unread.
  let before = format!(
    r#"SELECT "m"."message_id", "m"."rowid" FROM "messages" "m", "messages" "n"
         WHERE "n"."chat_id" = $1 AND "n"."message_id" = $2 AND "m"."chat_id" = $1 AND "m"."message_id" <> $2
         AND NOT {}"#,
    stands_after("m", "n")
  );

  run(
    &tx,
    &format!(
      r#"UPDATE "chat_reads" SET "last_read_message_id" = COALESCE((SELECT "message_id" FROM (
             ({before} ORDER BY "m"."sent_at" DESC, "m"."rowid" DESC LIMIT 1)
             UNION ALL
             ({before} AND "m"."live" IS NOT NULL ORDER BY "m"."rowid" DESC LIMIT 1)
           ) "last" ORDER BY "rowid" DESC LIMIT 1), $3)
         WHERE "chat_id" = $1 AND "last_read_message_id" = $2"#
    ),
    both(),
  )
  .await?;

  for (table, beside) in KEYED {
    let taken = format!(
      r#"UPDATE "{table}" AS "c" SET "message_id" = $3 WHERE "c"."chat_id" = $1 AND "c"."message_id" = $2
         AND NOT EXISTS (SELECT 1 FROM "{table}" "k" WHERE "k"."chat_id" = $1 AND "k"."message_id" = $3
           AND "k"."{beside}" = "c"."{beside}")"#
    );

    run(&tx, &taken, both()).await?;
    run(
      &tx,
      &format!(r#"DELETE FROM "{table}" WHERE "chat_id" = $1 AND "message_id" = $2"#),
      vec![chat_id.into(), number.into()],
    )
    .await?;
  }

  for (table, column) in MOVED {
    run(
      &tx,
      &format!(r#"UPDATE "{table}" SET "{column}" = $3 WHERE "chat_id" = $1 AND "{column}" = $2"#),
      both(),
    )
    .await?;
  }

  for table in DROPPED {
    run(
      &tx,
      &format!(r#"DELETE FROM "{table}" WHERE "chat_id" = $1 AND "message_id" = $2"#),
      vec![chat_id.into(), number.into()],
    )
    .await?;
  }

  tx.commit().await.map_err(Fault::from)?;

  Ok(true)
}

/// How one of a room's providers took a message or an act carried to it (docs/receiver.md, 「A room's chat providers」;
/// docs/messages.md, 「What an agent can send back」).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Carriage {
  /// It went there.
  Carried,
  /// The provider holds no number for the message, so it has no copy of the message to act on.
  NoCopy,
  /// The room's list names the provider, but no chat service stands under that key.
  NoService,
  /// The provider has no voice to say these words in, and why.
  NoVoice(String),
  /// No road of the room carries words at all; named under no provider.
  NoRoad,
  /// The provider turned it down, in the voice named and in the room's own where that was tried: `code` is the
  /// refusal's, or the policy's for a service that did not answer, `why` the provider's own sentence for the log,
  /// and `files` the files of the send that did not go, each named and measured, empty where it carried none.
  Refused {
    code: String,
    why: String,
    files: Vec<UnsentFile>,
    outcome: Outcome,
  },
}

/// What a send came to, as sending it again reads it, the later of two the one that stands for a message of both
/// (bmo-chat's `docs/contract.md`, 「Results」, 「Refusals」).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Outcome {
  /// It went, whole or in part.
  Taken,
  /// The provider turned it down: it did not go, and would not go by itself.
  Refused,
  /// It certainly did not go, and may go if tried again.
  Again,
  /// It may or may not have gone.
  Unsure,
}

impl Outcome {
  pub fn as_str(self) -> &'static str {
    match self {
      Self::Taken => "taken",
      Self::Refused => "refused",
      Self::Again => "again",
      Self::Unsure => "unsure",
    }
  }

  /// What a failed call came to (docs/receiver.md, 「Sending again」).
  pub fn of(failure: &ClientFailure) -> Self {
    match failure {
      ClientFailure::Unreachable { .. } => Self::Again,
      ClientFailure::Answered {
        answer: Some(answer),
        ..
      } => Self::of_code(answer.code),
      ClientFailure::Answered { answer: None, .. }
      | ClientFailure::Transport { .. }
      | ClientFailure::Undecodable { .. } => Self::Unsure,
    }
  }

  /// What a send answered with this code came to.
  pub fn of_code(code: ErrorCode) -> Self {
    match code {
      ErrorCode::NotReady => Self::Again,
      ErrorCode::Failed | ErrorCode::UpstreamFailed => Self::Unsure,
      _ => Self::Refused,
    }
  }
}

impl Carriage {
  /// What a call on a provider that did not go came to.
  fn refused(failure: &ClientFailure) -> Self {
    let (code, why) = match failure {
      ClientFailure::Answered {
        answer: Some(answer),
        ..
      } => (
        serde_json::to_value(answer.code).ok().and_then(|code| code.as_str().map(str::to_owned)),
        answer.error.clone(),
      ),
      other => (None, other.to_string()),
    };

    Self::Refused {
      code: code.unwrap_or_else(|| UNREACHED.to_owned()),
      why,
      files: vec![],
      outcome: Outcome::of(failure),
    }
  }

  /// What the receiver could not read before sending, so nothing of the message went.
  fn unread(why: String) -> Self {
    Self::Refused {
      code: UNREACHED.to_owned(),
      why,
      files: vec![],
      outcome: Outcome::Again,
    }
  }

  /// A send whose result could not be written down, so sending it again could send it twice.
  fn unrecorded(why: String) -> Self {
    Self::Refused {
      code: UNREACHED.to_owned(),
      why,
      files: vec![],
      outcome: Outcome::Unsure,
    }
  }

  // The one of two sends' results that stands for the message, the first where they come to the same.
  fn max_of(self, other: Self) -> Self {
    if other.outcome() > self.outcome() { other } else { self }
  }

  /// What it came to, as sending it again reads it.
  pub fn outcome(&self) -> Outcome {
    match self {
      Self::Carried => Outcome::Taken,
      Self::Refused { outcome, .. } => *outcome,
      _ => Outcome::Refused,
    }
  }

  /// The files a send carried named after the sentence, so a person is told which of several did not go, and held
  /// beside it as data of their own, so a screen can say each one in its own words.
  fn without(mut self, carried: &[UnsentFile]) -> Self {
    if carried.is_empty() {
      return self;
    }

    if let Self::Refused { why, files, .. } = &mut self {
      *why = format!(
        "{why} Did not go: {}.",
        carried.iter().map(|one| one.name.clone()).collect::<Vec<_>>().join(", ")
      );
      *files = carried.to_vec();
    }

    self
  }

  /// The way it did not go, as a caller matches on it; nothing where it went.
  pub fn reason(&self) -> Option<&'static str> {
    match self {
      Self::Carried => None,
      Self::NoCopy => Some("no-copy"),
      Self::NoService => Some("no-service"),
      Self::NoVoice(_) => Some("no-voice"),
      Self::NoRoad => Some("no-road"),
      Self::Refused { .. } => Some("refused"),
    }
  }

  /// The refusal's code, where a provider turned it down.
  pub fn code(&self) -> Option<&str> {
    match self {
      Self::Refused { code, .. } => Some(code),
      _ => None,
    }
  }

  /// The sentence that says why, where the provider or the service has one.
  pub fn detail(&self) -> Option<&str> {
    match self {
      Self::NoVoice(why) | Self::Refused { why, .. } => Some(why),
      _ => None,
    }
  }

  /// The files of the send that did not go, each named and measured; none where the message carried none or the
  /// refusal named none.
  pub fn files(&self) -> &[UnsentFile] {
    match self {
      Self::Refused { files, .. } => files,
      _ => &[],
    }
  }

  /// Why it did not go, in the receiver's own words; nothing where it went.
  fn why_not_carried(&self) -> Option<String> {
    match self {
      Self::Carried => None,
      Self::NoCopy => Some("the service holds no copy of that message".to_owned()),
      Self::NoService => Some("no chat service stands under that provider".to_owned()),
      Self::NoRoad => Some("no road of the room carries words".to_owned()),
      Self::NoVoice(why) | Self::Refused { why, .. } => Some(why.clone()),
    }
  }
}

/// The code of a refusal no service gave: the service did not answer.
const UNREACHED: &str = "unreached";

/// The code of a message the service took while leaving something it was offered.
const PARTLY: &str = "partly";

/// One of a room's providers and how it took what was carried to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActCarriage {
  pub provider: String,
  pub took: Carriage,
}

// The agent whose words a kept message is, none for a person's or a message the record does not hold.
pub(crate) async fn message_agent(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
) -> Option<String> {
  let rows = crate::all(
    db,
    r#"SELECT "agent_name" FROM "messages" WHERE "chat_id" = $1 AND "message_id" = $2 AND "agent_name" IS NOT NULL"#,
    vec![chat_id.into(), message_id.into()],
  )
  .await
  .ok()?;

  rows.first()?.try_get::<String>("", "agent_name").ok()
}

/// An act on a kept message carried to each of the room's other providers where the message stands under a number
/// of the provider's own (docs/messages.md, 「What an agent can send back」): the act sent with that number, in the
/// own voice and account of the person `by` names, and in the room's own voice for an agent's act, which names none.
/// A person, the owner as anyone, acts only on a provider they set a messenger account on. A provider that refuses a
/// person's act in their own voice is handed it again in the voice it answers the room by, where that is another
/// voice and the provider does not read the room in the owner's account alone. Every provider the act was taken to,
/// and every one that did not take it, is answered, each provider that did not take it said in the log as not
/// carried.
pub async fn carry_act(
  db: &DatabaseConnection,
  roads: &Roads,
  (chat_id, message_id): (i64, i64),
  act: &ChatSend,
  by: Option<&SaidBy>,
  services_own: &[(String, String)],
  prefix_of: impl Fn(&str) -> String,
) -> Vec<ActCarriage> {
  let Ok(listed) = listed(db, roads, chat_id).await else {
    eprintln!(
      "chat {chat_id}: an act on message {message_id} was not carried to any provider: the room's providers could \
       not be read"
    );

    return vec![];
  };
  // The agent whose words the message is, none for a person's; `services_own` names, by each service's key, the
  // agent registered with the account the service answers the room by, whose words go in the service's own voice.
  let sender_agent = message_agent(db, chat_id, message_id).await;
  let mut taken: Vec<ActCarriage> = vec![];
  let mut name = |provider: &str, carriage: Carriage| {
    if let Some(why) = carriage.why_not_carried() {
      eprintln!("chat {chat_id}: an act on message {message_id} was not carried to {provider}: {why}");
    }

    taken.push(ActCarriage {
      provider: provider.to_owned(),
      took: carriage,
    });
  };

  for key in listed.providers {
    if key == Road::Record.key() {
      continue;
    }

    if key == Road::Federation.key() {
      let carriage = match (roads.federation(), act, by) {
        (Some(federation), ChatSend::Delete { .. }, Some(by)) => {
          federation.delete(chat_id, message_id, by).await
        }
        (None, _, _) => Carriage::NoService,
        _ => Carriage::NoVoice("a federated room carries no such act".to_owned()),
      };
      name(&key, carriage);

      continue;
    }

    let persons = match by {
      Some(by) => match persons_way(roads, &key, by).await {
        Ok(Some(way)) => Some(way),
        Ok(None) => continue,
        Err(held) => {
          name(&key, held);

          continue;
        }
      },
      None => None,
    };
    let voice = persons.as_ref().and_then(|way| way.voice);

    let Some(service) = roads.chats().road(&key) else {
      name(&key, Carriage::NoService);

      continue;
    };
    let Some(number) = number_on(db, chat_id, message_id, &key).await else {
      name(&key, Carriage::NoCopy);

      continue;
    };
    let send = match act.clone() {
      ChatSend::Reaction { emoji, .. } => ChatSend::Reaction {
        message_id: number,
        emoji,
      },
      ChatSend::Pin { on, silent, .. } => ChatSend::Pin {
        message_id: number,
        on,
        silent,
      },
      ChatSend::Edit { text, .. } => ChatSend::Edit {
        message_id: number,
        text,
      },
      ChatSend::Delete { .. } => ChatSend::Delete { message_id: number },
      _ => continue,
    };

    let mut request = ChatSendRequest::new(chat_id, send);

    request.mode = voice;
    request.account_id = persons.and_then(|way| way.account);
    request.prefix = sender_agent.as_deref().map(&prefix_of);

    // A message an agent sent is changed or taken down by the account that sent it, which alone may: the agent's own
    // account where it holds one, else the service's (docs/messages.md, 「What an agent can send back」).
    if let Some(agent) = &sender_agent
      && matches!(request.send, ChatSend::Edit { .. } | ChatSend::Delete { .. })
    {
      request.mode = None;
      request.account_id = None;
      let in_services_own = services_own.iter().any(|(service, holder)| *service == key && holder == agent);

      request.speaker = (!in_services_own).then(|| agent.clone());
    }

    let refused = match roads.send(&key, service.as_ref(), &request).await {
      Ok(_) => {
        name(&key, Carriage::Carried);

        continue;
      }
      Err(why @ ClientFailure::Answered { .. }) => why,
      Err(why) => {
        name(&key, Carriage::refused(&why));

        continue;
      }
    };
    let own = match added::voice_in(roads, &key, chat_id).await {
      Ok(own) => own,
      Err(why) => {
        name(&key, Carriage::NoVoice(why));

        continue;
      }
    };
    let reads_only = match roads.reads_only(&key, chat_id).await {
      Ok(reads_only) => reads_only,
      Err(why) => {
        name(&key, Carriage::NoVoice(why));

        continue;
      }
    };

    if voice.is_none() || own == voice || reads_only {
      name(&key, Carriage::refused(&refused));

      continue;
    }

    println!(
      "chat {chat_id}: {key} refused an act on message {message_id} in the voice named, so it goes in the room's own: \
       {refused}"
    );
    request.mode = own;

    let went = roads.send(&key, service.as_ref(), &request).await;

    name(
      &key,
      match went {
        Ok(_) => Carriage::Carried,
        Err(why) => Carriage::refused(&why),
      },
    );
  }

  taken
}

/// A kept message carried to each provider of its room it does not already stand on and is not barred from. The
/// record holds it by being the archive; each chat service is handed it through its own sends, the way `ways`
/// gives for who said it, each send tagged and the number its copy went out as kept. A provider that refuses or
/// does not answer is said in the journal and leaves the message as it was kept; every one that did not take it
/// is answered, and so is a room no road of which carries words.
pub async fn deliver(db: &DatabaseConnection, roads: &Roads, delivery: &Delivery) -> Vec<ActCarriage> {
  let chat_id = delivery.chat_id;
  let listed = match listed(db, roads, chat_id).await {
    Ok(listed) => listed,
    Err(why) => {
      eprintln!("chat {chat_id}: the room's providers could not be read: {}", why.detail);

      return vec![];
    }
  };
  let mut held_back = vec![];

  if !listed.chosen && listed.providers.iter().all(|key| key == Road::Record.key()) {
    match roads.record_alone(chat_id).await {
      Ok(true) => {}
      Ok(false) => {
        eprintln!(
          "chat {chat_id}: message {} was not carried: no road of the room carries words",
          delivery.message_id
        );
        held_back.push(ActCarriage {
          provider: String::new(),
          took: Carriage::NoRoad,
        });
      }
      Err(why) => {
        eprintln!("chat {chat_id}: {why}; nothing is carried to its providers");

        return vec![];
      }
    }
  }

  for key in listed.providers {
    if key == Road::Record.key() || delivery.standing.contains(&key) || delivery.barred.contains(&key) {
      continue;
    }

    let took = carry_to(db, roads, delivery, &key, false).await;

    if took != Carriage::Carried {
      held_back.push(ActCarriage {
        provider: key,
        took,
      });
    }
  }

  held_back
}

/// A kept message carried to one provider of its room, and how it was taken; one not taken is said in the journal.
/// Where the message was `kept` for this provider before the call and that row is gone, nothing is sent: it was
/// deleted or heard back meanwhile.
pub async fn carry_to(
  db: &DatabaseConnection,
  roads: &Roads,
  delivery: &Delivery,
  key: &str,
  kept: bool,
) -> Carriage {
  let took = taken_by(db, roads, delivery, key, kept).await;

  if let Some(why) = took.why_not_carried() {
    eprintln!(
      "chat {}: message {} was not carried to {key}: {why}",
      delivery.chat_id, delivery.message_id
    );
  }

  took
}

async fn taken_by(
  db: &DatabaseConnection,
  roads: &Roads,
  delivery: &Delivery,
  key: &str,
  kept: bool,
) -> Carriage {
  if key == Road::Federation.key() {
    return match roads.federation() {
      Some(federation) => federation.deliver(delivery).await,
      None => Carriage::NoService,
    };
  }

  let Some(service) = roads.chats().road(key) else {
    return Carriage::NoService;
  };
  let ways = match ways(roads, key, delivery.chat_id, &delivery.said_by).await {
    Ok(ways) => ways,
    Err(held) => return held,
  };
  let last = ways.len().saturating_sub(1);

  for (place, way) in ways.into_iter().enumerate() {
    // The last way has none after it to hand a refusal on to, so what it is refused stays refused and is named.
    let way = if place == last {
      Way {
        yields: Yields::Never,
        ..way
      }
    } else {
      way
    };

    if let Went::As(took) = carry(db, roads, service.as_ref(), key, delivery, &way, kept).await {
      return took;
    }
  }

  // The last way yields to nothing, so it always answers.
  Carriage::NoVoice("it has no voice to say these words in".to_owned())
}

/// Why each of the room's chat services did not take a message, kept beside it for whoever wrote it.
pub async fn keep_undelivered(
  db: &DatabaseConnection,
  (chat_id, message_id): (i64, i64),
  held_back: &[ActCarriage],
) -> Result<(), Fault> {
  for one in held_back {
    let Some(reason) = one.took.reason() else { continue };

    let files = serde_json::to_string(one.took.files()).unwrap_or_else(|_| "[]".to_owned());

    run(
      db,
      r#"INSERT INTO "message_undelivered" ("chat_id", "message_id", "provider", "reason", "code", "detail", "files", "at",
           "unsure")
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         ON CONFLICT ("chat_id", "message_id", "provider") DO UPDATE SET "reason" = excluded."reason",
           "code" = excluded."code", "detail" = excluded."detail", "files" = excluded."files", "at" = excluded."at",
           "unsure" = excluded."unsure""#,
      vec![
        chat_id.into(),
        message_id.into(),
        one.provider.clone().into(),
        reason.into(),
        one.took.code().map(str::to_owned).into(),
        one.took.detail().map(str::to_owned).into(),
        files.into(),
        now_ms().into(),
        (one.took.outcome() == Outcome::Unsure).into(),
      ],
    )
    .await?;
  }

  Ok(())
}

// The way a person's own words and acts go out in their own account (docs/receiver.md, 「A person's messenger
// account」): a person's, the owner's as anyone's, where they set a messenger account on a service that declares
// the voice; none for everyone else, and why where the person's setting could not be read.
async fn persons_way(roads: &Roads, key: &str, said_by: &SaidBy) -> Result<Option<Way>, Carriage> {
  let account = match said_by {
    SaidBy::Account { account, .. } | SaidBy::Person { account } => *account,
    SaidBy::Agent { .. } | SaidBy::Room => return Ok(None),
  };
  let Some(declared) = roads.declaration(key).await else {
    return Err(Carriage::unread(format!("{key} did not say which voices it speaks in")));
  };
  let speaks = declared.modes.iter().any(|mode| mode.voice == ChatVoice::HumanReader);

  if !speaks || roads.messenger_of(account, key).await.map_err(Carriage::unread)?.is_none() {
    return Ok(None);
  }

  Ok(Some(Way {
    yields: Yields::ToAny,
    ..Way::persons(Some(account))
  }))
}

// The ways one chat service is handed what someone said, each taken where the one before it yields, or why there is
// none: a person's own account first, as `persons_way` gives it; and for everyone else the voice the service answers
// the room by, in the account of the person or of the agent's owner where that voice is a person's. A console
// account's words go in their own messenger account alone: with no way of the person's there, the message is held
// back and the console is told why, never carried in the provider's own voice naming the account. A service that
// reads the room in the owner's account alone is handed people's own accounts alone.
async fn ways(roads: &Roads, key: &str, chat_id: i64, said_by: &SaidBy) -> Result<Vec<Way>, Carriage> {
  let mut ways: Vec<Way> = persons_way(roads, key, said_by).await?.into_iter().collect();

  if roads.reads_only(key, chat_id).await.map_err(Carriage::unread)? {
    return some_way(ways, "it reads the room in the owner's account alone");
  }

  match said_by {
    // An account's console words go in their own messenger account alone, the way `persons_way` above gave; nothing
    // of the provider's own voice is added here, so with no way of the person's the message is held back and the
    // console is told why, never sent in the provider's voice naming the account.
    SaidBy::Account { .. } => {}
    SaidBy::Person { .. } | SaidBy::Agent { .. } => {
      let account = match said_by {
        SaidBy::Person { account } => Some(*account),
        SaidBy::Agent { account } => *account,
        _ => None,
      };
      let voice = added::voice_in(roads, key, chat_id).await.map_err(Carriage::unread)?;

      ways.push(Way {
        account: account.filter(|_| voice == Some(ChatVoice::HumanAvatar)),
        ..Way::voiced(voice)
      });
    }
    SaidBy::Room => {
      ways.push(Way::voiced(added::voice_in(roads, key, chat_id).await.map_err(Carriage::unread)?));
    }
  }

  some_way(ways, "it has no voice of its own to say another account's words in")
}

// The ways found, or why there is none.
fn some_way(ways: Vec<Way>, why: &str) -> Result<Vec<Way>, Carriage> {
  if ways.is_empty() { Err(Carriage::NoVoice(why.to_owned())) } else { Ok(ways) }
}

/// A typing mark of someone writing in the console handed to each chat service of the room that shows typing, the
/// first way their words would go in (docs/receiver.md, 「Typing and presence」). A refusal is let go.
pub async fn typing(db: &DatabaseConnection, roads: &Roads, chat_id: i64, said_by: &SaidBy, on: bool) {
  let Ok(listed) = listed(db, roads, chat_id).await else { return };

  for key in listed.providers {
    if key == Road::Record.key() {
      continue;
    }

    let Some(service) = roads.chats().road(&key) else { continue };

    if !roads.facts(&Road::Service(key.clone())).await.can.iter().any(|verb| verb == "typing") {
      continue;
    }

    let Some(way) = ways(roads, &key, chat_id, said_by).await.ok().and_then(|ways| ways.into_iter().next())
    else {
      continue;
    };
    let mut request = ChatSendRequest::new(chat_id, ChatSend::Typing { on });

    request.mode = way.voice;
    request.speaker = way.speaker;
    request.account_id = way.account;

    let _ = roads.send(&key, service.as_ref(), &request).await;
  }
}

/// A text send that quotes a passage of the message it answers: handed to a service that declares `quote` as the
/// request's own quoted passage, and put before the words as a block quote, one `> ` line to each line of the passage,
/// for any other, with the words' mentions moved past what was put before them. A send of any other kind is as it was.
pub fn quoting(send: ChatSend, passage: &str, natively: bool) -> (ChatSend, Option<String>) {
  if natively {
    return (send, Some(passage.to_owned()));
  }

  let ChatSend::Text {
    text,
    silent,
    fold,
    mentions,
  } = send
  else {
    return (send, None);
  };
  let block: String = passage
    .lines()
    .map(|line| if line.is_empty() { ">\n".to_owned() } else { format!("> {line}\n") })
    .collect();
  let before = format!("{block}\n");
  let shift = u32::try_from(before.encode_utf16().count()).unwrap_or(u32::MAX);

  (
    ChatSend::Text {
      text: before + &text,
      silent,
      fold,
      mentions: mentions
        .into_iter()
        .map(|mention| ChatMention {
          offset: mention.offset.saturating_add(shift),
          ..mention
        })
        .collect(),
    },
    None,
  )
}

// Whether a message is kept to be sent again on this provider.
async fn kept_to_send(
  db: &DatabaseConnection,
  (chat_id, message_id): (i64, i64),
  key: &str,
) -> Result<bool, Fault> {
  Ok(
    one(
      db,
      r#"SELECT 1 AS "one" FROM "message_undelivered" WHERE "chat_id" = $1 AND "message_id" = $2
         AND "provider" = $3 AND "account" IS NOT NULL"#,
      vec![chat_id.into(), message_id.into(), key.into()],
    )
    .await?
    .is_some(),
  )
}

// The row one part of a message is sent under, whose number is the send's tag: a new one, or, for a message that
// may be sent again, the one the part already has, its outcome cleared while it is in flight. None where that part
// went already.
async fn tag_of(
  db: &DatabaseConnection,
  (chat_id, message_id): (i64, i64),
  key: &str,
  place: i64,
  resendable: bool,
) -> Result<Option<i64>, Fault> {
  if resendable {
    let held = one(
      db,
      r#"SELECT "id" FROM "room_deliveries" WHERE "chat_id" = $1 AND "message_id" = $2 AND "provider" = $3
         AND "place" = $4 ORDER BY "id" LIMIT 1"#,
      vec![chat_id.into(), message_id.into(), key.into(), place.into()],
    )
    .await?;

    if let Some(row) = held {
      let id = row.try_get::<i64>("", "id")?;
      // Cleared only while the part is not known to have gone, in one write, since an echo marks it at any moment.
      let cleared = one(
        db,
        r#"UPDATE "room_deliveries" SET "outcome" = NULL, "delivered_at" = $2 WHERE "id" = $1
           AND "outcome" IS DISTINCT FROM 'taken' AND "provider_message_id" IS NULL RETURNING 1 AS "one""#,
        vec![id.into(), now_ms().into()],
      )
      .await?;

      return Ok(cleared.map(|_| id));
    }
  }

  let row = one(
    db,
    r#"INSERT INTO "room_deliveries" ("chat_id", "message_id", "provider", "place", "delivered_at")
       VALUES ($1, $2, $3, $4, $5) RETURNING "id""#,
    vec![chat_id.into(), message_id.into(), key.into(), place.into(), now_ms().into()],
  )
  .await?;

  Ok(Some(row.map(|row| row.try_get::<i64>("", "id")).transpose()?.unwrap_or_default()))
}

// What one way came to: how the service took the message, or that it refused the first send with a refusal the way
// yields to, so nothing of it went and the next way is taken.
enum Went {
  NextWay,
  As(Carriage),
}

// The sends one kept message makes on one chat service, each tagged and the number its copy went out as kept. A
// message of several sends of which one did not go is told as that one's refusal.
async fn carry(
  db: &DatabaseConnection,
  roads: &Roads,
  service: &dyn Chat,
  key: &str,
  delivery: &Delivery,
  way: &Way,
  kept: bool,
) -> Went {
  let chat_id = delivery.chat_id;
  let reply = match delivery.reply_to {
    Some(target) => number_on(db, chat_id, target, key).await,
    None => None,
  };
  let carried = &delivery.carried;
  let sends: Vec<FileSend> = match carried {
    Carried::Send(send) => vec![FileSend {
      send: send.clone(),
      files: vec![],
    }],
    Carried::Files { files, caption } => {
      let road = roads.facts(&Road::of(key)).await;
      // What each file measures, weighed before the sends are stood and carried along within them: a refusal
      // says which files did not go and how large each was, and two files of one name keep their own numbers.
      // A file whose bytes cannot be read is named without a size.
      let mut weighed: Vec<Weighed> = vec![];

      for file in files {
        weighed.push(Weighed {
          item: file.clone(),
          bytes: file.bytes.size().await.ok(),
        });
      }

      file_sends(&weighed, caption, road.caption, Takes::of(&road))
    }
    Carried::Voice { audio, caption } => vec![FileSend {
      send: ChatSend::Voice {
        audio: audio.clone(),
        said: caption.clone(),
        caption: (!caption.trim().is_empty()).then(|| caption.clone()),
        transcript: None,
      },
      files: vec![],
    }],
  };

  let mut took = Carriage::Carried;
  let mut left_out: Vec<UnsentFile> = vec![];
  // The files of the sends this service turned down, gathered across them: a second file that did not go behind a
  // first refusal is named with the first, not lost behind it.
  let mut left_behind: Vec<UnsentFile> = vec![];

  // A message kept to be sent again keeps one delivery row to each part, and a part that went stays. Where that
  // cannot be read nothing goes, since a part that went would go twice.
  let resendable = delivery.resendable();
  let kept_again = resendable
    && match kept_to_send(db, (chat_id, delivery.message_id), key).await {
      Ok(kept) => kept,
      Err(why) => return Went::As(Carriage::unread(why.detail)),
    };

  if kept && !kept_again {
    return Went::As(Carriage::unread("the row the message was kept on is gone".to_owned()));
  }

  for (at, held) in sends.into_iter().enumerate() {
    let FileSend {
      send,
      files: carried,
    } = held;
    let place = i64::try_from(at).unwrap_or(i64::MAX);
    let tag = match tag_of(db, (chat_id, delivery.message_id), key, place, kept_again).await {
      Ok(Some(tag)) => tag,
      Ok(None) => continue,
      Err(why) => {
        took = took.max_of(Carriage::unread(why.detail));

        left_behind.extend(carried);

        break;
      }
    };
    let (send, quoted) = match &delivery.quoted_passage {
      Some(passage) if at == 0 => {
        let quotes = reply.is_some() && roads.facts(&Road::of(key)).await.can("quote");

        quoting(send, passage, quotes)
      }
      _ => (send, None),
    };
    let mut request = ChatSendRequest::new(chat_id, send);

    request.mode = way.voice;
    request.speaker = way.speaker.clone();
    request.account_id = way.account;
    request.prefix = delivery.prefix.clone();
    request.tag = Some(tag.to_string());
    request.reply_to_message_id = if at == 0 { reply } else { None };
    request.quoted_passage = quoted;

    match roads.send(key, service, &request).await {
      Ok(sent) => {
        let kept = run(
          db,
          r#"UPDATE "room_deliveries" SET "provider_message_id" = COALESCE($1, "provider_message_id"),
             "outcome" = $3 WHERE "id" = $2"#,
          vec![sent.message_id.into(), tag.into(), Outcome::Taken.as_str().into()],
        )
        .await;

        if let Err(why) = kept {
          eprintln!("chat {chat_id}: the number {key} gave its copy was not kept: {}", why.detail);

          if resendable {
            took = took.max_of(Carriage::unrecorded(why.detail));
          }
        }

        if let Some(number) = sent.message_id
          && let Err(why) = fold_copy(db, chat_id, key, number).await
        {
          eprintln!("chat {chat_id}: the copy {key} handed over ahead was not folded: {}", why.detail);
        }

        // A service that took the send but not every file of it says which; each is named once, with what was known
        // of its size, and none of them is sent again behind the message that already stands in the room.
        for miss in sent.missed {
          match carried.iter().find(|one| one.name == miss.address) {
            Some(one) => left_out.push(one.clone()),
            None => left_out.push(UnsentFile {
              name: miss.address.clone(),
              bytes: None,
            }),
          }
        }
      }
      Err(failure) if at == 0 && way.yields.to(&failure) => {
        println!(
          "chat {chat_id}: {key} did not take message {} this way, so it goes the next one it has: {failure}",
          delivery.message_id
        );

        return Went::NextWay;
      }
      Err(why) => {
        let failed = Carriage::refused(&why);
        let kept = run(
          db,
          // An echo heard while the send was out stands over the answer that never came.
          r#"UPDATE "room_deliveries" SET "outcome" = $1 WHERE "id" = $2 AND "outcome" IS DISTINCT FROM 'taken'"#,
          vec![failed.outcome().as_str().into(), tag.into()],
        )
        .await;

        took = took.max_of(failed);

        if let Err(why) = kept {
          eprintln!("chat {chat_id}: what {key} made of a send was not kept: {}", why.detail);

          if resendable {
            took = took.max_of(Carriage::unrecorded(why.detail));
          }
        }

        left_behind.extend(carried);
      }
    }
  }

  if !left_behind.is_empty() {
    took = took.without(&left_behind);
  }

  if took == Carriage::Carried && !left_out.is_empty() {
    took = Carriage::Refused {
      code: PARTLY.to_owned(),
      why: format!(
        "{key} took the message without: {}.",
        left_out.iter().map(|one| one.name.clone()).collect::<Vec<_>>().join(", ")
      ),
      files: left_out,
      outcome: Outcome::Taken,
    };
  }

  Went::As(took)
}

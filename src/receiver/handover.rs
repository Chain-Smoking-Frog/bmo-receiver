//! The hand-overs a chat service makes (docs/api.md, 「The chat services」): a message handed over live, edited or
//! read back, and the files a message's gathering promised, served by bmo-chat-client's receiving-side router and
//! judged by the one receiver. What the service already knows of the room is taken as it says it; a hand-over that
//! says nothing of the room is read off the room's road. What the platform handed over beside a message as its
//! `metadata` is kept as it arrived once the message is judged, and a message handed over as a line the platform
//! said is kept as a fixed line, its code and fields beside its words. A message said live and kept goes on to the
//! room's other providers, and a provider's copy of a message carried to it from the room is that message, held
//! already (docs/receiver.md, 「A room's chat providers」). A typing mark and a presence change are held and told as
//! the present, never kept (docs/receiver.md, 「Typing and presence」).

use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use bmo_chat_client::{
  AccountQuery, AccountsQuery, Admission, AvatarChange, Call, Callers, ChatReceiver, Deletion, ErrorCode,
  FileItem, GatheredPatch, HandedMessage, HeldMessage, InboundChatContext, MessageLine, MessageOrigin,
  OwnNode, PresenceChange, ReactionChange, ReadChange, ReceiverAccount, ReceiverRoom, RoomFacts, RoomMove,
  RoomQuery, RoomsQuery, TypingMark, WireError, receiver_router,
};
use serde_json::{Value, json};
use tokio::time::Instant;

use super::{Context, Inbound, NotReceived, Receiver, Room, metadata, ownership};
use crate::presence::taken::linked;
use crate::receiver::{reads, resends};
use crate::roads::providers::{self, Carried, Delivery, SaidBy};
use crate::{all, now_ms};

// Who said a message a chat service handed over, as it goes on to the room's other providers: a person the web unit
// links to an account, the owner as anyone, or anyone else.
async fn said_by(receiver: &Receiver, sender: Option<i64>) -> SaidBy {
  let Some(sender) = sender else { return SaidBy::Room };
  let account = linked(receiver, sender).await;

  account.map_or(SaidBy::Room, |account| SaidBy::Person { account })
}

/// The message as the receiver keeps it, its moment in epoch milliseconds as the record keeps it.
pub fn inbound(room_id: i64, message_id: i64, account_id: Option<i64>, message: &HandedMessage) -> Inbound {
  Inbound {
    chat_id: room_id,
    message_id,
    sender_id: message.sender_id,
    sender_name: message.sender_name.clone(),
    sent_at: message.sent_at,
    text: message.text.clone(),
    image_path: None,
    image_state: None,
    transcript: None,
    voice_seconds: None,
    voice_state: None,
    reply_to_message_id: message.reply_to_message_id,
    quoted_passage: message.context.quoted_passage.clone(),
    via: message.via.clone(),
    reader_account: account_id,
    mode: serde_json::to_value(message.mode)
      .ok()
      .and_then(|mode| mode.as_str().map(str::to_owned)),
    via_reader: None,
    agents_own: None,
    album: message.album,
  }
}

/// The message answering what the room keeps: a reply to the provider's copy of a kept message names the kept
/// message, by the number the room keeps it under (docs/receiver.md, 「A room's chat providers」).
async fn answering_the_kept(receiver: &Receiver, mut said: Inbound) -> Result<Inbound, NotReceived> {
  if let Some(target) = said.reply_to_message_id
    && let Some(kept) = providers::copied(receiver.db(), said.chat_id, &said.via, target).await?
  {
    said.reply_to_message_id = Some(kept);
  }

  Ok(said)
}

/// What the platform said beside the message, as the receiver reads it.
pub fn context(context: &InboundChatContext) -> Context {
  Context {
    room_title: context.room_title.clone(),
    sender_username: context.sender_username.clone(),
    reply_to_sender_id: context.reply_to_sender_id,
    spoken_text: context.spoken_text.clone(),
    carries_file: context.carries_file,
    gathering: false,
    line: None,
    place: context.place.as_ref().map(|place| json!(place)),
  }
}

/// The line a message is, where the platform said one, as a fixed line is kept: its `code` and its `fields` as they
/// came, a code the receiver does not know among them (bmo-chat's docs/contract.md, 「Lines」).
pub fn line(line: &MessageLine) -> Value {
  json!({ "code": line.code, "fields": line.fields })
}

/// A file a message carried, as a send carries it on.
pub fn file_item(file: &bmo_chat_client::MessageFile) -> FileItem {
  FileItem {
    name: file.name.clone(),
    mime: file.mime.clone(),
    bytes: file.bytes.clone(),
  }
}

/// The message as the receiving side hands it back once kept, or why its read mode names none the protocol knows.
fn handed(
  inbound: &Inbound,
  files: Vec<bmo_chat_client::MessageFile>,
  room: RoomFacts,
) -> Result<HandedMessage, WireError> {
  let mode = inbound.mode.clone().unwrap_or_else(|| "direct".to_owned());
  let mode = serde_json::from_value(serde_json::json!(mode)).map_err(|why| {
    failed(format!("the kept read mode `{mode}` is no mode the chat protocol knows: {why}"))
  })?;

  Ok(HandedMessage {
    origin: MessageOrigin::Live,
    sender_id: inbound.sender_id,
    sender_name: inbound.sender_name.clone(),
    sent_at: inbound.sent_at,
    text: inbound.text.clone(),
    line: None,
    reply_to_message_id: inbound.reply_to_message_id,
    via: inbound.via.clone(),
    album: inbound.album,
    mode,
    context: InboundChatContext::default(),
    room,
    files,
    gathering: false,
    gather_failure: None,
  })
}

impl Receiver {
  // The room as the hand-over says it, or as its road says it where the hand-over says nothing.
  // Whether a line handed over is the service's copy of a message the room keeps. A service may hand the copy over
  // before the send that made it has told its number, so a line that could be a send still on its way waits for it.
  async fn copy_of_a_send(
    &self,
    room_id: i64,
    message_id: i64,
    account_id: Option<i64>,
    message: &HandedMessage,
  ) -> Result<bool, WireError> {
    let stored = |why| failed(NotReceived::Store(why));
    let tag = message.context.tag.as_deref();
    let until = Instant::now() + self.echo_wait();
    let mut agents_own = None;

    loop {
      // Read before the look for the copy: a number written between the two is then seen by the look.
      let since = now_ms() - i64::try_from(self.echo_wait().as_millis()).unwrap_or(i64::MAX);
      let sending =
        providers::on_their_way(self.db(), room_id, &message.via, since).await.map_err(stored)?;

      if providers::echo(self.db(), room_id, &message.via, message_id, tag)
        .await
        .map_err(stored)?
      {
        return Ok(true);
      }

      if sending.is_empty() || Instant::now() >= until {
        return Ok(false);
      }

      let words = [Some(message.text.as_str()), message.context.spoken_text.as_deref()];
      let same_words = sending.iter().any(|sent| {
        !sent.trim().is_empty() && words.iter().flatten().any(|word| word.trim() == sent.trim())
      });

      if !same_words {
        let own = match agents_own {
          Some(own) => own,
          None => {
            let room = self
              .room_of(room_id, message.room)
              .await
              .map_err(|why| failed(NotReceived::from(why)))?;
            let said = inbound(room_id, message_id, account_id, message);

            ownership::is_agents_own(self, &said, &context(&message.context), room)
              .await
              .map_err(failed)?
          }
        };
        agents_own = Some(own);

        if !own {
          return Ok(false);
        }
      }

      tokio::time::sleep(self.echo_pause()).await;
    }
  }

  async fn room_of(&self, room_id: i64, facts: RoomFacts) -> Result<Room, String> {
    if facts == RoomFacts::default() {
      return self.roads().room_facts(room_id).await;
    }

    Ok(Room {
      identity: facts.identity,
      private_to: facts.private_to,
      sealed: false,
    })
  }
}

// The rooms and roads whose hand-over was not taken, so the journal says it once for each.
static UNTAKEN: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<(i64, String)>>> =
  std::sync::LazyLock::new(Default::default);

fn untaken(room_id: i64, via: &str) {
  let told = UNTAKEN
    .lock()
    .unwrap_or_else(std::sync::PoisonError::into_inner)
    .insert((room_id, via.to_owned()));

  if told {
    println!(
      "bmo-receiver: room {room_id}'s providers do not name {via}, so what {via} hands over for it is not taken"
    );
  }
}

// The rooms and roads whose hand-over the owner's keeping choice left untaken, so the journal says it once for
// each.
static UNKEPT: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<(i64, String)>>> =
  std::sync::LazyLock::new(Default::default);

// The rooms, accounts and roads whose hand-over through a person's account was not taken, so the journal says
// it once for each (docs/receiver.md, 「A room read through a person's account」).
static UNHELD: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<(i64, String, i64)>>> =
  std::sync::LazyLock::new(Default::default);

fn unheld_through(room_id: i64, via: &str, account: i64) {
  let told = UNHELD.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert((
    room_id,
    via.to_owned(),
    account,
  ));

  if told {
    println!(
      "bmo-receiver: account {account} set no messenger account on {via}, so what {via} hands over for room {room_id} through that account is not taken"
    );
  }
}

fn unkept_room(room_id: i64, via: &str) {
  let told = UNKEPT
    .lock()
    .unwrap_or_else(std::sync::PoisonError::into_inner)
    .insert((room_id, via.to_owned()));

  if told {
    println!(
      "bmo-receiver: room {room_id} stands on no list and its keeping choice is not to keep such a room, so what {via} hands over for it is not taken"
    );
  }
}

fn failed(why: impl std::fmt::Display) -> WireError {
  WireError::new(ErrorCode::Failed, format!("The hand-over was not taken: {why}."))
}

#[async_trait]
impl ChatReceiver for Receiver {
  async fn room_moved(&self, told: RoomMove) -> Result<(), WireError> {
    crate::room_moves::told(self, &told)
      .await
      .map_err(|why| failed(NotReceived::Store(why)))
  }

  async fn hand_over(
    &self,
    room_id: i64,
    message_id: i64,
    account_id: Option<i64>,
    message: HandedMessage,
  ) -> Result<HeldMessage, WireError> {
    // A provider's copy of a message the room already keeps, carried to it from the room, is that message.
    let copy = !matches!(message.origin, MessageOrigin::Edit)
      && self.copy_of_a_send(room_id, message_id, account_id, &message).await?;

    if copy {
      if let Some(tag) = message.context.tag.as_deref().and_then(|tag| tag.trim().parse::<i64>().ok())
        && let Err(why) =
          resends::echoed(self.db(), self.news(), self.data_root(), room_id, &message.via, tag).await
      {
        eprintln!("chat {room_id}: what was heard back was not settled: {}", why.detail);
      }

      return Ok(HeldMessage {
        created: false,
        message,
      });
    }

    // A room whose chosen providers do not name the road takes nothing it hands over (docs/receiver.md, 「A room's
    // chat providers」).
    if !self
      .roads()
      .admits(room_id, &message.via)
      .await
      .map_err(|why| failed(NotReceived::from(why)))?
    {
      untaken(room_id, &message.via);

      return Ok(HeldMessage {
        created: false,
        message,
      });
    }

    // A line read through a person's own messenger account is taken where the receiver reads that account: one
    // it already holds words of read through it, or one whose person set an account on this service
    // (docs/receiver.md, 「A room read through a person's account」). What of it is kept is then the person's
    // keeping choice, as for any room.
    if let Some(account) = account_id
      && !super::readers::holds_through(self, room_id, &message.via, account)
        .await
        .map_err(|why| failed(NotReceived::Store(why)))?
    {
      let set_here = match self.roads().messenger_of(account, &message.via).await {
        Ok(set) => set.is_some(),
        // A chain that cannot be read refuses the hand-over, so the service hands the line again rather than
        // have it kept under a person the chain never named.
        Err(why) => return Err(failed(why)),
      };

      if !set_here {
        unheld_through(room_id, &message.via, account);

        return Ok(HeldMessage {
          created: false,
          message,
        });
      }
    }

    // A room nothing holds is taken only as the keeping choice of the person whose account read it says, else the
    // service's, the owner's own commands in it always (docs/receiver.md, 「Keeping a room never added」).
    let room = self
      .room_of(room_id, message.room)
      .await
      .map_err(|why| failed(NotReceived::from(why)))?;

    self.admin_senders().read(self).await;
    let unkept = self
      .unkept(room_id, &message.via, account_id)
      .await
      .map_err(|why| failed(NotReceived::Store(why)))?;
    let command = matches!(message.origin, MessageOrigin::Live)
      && self.owner_command(
        &inbound(room_id, message_id, account_id, &message),
        message.gathering || !message.files.is_empty(),
      );

    if unkept && !command {
      unkept_room(room_id, &message.via);

      return Ok(HeldMessage {
        created: false,
        message,
      });
    }

    let held = rows_holds(self, room_id, message_id, &message.via).await.map_err(failed)?;
    let said = answering_the_kept(self, inbound(room_id, message_id, account_id, &message))
      .await
      .map_err(failed)?;
    let mut seen = context(&message.context);
    seen.gathering = message.gathering;
    seen.line = message.line.as_ref().map(line);

    match message.origin {
      MessageOrigin::History => {
        Receiver::history(self, &said, &seen, room).await.map_err(failed)?;
      }
      MessageOrigin::Edit => {
        Receiver::edited(self, &said, &seen, room).await.map_err(failed)?;
      }
      MessageOrigin::Live if message.gathering || !message.files.is_empty() => {
        Receiver::attachment(self, &said, &seen, room, &message.files).await.map_err(failed)?;
      }
      MessageOrigin::Live => {
        Receiver::message(self, &said, &seen, room).await.map_err(failed)?;
      }
    }

    if let Some(metadata) = message.context.metadata.as_ref() {
      metadata::keep(self.db(), room_id, message_id, metadata)
        .await
        .map_err(|why| failed(NotReceived::Store(why)))?;
    }

    // A send that outlasted the wait may have told its number while this copy of it was being kept.
    if !matches!(message.origin, MessageOrigin::Edit)
      && providers::fold_copy(self.db(), room_id, &message.via, message_id)
        .await
        .map_err(|why| failed(NotReceived::Store(why)))?
    {
      return Ok(HeldMessage {
        created: false,
        message,
      });
    }

    // A message said live and kept now goes to the room's other providers; one read back from the past, or one
    // the room already held, goes nowhere.
    if matches!(message.origin, MessageOrigin::Live)
      && !held
      && rows_holds(self, room_id, message_id, &message.via).await.map_err(failed)?
    {
      let carried = if message.files.is_empty() {
        (!message.gathering).then(|| Carried::words(seen.spoken_text.as_deref().unwrap_or(&said.text)))
      } else {
        Some(Carried::Files {
          files: message.files.iter().map(file_item).collect(),
          caption: seen.spoken_text.clone().unwrap_or_default(),
        })
      };

      if let Some(carried) = carried {
        let delivery = Delivery {
          quoted_passage: None,
          chat_id: room_id,
          message_id,
          reply_to: said.reply_to_message_id,
          said_by: said_by(self, said.sender_id).await,
          prefix: None,
          standing: vec![said.via.clone()],
          barred: vec![],
          carried,
        };

        self.speech().deliver(&delivery).await;
      }
    }

    Ok(HeldMessage {
      created: matches!(message.origin, MessageOrigin::Live) && !held,
      message,
    })
  }

  async fn gathered(
    &self,
    room_id: i64,
    message_id: i64,
    patch: GatheredPatch,
  ) -> Result<HandedMessage, WireError> {
    let Some(inbound) = rows_message(self, room_id, message_id).await.map_err(failed)? else {
      return Err(WireError::new(
        ErrorCode::NotFound,
        format!("The receiver keeps no message {message_id} in room {room_id}."),
      ));
    };
    Receiver::gathered(self, room_id, message_id, &inbound.via, &patch)
      .await
      .map_err(failed)?;

    // The files a gathering promised go to the room's other providers once they stand.
    if patch.gather_failure.is_none() && !patch.files.is_empty() {
      let delivery = Delivery {
        quoted_passage: None,
        chat_id: room_id,
        message_id,
        reply_to: inbound.reply_to_message_id,
        said_by: said_by(self, inbound.sender_id).await,
        prefix: None,
        standing: vec![inbound.via.clone()],
        barred: vec![],
        carried: Carried::Files {
          files: patch.files.iter().map(file_item).collect(),
          caption: String::new(),
        },
      };

      self.speech().deliver(&delivery).await;
    }
    let room = self.roads().room_facts(room_id).await.map_err(failed)?;

    handed(
      &inbound,
      patch.files,
      RoomFacts {
        identity: room.identity,
        private_to: room.private_to,
      },
    )
  }

  async fn avatars_changed(&self, change: AvatarChange) -> Result<(), WireError> {
    super::avatars::changed(self, &change.via, &change.room_ids, &change.person_ids).await;

    Ok(())
  }

  async fn typing_marked(&self, mark: TypingMark) -> Result<(), WireError> {
    crate::presence::taken::typing_marked(self, mark).await;

    Ok(())
  }

  async fn presence_changed(&self, change: PresenceChange) -> Result<(), WireError> {
    crate::presence::taken::presence_changed(self, change).await;

    Ok(())
  }

  async fn reactions_changed(&self, change: ReactionChange) -> Result<(), WireError> {
    let store =
      |why: crate::Fault| WireError::new(ErrorCode::Failed, format!("The reactions were not kept: {why}."));
    let reactors: Vec<(String, Option<String>)> = change
      .reactions
      .iter()
      .map(|person| {
        let by = person.person_id.map_or_else(|| change.via.clone(), |id| id.to_string());

        (by, person.emojis.first().cloned())
      })
      .collect();

    let missing = || {
      WireError::new(
        ErrorCode::NotFound,
        format!("Room {} holds no message {}.", change.room_id, change.message_id),
      )
    };
    // A message the account knows by no number the room holds is found by who sent it and when.
    let message_id = match change.stamp {
      Some(stamp) => {
        crate::receiver::platform::stamped(self.db(), change.room_id, stamp.sender_id, stamp.sent_at)
          .await
          .map_err(store)?
          .ok_or_else(missing)?
      }
      None => change.message_id,
    };

    if !crate::receiver::platform::reactions(self.db(), change.room_id, message_id, &reactors, change.whole)
      .await
      .map_err(store)?
    {
      return Err(missing());
    }

    self.news().publish(&crate::events::message_changed(change.room_id, message_id));

    Ok(())
  }

  async fn reads_changed(&self, change: ReadChange) -> Result<(), WireError> {
    let store = |why: crate::Fault| {
      WireError::new(ErrorCode::Failed, format!("The read counts were not kept: {why}."))
    };

    for read in &change.reads {
      // A message the account knows by no number the room holds is found by who sent it and when, and a number the
      // service gave its copy of a kept message names that message.
      let message_id = match read.stamp {
        Some(stamp) => {
          crate::receiver::platform::stamped(self.db(), change.room_id, stamp.sender_id, stamp.sent_at)
            .await
            .map_err(store)?
        }
        None => Some(
          providers::copied(self.db(), change.room_id, &change.via, read.message_id)
            .await
            .map_err(store)?
            .unwrap_or(read.message_id),
        ),
      };
      let Some(message_id) = message_id else {
        continue;
      };

      if crate::receiver::platform::read_count(
        self.db(),
        change.room_id,
        message_id,
        &change.via,
        read.readers,
      )
      .await
      .map_err(store)?
      {
        self.news().publish(&crate::events::message_changed(change.room_id, message_id));
      }
    }

    Ok(())
  }

  async fn deleted(&self, deletion: Deletion) -> Result<(), WireError> {
    let store =
      |why: crate::Fault| WireError::new(ErrorCode::Failed, format!("The deletion was not kept: {why}."));
    let mut named = deletion.message_ids.clone();

    // A message the account knows by no number the room holds is found by who sent it and when.
    for stamp in &deletion.stamps {
      if let Some(found) =
        crate::receiver::platform::stamped(self.db(), deletion.room_id, stamp.sender_id, stamp.sent_at)
          .await
          .map_err(store)?
      {
        named.push(found);
      }
    }

    let marked = crate::receiver::platform::deleted(self.db(), deletion.room_id, &named)
      .await
      .map_err(store)?;

    for message_id in marked {
      self.news().publish(&crate::events::message_changed(deletion.room_id, message_id));
    }

    Ok(())
  }

  async fn room(&self, room_id: i64, query: RoomQuery) -> Result<Option<ReceiverRoom>, WireError> {
    // Read off what is kept alone: the asking service may be answering the receiver's own question about this room,
    // and asking it again would start that pair of questions over (docs/receiver.md, 「What is kept for a moment」).
    let roads = self.roads().kept_alone();
    let held = reads::oldest(self.db(), room_id)
      .await
      .map_err(|why| WireError::new(ErrorCode::Failed, format!("The room could not be read: {why}.")))?;
    // Listened to only where the console's room list holds the room (docs/wake.md, 「Who reaches the session」).
    let listened = self
      .listens(room_id)
      .await
      .map_err(|why| WireError::new(ErrorCode::Failed, format!("The room could not be read: {why}.")))?;
    // The people's words of a room added on the asking service, in whatever mode, are its to read
    // (docs/receiver.md, 「A read-only room」).
    let read = providers::read_asked(self.db(), &roads, room_id, &query.via)
      .await
      .map_err(|why| WireError::new(ErrorCode::Failed, format!("The room could not be read: {why}.")))?;
    let Some((message_id, sent_at)) = held else {
      return Ok((listened || read).then_some(ReceiverRoom {
        id: room_id,
        listened,
        read,
        oldest_message_id: None,
        oldest_sent_at: None,
      }));
    };

    Ok(Some(ReceiverRoom {
      id: room_id,
      listened,
      read,
      oldest_message_id: Some(message_id),
      oldest_sent_at: Some(sent_at),
    }))
  }

  async fn rooms(&self, query: RoomsQuery) -> Result<Vec<ReceiverRoom>, WireError> {
    let rooms: Vec<i64> = all(
      self.db(),
      r#"SELECT DISTINCT "chat_id" FROM "messages" WHERE "via" = $1
         AND "chat_id" > $2 ORDER BY "chat_id""#,
      vec![query.via.clone().into(), query.after.unwrap_or(i64::MIN).into()],
    )
    .await
    .map_err(|why| WireError::new(ErrorCode::Failed, format!("The rooms could not be read: {why}.")))?
    .iter()
    .map(|row| row.try_get::<i64>("", "chat_id").unwrap_or(0))
    .collect();
    let mut answered: Vec<ReceiverRoom> = vec![];

    for room_id in rooms {
      if let Some(limit) = query.limit
        && answered.len() >= usize::try_from(limit).unwrap_or(usize::MAX)
      {
        break;
      }

      if let Some(room) = ChatReceiver::room(
        self,
        room_id,
        RoomQuery {
          via: query.via.clone(),
        },
      )
      .await?
      {
        answered.push(room);
      }
    }

    Ok(answered)
  }

  async fn accounts(&self, query: AccountsQuery) -> Result<Vec<ReceiverAccount>, WireError> {
    super::readers::every(self, &query.via, query.after, query.limit)
      .await
      .map_err(|why| WireError::new(ErrorCode::Failed, format!("The accounts could not be read: {why}.")))
  }

  async fn account(
    &self,
    account_id: i64,
    query: AccountQuery,
  ) -> Result<Option<ReceiverAccount>, WireError> {
    super::readers::one(self, &query.via, account_id)
      .await
      .map_err(|why| WireError::new(ErrorCode::Failed, format!("The account could not be read: {why}.")))
  }

  async fn own_node(&self, account_id: i64, query: AccountQuery) -> Result<Option<OwnNode>, WireError> {
    super::readers::own_node(self, &query.via, account_id)
      .await
      .map_err(|why| WireError::new(ErrorCode::Failed, format!("The own PC could not be read: {why}.")))
  }

  // A file carried as a part is written into the message-file store's spool, so filing it moves it within one disk
  // (docs/room-files.md, 「Message files」).
  fn spool(&self) -> PathBuf {
    self.data_root().spool()
  }
}

// Whether the record already holds this message on its road.
async fn rows_holds(
  receiver: &Receiver,
  room_id: i64,
  message_id: i64,
  via: &str,
) -> Result<bool, NotReceived> {
  Ok(crate::receiver::rows::message(receiver.db(), room_id, message_id, via).await?.is_some())
}

// The kept row, as the record holds it.
async fn rows_message(
  receiver: &Receiver,
  room_id: i64,
  message_id: i64,
) -> Result<Option<Inbound>, NotReceived> {
  Ok(crate::receiver::rows::message(receiver.db(), room_id, message_id, "").await?)
}

/// The chat services that call the receiver under a key of their own, which the web unit answers for: a key
/// is admitted where the unit it belongs to holds `viewer` on every chat object of the receiver's for a read and
/// `editor` for any other call, and, where the call names the account it acts for, acts for that account. A key the
/// web unit does not know or does not answer for is not admitted, and nor is any in standalone mode, where no
/// web unit stands.
struct ChatCallers {
  receiver: Receiver,
}

#[async_trait]
impl Callers for ChatCallers {
  async fn admits(&self, key: &str, call: &Call<'_>) -> bool {
    if !self.receiver.platform_mode().judges() {
      return false;
    }

    let relation = crate::routes::keys::relation_of(call.method);
    let web = &self.receiver.units().web;
    let held = |verdict: Option<receiver_ports::web::Verdict>| {
      verdict.is_some_and(|verdict| verdict.caller.is_some() && verdict.holds)
    };

    if !held(web.caller_verdict(key, relation, crate::routes::keys::CHAT, None).await.ok()) {
      return false;
    }

    match call.acting {
      None => true,
      Some(acting) => match acting.trim().parse::<i64>() {
        Ok(account) => held(
          web
            .caller_verdict(
              key,
              relation,
              &crate::relations::person(account),
              Some(&crate::relations::user(account)),
            )
            .await
            .ok(),
        ),
        Err(_) => false,
      },
    }
  }
}

/// The chat services' receiving-side routes over this receiver, answering only a request that carries the
/// receiver's token or the key of a chat service the web unit says may call it. They stand under `/chat`, so a
/// provider's base address names that prefix and the receiver's own `/rooms` stays its own. An empty token is no
/// credential: under one an empty bearer, or none, is refused.
pub fn routes(receiver: Receiver, token: impl Into<String>) -> axum::Router {
  let token = token.into();
  let empty = token.trim().is_empty();
  let admission = Admission::token(token).with_callers(Arc::new(ChatCallers {
    receiver: receiver.clone(),
  }));
  let routes = axum::Router::new().nest("/chat", receiver_router(Arc::new(receiver), admission));

  if empty {
    return routes.layer(axum::middleware::from_fn(no_credential));
  }

  routes
}

// Every request that carries no bearer, or an empty one, refused as one carrying no token the receiver knows.
async fn no_credential(
  request: axum::extract::Request,
  next: axum::middleware::Next,
) -> axum::response::Response {
  use axum::response::IntoResponse;
  use headers::authorization::Bearer;
  use headers::{Authorization, HeaderMapExt};

  let carried = request
    .headers()
    .typed_get::<Authorization<Bearer>>()
    .is_some_and(|Authorization(bearer)| !bearer.token().is_empty());

  if carried {
    return next.run(request).await;
  }

  let error = WireError::new(ErrorCode::Unauthorized, "The bearer token is missing or wrong.");

  (axum::http::StatusCode::UNAUTHORIZED, axum::Json(error)).into_response()
}

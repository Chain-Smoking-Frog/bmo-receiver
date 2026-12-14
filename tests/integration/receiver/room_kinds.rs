//! One table of line ownership over every kind of room (docs/messages.md, 「The archive」): the same cases —
//! words, a picture, a file and a voice note put in on the console, the same typed in the messenger itself, and
//! the agent's own line — run through a bot's group, a one-to-one read through a person's own account with
//! supervisors and without, a console room, and a Teams, a KakaoTalk and a Discord room. Every kind answers the
//! same way: a person's line keeps the person's name and no agent and keeps its file; the agent's line keeps the
//! agent, keeps no wake, and keeps its words without the tag; a console line is the person's whatever it begins
//! with, tags among them. A new kind of room joins the table by standing in it; that sameness is what keeps
//! rooms from differing.

use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::extract::Request;
use axum::http::StatusCode;
use bmo_chat_client::{ChatFileKind, ChatModeStanding, ChatVoice, GatheredPatch, MessageFile};
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::presence::{Mark, Who};
use bmo_receiver::receiver::rows;
use bmo_receiver::receiver::wake;
use bmo_receiver::receiver::wake::agents::default_name_tag;
use bmo_receiver::receiver::{Context, Inbound, Room};
use bmo_receiver::roads::{Road, providers};
use bmo_receiver::routes::routes;
use receiver_policy::roads::ROADS;
use serde_json::Value;
use tower::ServiceExt;

use crate::integration::common::Scratch;
use crate::integration::common::units::{
  AGENT, OWNER, SENDER, StandInChat, Standing, owned_by, registration, standing, woken,
};

/// The number the bot speaks under in each service's group, and the person's account whose own number is the
/// room's identity where a service reads the room through it — the owner's own, the case of the live fault.
const BOT: i64 = 7;
const ACCOUNT: i64 = 1;
/// The account the agent's registration names as its owner.
const AGENTS_OWNER: i64 = 4_242;
const PERSON_NAME: &str = "ahas";
/// The room read through the owner's own account, whose identity is his number: the fault's shape.
const THROUGH: i64 = -6_001;
/// A person whose number the deployment, the record and the web unit all know nothing of, reading a room of
/// theirs through their own account: the same rule, the same answer (note 5364).
const LINKED_NOWHERE: i64 = -6_003;
const STRANGER: i64 = 4_242;
/// The voices a room answers when its chat service speaks there with an account of its own, and when it is read
/// through a person's account alone (docs/receiver.md, 「A room read through a person's account」).
const OWN_ACCOUNT: [ChatVoice; 3] = [ChatVoice::BotAccount, ChatVoice::HumanReader, ChatVoice::HumanAvatar];
const PERSONS_ACCOUNT: [ChatVoice; 2] = [ChatVoice::HumanReader, ChatVoice::HumanAvatar];

// The table's cases, one message number each, in every kind of room.
const CONSOLE_WORDS: i64 = 1;
const CONSOLE_TAGGED: i64 = 2;
const CONSOLE_PICTURE: i64 = 3;
const CONSOLE_FILE: i64 = 4;
const CONSOLE_VOICE: i64 = 5;
const MESSENGER_WORDS: i64 = 6;
const MESSENGER_PICTURE: i64 = 7;
const MESSENGER_FILE: i64 = 8;
const MESSENGER_VOICE: i64 = 9;
const AGENT_LINE: i64 = 10;
// A person's line kept before anything wakes, the reply made to it, and the number the room's chat service gave
// its copy of a console line.
const REPLY_TARGET: i64 = 11;
const REPLY: i64 = 12;
// The agent's line and the person's line kept while their typing mark stands, and the number the room's chat
// service gave its copy of a console line.
const AGENT_TYPING: i64 = 13;
const PERSON_TYPING: i64 = 14;
// Another member of the room, typing in the messenger itself.
const MESSENGER_MEMBER: i64 = 15;
const COPY: i64 = 900;
// A console room's agent line is its own send kept on the record, which no messenger hands over; the record
// numbers it below every message the room holds.
const AGENT_KEPT: i64 = -1;

// One kind of room: its road, what the road answers for it, how it hands a line over, and whose words are spoken
// there. Every field of the hand-over is what that road really sends, so a road that reads a room in a voice of
// its own and a road that reads it through a person's account are both tried as they are (note 5368).
#[derive(Debug)]
struct Kind {
  room: i64,
  road: &'static str,
  identity: Option<i64>,
  // Whose lines the table's person speaks here: the owner's, or those of a person the deployment, the record and
  // the web unit know nothing of.
  person: i64,
  // Whether the service speaks in the room with an account of its own, which is the voice its answer for the
  // room holds among the voices the room is read by.
  own: bool,
  // Whether the hand-over of a line names the account that read it.
  reader: bool,
  // The voice the road reads a person's own line in, and the voice it reads the agent's in. What a voice says is
  // the road's own: some stamp the avatar voice on every line they read through a person's account.
  person_voice: &'static str,
  agent_voice: &'static str,
  // Whether the agent's line carries its name tag, as the roads answered in the avatar voice keep it.
  tagged: bool,
  // Whether the room names the supervisor and is listened to, so a person's words wake it.
  answered: bool,
  // A room the record holds alone has no messenger to type into.
  record_only: bool,
}

fn kinds() -> Vec<Kind> {
  vec![
    // A group the service's own account speaks in.
    Kind {
      room: -9_001,
      road: "road-a",
      identity: Some(BOT),
      person: OWNER,
      own: true,
      reader: false,
      person_voice: "bot-account",
      agent_voice: "bot-account",
      tagged: false,
      answered: true,
      record_only: false,
    },
    // The fault's shape: a one-to-one read through the owner's own account, which the road answers as its
    // identity, and hands the person's lines in under it.
    Kind {
      room: THROUGH,
      road: "road-a",
      identity: Some(OWNER),
      person: OWNER,
      own: false,
      reader: true,
      person_voice: "bot-account",
      agent_voice: "human-avatar",
      tagged: true,
      answered: true,
      record_only: false,
    },
    // The same room with nothing answering it.
    Kind {
      room: THROUGH - 1,
      road: "road-a",
      identity: Some(OWNER),
      person: OWNER,
      own: false,
      reader: true,
      person_voice: "bot-account",
      agent_voice: "human-avatar",
      tagged: true,
      answered: false,
      record_only: false,
    },
    // The same again for a person whose number the receiver knows nowhere: their own words stay theirs.
    Kind {
      room: LINKED_NOWHERE,
      road: "road-a",
      identity: Some(STRANGER),
      person: STRANGER,
      own: false,
      reader: true,
      person_voice: "bot-account",
      agent_voice: "human-avatar",
      tagged: true,
      answered: true,
      record_only: false,
    },
    // A room the console holds alone, with no messenger under it.
    Kind {
      room: -9_002,
      road: "",
      identity: None,
      person: OWNER,
      own: false,
      reader: false,
      person_voice: "",
      agent_voice: "",
      tagged: false,
      answered: true,
      record_only: true,
    },
    // A room of a person's own account read on a node, whose road stamps the avatar voice on every line it reads
    // there and speaks the room itself besides: the person's number is not its identity.
    Kind {
      room: -9_003,
      road: "teams",
      identity: Some(BOT + 10),
      person: OWNER,
      own: true,
      reader: true,
      person_voice: "human-avatar",
      agent_voice: "human-avatar",
      tagged: true,
      answered: true,
      record_only: false,
    },
    // An open chat read through a person's account by a road that has no account of its own there, hands every
    // line over in the avatar voice, keeps the tag on the agent's line and numbers the agent as its identity.
    Kind {
      room: -9_004,
      road: "kakaotalk",
      identity: Some(BOT + 20),
      person: OWNER,
      own: false,
      reader: false,
      person_voice: "human-avatar",
      agent_voice: "human-avatar",
      tagged: true,
      answered: true,
      record_only: false,
    },
    // A room a service reads with its own account alone: it reads no person's account at all.
    Kind {
      room: -9_005,
      road: "discord",
      identity: Some(BOT + 30),
      person: OWNER,
      own: true,
      reader: false,
      person_voice: "bot-account",
      agent_voice: "bot-account",
      tagged: false,
      answered: true,
      record_only: false,
    },
  ]
}

fn room(kind: &Kind) -> Room {
  Room {
    identity: kind.identity,
    private_to: None,
    sealed: false,
  }
}

// The line of one case: a console line comes in on the record road whoever the room is; a messenger line comes
// in on the room's road, in the voice that road reads it in, naming the account it read it through where the road
// names one. The agent's line stands under the number its words go under there.
fn line(kind: &Kind, message: i64, text: &str, console: bool, agent: bool) -> Inbound {
  spoken(kind, message, text, console, agent, kind.person, PERSON_NAME)
}

// The same case spoken by another hand: `sender` typed it, under the name their messenger shows them by.
fn spoken(
  kind: &Kind,
  message: i64,
  text: &str,
  console: bool,
  agent: bool,
  sender: i64,
  name: &str,
) -> Inbound {
  let (via, mode, reader, from) = if console {
    (Road::Record.key().to_owned(), None, None, Some(sender))
  } else if agent && kind.record_only {
    (Road::Record.key().to_owned(), None, None, None)
  } else if agent {
    (
      kind.road.to_owned(),
      Some(kind.agent_voice.to_owned()),
      kind.reader.then_some(ACCOUNT),
      kind.identity,
    )
  } else {
    (
      kind.road.to_owned(),
      Some(kind.person_voice.to_owned()),
      kind.reader.then_some(ACCOUNT),
      Some(sender),
    )
  };

  Inbound {
    chat_id: kind.room,
    message_id: message,
    sender_id: from,
    sender_name: if agent { SENDER.to_owned() } else { name.to_owned() },
    sent_at: 1_760_000_000_000 + message,
    text: text.to_owned(),
    image_path: None,
    image_state: None,
    transcript: None,
    voice_seconds: None,
    voice_state: None,
    reply_to_message_id: None,
    quoted_passage: None,
    via,
    mode,
    via_reader: None,
    agents_own: None,
    reader_account: reader,
    album: None,
  }
}

// A file handed in with the words typed above it, as the console and the messenger hand one.
fn captioned(caption: &str) -> Context {
  Context {
    spoken_text: Some(caption.to_owned()),
    carries_file: true,
    ..Context::default()
  }
}

fn picture() -> MessageFile {
  MessageFile {
    id: "1".into(),
    name: "screen.jpg".into(),
    mime: "image/jpeg".into(),
    bytes: vec![0xff, 0xd8].into(),
    kind: None,
  }
}

fn document() -> MessageFile {
  MessageFile {
    id: "2".into(),
    name: "plan.pdf".into(),
    mime: "application/pdf".into(),
    bytes: vec![0x25, 0x50].into(),
    kind: None,
  }
}

fn voice_note() -> MessageFile {
  MessageFile {
    id: "3".into(),
    name: "note.ogg".into(),
    mime: "audio/ogg".into(),
    bytes: vec![0x4f, 0x67].into(),
    kind: None,
  }
}

// The kept row as the table reads it: whose name it stands under, whose words it holds, what its file left on
// it, and what was heard of it.
struct Row {
  name: String,
  agent: Option<String>,
  image: bool,
  file: bool,
  transcript: Option<String>,
  text: String,
}

async fn kept(scratch: &Scratch, kind: &Kind, message: i64) -> Row {
  let rows = scratch
    .texts(&format!(
      r#"SELECT concat_ws('|', "sender_name", COALESCE("agent_name", '~'),
                 ("image_path" IS NOT NULL)::text,
                 EXISTS (SELECT 1 FROM "collected_items" c WHERE c."chat_id" = m."chat_id" AND c."message_id" = m."message_id")::text,
                 COALESCE("transcript", '~'), "text")
         FROM "messages" m WHERE "chat_id" = {} AND "message_id" = {}"#,
      kind.room,
      message
    ))
    .await;
  let kept = rows
    .first()
    .unwrap_or_else(|| panic!("room {} holds no message {}", kind.room, message))
    .clone();
  let mut parts = kept.splitn(6, '|');
  let mut next = |what: &str| parts.next().unwrap_or_else(|| panic!("the row read oddly: {kept} — {what}"));

  Row {
    name: next("name").to_owned(),
    agent: match next("agent") {
      "~" => None,
      other => Some(other.to_owned()),
    },
    image: next("image") == "true",
    file: next("file") == "true",
    transcript: match next("transcript") {
      "~" => None,
      other => Some(other.to_owned()),
    },
    text: next("text").to_owned(),
  }
}

#[tokio::test]
async fn one_table_of_line_ownership_runs_through_every_kind_of_room() {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let kinds = kinds();
  let mut roads: Vec<Arc<StandInChat>> = vec![];

  for road in ["road-a", "teams", "kakaotalk", "discord"] {
    let here: Vec<&Kind> = kinds.iter().filter(|kind| kind.road == road).collect();

    if here.is_empty() {
      continue;
    }

    let held: Vec<i64> = here.iter().map(|kind| kind.room).collect();
    let mut service = StandInChat::new(road).holding(&held);

    // What each room answers for the voices it is read by: a service holding an account of its own in the room
    // names its own voice beside the person's, and a room read through a person's account alone names that
    // person's voices and none of the service's own. The room's identity is the number of whichever account
    // speaks it (docs/receiver.md, 「A room read through a person's account」).
    for kind in &here {
      service =
        service.room_moding(kind.room, if kind.own { &OWN_ACCOUNT[..] } else { &PERSONS_ACCOUNT[..] });
    }

    let chat = Arc::new(service);

    chat.moding(ChatVoice::HumanAvatar, ChatModeStanding::Active);
    roads.push(chat);
  }

  let stand = woken(standing(scratch.db(), DataRoot::new(data.path()), roads));

  // Where the agent holds no account of its own its words go in its owner's, an account no person reading these
  // rooms is linked to, so no private room falls to it as its person's own supervisor.
  stand
    .agency
    .registering(vec![owned_by(registration(AGENT, SENDER, vec!["helper"], None), AGENTS_OWNER)]);

  for kind in &kinds {
    rows::allow_chat(scratch.db(), kind.room).await.unwrap();

    if kind.answered {
      scratch
        .run(
          r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2) ON CONFLICT DO NOTHING"#,
          vec![kind.room.into(), AGENT.into()],
        )
        .await;
    }

    // The agent holds no account of its own, so an answered messenger room is answered in its owner's account
    // wherever the service's own account does not answer it, which takes the room's avatar switch on.
    if kind.answered && !kind.record_only {
      bmo_receiver::roads::avatar::set(scratch.db(), kind.room, true, 0).await.unwrap();
    }

    if kind.record_only {
      scratch
        .run(
          r#"INSERT INTO "provider_rooms" ("provider", "room_id", "chat_id", "title") VALUES ($1, $2, $3, $4)"#,
          vec![
            Road::Record.key().into(),
            kind.room.to_string().into(),
            kind.room.into(),
            "a console room".into(),
          ],
        )
        .await;
    }
  }

  let tag = default_name_tag(SENDER);
  let receiver = &stand.receiver;

  for kind in &kinds {
    let room = room(kind);
    let said = Context::default();

    // A person's own line, kept before anything has woken, and the reply made to it: the row answered names no
    // agent, so a reply to it is no reply to the agent and wakes nobody — whatever number the room answers as its
    // identity, which in a room read through a person's account is the number of the line replied to
    // (docs/wake.md, 「Who reaches the session」).
    if !kind.record_only {
      scratch
        .run(
          r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via")
             VALUES ($1, $2, $3, $4, $5, $6, $7)"#,
          vec![
            kind.room.into(),
            REPLY_TARGET.into(),
            kind.person.into(),
            PERSON_NAME.into(),
            1_760_000_000_000i64.into(),
            "a line typed first".into(),
            kind.road.into(),
          ],
        )
        .await;

      let woke = stand.taken.handed().len();

      receiver
        .message(
          &Inbound {
            reply_to_message_id: Some(REPLY_TARGET),
            quoted_passage: None,
            ..line(kind, REPLY, "an answer to the line before", false, false)
          },
          &said,
          room,
        )
        .await
        .unwrap();

      let row = kept(&scratch, kind, REPLY).await;

      assert_eq!(
        (row.name.as_str(), row.agent.as_deref()),
        (PERSON_NAME, None),
        "a reply to a person's line is itself a person's line in {kind:?}"
      );
      assert_eq!(
        stand.taken.handed().len(),
        woke,
        "and it is no reply to the agent, so it wakes nobody in {kind:?}"
      );
    }

    // Words put in on the console: the person's, in every kind of room, whatever the room's identity is.
    receiver
      .message(&line(kind, CONSOLE_WORDS, "helper, hello from the console", true, false), &said, room)
      .await
      .unwrap();

    // The same beginning with the agent's name tag: still the person's — on a console line the tag is read
    // nowhere, so it stays in the words.
    receiver
      .message(&line(kind, CONSOLE_TAGGED, &format!("{tag} helper, do this"), true, false), &said, room)
      .await
      .unwrap();

    // A picture, a file and a voice note put in on the console: kept with their bytes and their hearing, as the
    // person's, whoever the room answers. Their caption calls the room's helper, as any word in a group must.
    let voice_mark = format!("{} helper, a note", ROADS.marks.voice);

    receiver
      .attachment(
        &line(kind, CONSOLE_PICTURE, "helper, a screen", true, false),
        &captioned("helper, a screen"),
        room,
        &[picture()],
      )
      .await
      .unwrap();
    receiver
      .attachment(
        &line(kind, CONSOLE_FILE, "helper, a plan", true, false),
        &captioned("helper, a plan"),
        room,
        &[document()],
      )
      .await
      .unwrap();
    receiver
      .attachment(
        &line(kind, CONSOLE_VOICE, &voice_mark, true, false),
        &captioned(&voice_mark),
        room,
        &[voice_note()],
      )
      .await
      .unwrap();

    // The same typed in the messenger itself: the person's in the bot's group and on every service, and in the
    // room read through their own account, where their number is what the room answers as its identity.
    if !kind.record_only {
      receiver
        .message(
          &line(kind, MESSENGER_WORDS, "helper, typed in the messenger", false, false),
          &said,
          room,
        )
        .await
        .unwrap();
      receiver
        .attachment(
          &line(kind, MESSENGER_PICTURE, "helper, a screen too", false, false),
          &captioned("helper, a screen too"),
          room,
          &[picture()],
        )
        .await
        .unwrap();
      receiver
        .attachment(
          &line(kind, MESSENGER_FILE, "helper, a plan too", false, false),
          &captioned("helper, a plan too"),
          room,
          &[document()],
        )
        .await
        .unwrap();
      receiver
        .attachment(
          &line(kind, MESSENGER_VOICE, &voice_mark, false, false),
          &captioned(&voice_mark),
          room,
          &[voice_note()],
        )
        .await
        .unwrap();

      // Another member of the room, typing there themselves, in whatever voice the road reads it in: a line
      // under a member's own number is the member's and no agent's, whatever the room answers as its identity.
      receiver
        .message(
          &spoken(kind, MESSENGER_MEMBER, "helper, a member speaks", false, false, MEMBER, MEMBER_NAME),
          &said,
          room,
        )
        .await
        .unwrap();

      let member = kept(&scratch, kind, MESSENGER_MEMBER).await;

      assert_eq!(
        (member.name.as_str(), member.agent.as_deref()),
        (MEMBER_NAME, None),
        "a member's line under their own number is theirs, in whatever voice the road read it, in {kind:?}"
      );
    }

    // The agent's own line, under the number its words stand there: kept as its send and waking nobody. In the
    // room read through a person's account it carries its tag, which comes off its kept words. A console room
    // has no messenger to hand one over: its agent line is the record's own send, kept named with its speaker.
    if kind.record_only {
      receiver
        .speech()
        .kept(kind.room, "the record's own line", None, None, None)
        .await
        .unwrap();
    } else {
      let typed = if kind.tagged { format!("{tag}\nanswered") } else { "answered".to_owned() };

      receiver
        .message(&line(kind, AGENT_LINE, &typed, false, true), &said, room)
        .await
        .unwrap();
    }

    // Every person's line stands under the person with no agent, whatever it came by and whatever the room;
    // the files came through on both roads; the voice was heard on both.
    let people: Vec<i64> = if kind.record_only {
      [CONSOLE_WORDS, CONSOLE_TAGGED, CONSOLE_PICTURE, CONSOLE_FILE, CONSOLE_VOICE].to_vec()
    } else {
      [
        CONSOLE_WORDS,
        CONSOLE_TAGGED,
        CONSOLE_PICTURE,
        CONSOLE_FILE,
        CONSOLE_VOICE,
        MESSENGER_WORDS,
        MESSENGER_PICTURE,
        MESSENGER_FILE,
        MESSENGER_VOICE,
      ]
      .to_vec()
    };

    for message in &people {
      let row = kept(&scratch, kind, *message).await;

      assert_eq!(row.name, PERSON_NAME, "a person's line stands under them in {kind:?}: {message}");
      assert_eq!(row.agent, None, "and under no agent in {kind:?}: {message}");
    }

    let tagged = kept(&scratch, kind, CONSOLE_TAGGED).await;

    assert_eq!(
      tagged.text,
      format!("{tag} helper, do this"),
      "the tag is no mark on a console line and stays in its words in {kind:?}"
    );

    for message in people.iter().filter(|case| {
      matches!(
        **case,
        CONSOLE_FILE
          | CONSOLE_PICTURE
          | CONSOLE_VOICE
          | MESSENGER_PICTURE
          | MESSENGER_FILE
          | MESSENGER_VOICE
      )
    }) {
      let row = kept(&scratch, kind, *message).await;

      assert!(row.file || row.image, "the file kept its bytes in {kind:?}: {message}");
    }

    for message in people.iter().filter(|case| matches!(**case, CONSOLE_VOICE | MESSENGER_VOICE)) {
      let row = kept(&scratch, kind, *message).await;

      assert_eq!(
        row.transcript.as_deref(),
        Some("a voice note"),
        "and the voice note was heard in {kind:?}: {message}"
      );
    }

    // The agent's line: named, filed with its agent, its words kept without the tag.
    let agent_case = if kind.record_only { AGENT_KEPT } else { AGENT_LINE };
    let row = kept(&scratch, kind, agent_case).await;

    assert_eq!(
      (row.name.as_str(), row.agent.as_deref()),
      (SENDER, Some(AGENT)),
      "the agent's line keeps its agent and its name in {kind:?}"
    );

    if !kind.record_only {
      assert_eq!(row.text, "answered", "and its words stand without the tag in {kind:?}");
    }

    // Waking: every person's line of an answered room reached the conversations, the agent's line never, and a
    // room naming no supervisor never at all.
    let woke = stand.taken.handed().into_iter().filter(|handed| handed.chat_id == kind.room).count();

    assert_eq!(
      woke,
      if kind.answered { people.len() + if kind.record_only { 0 } else { 1 } } else { 0 },
      "the answered rooms wake on every person's line and never the agent's: {kind:?}"
    );

    for handed in stand.taken.handed().into_iter().filter(|handed| handed.chat_id == kind.room) {
      assert_eq!(handed.agent, AGENT, "the room's answerer was woken in {kind:?}");
    }

    if kind.record_only {
      continue;
    }

    // The person's words put in on the console, handed back by the room's chat service as the copy it made of
    // them: the copy's number names the row it was carried from, which stays one row and stays theirs — being
    // carried out of the room says nothing of whose words these are (docs/messages.md, 「The archive」).
    providers::stood(scratch.db(), kind.room, CONSOLE_WORDS, kind.road, Some(COPY))
      .await
      .unwrap();
    let back = providers::copied(scratch.db(), kind.room, kind.road, COPY).await.unwrap();

    assert_eq!(
      back,
      Some(CONSOLE_WORDS),
      "the service's copy is read as the row it was carried from in {kind:?}"
    );

    receiver
      .message(&line(kind, CONSOLE_WORDS, "helper, hello from the console", false, false), &said, room)
      .await
      .unwrap();

    let row = kept(&scratch, kind, CONSOLE_WORDS).await;

    assert_eq!(row.name, PERSON_NAME, "and the copy coming back stays the person's own in {kind:?}");
    assert_eq!(row.agent, None, "under no agent in {kind:?}");
    assert_eq!(
      held(&scratch, kind.room, "helper, hello from the console").await,
      1,
      "the copy is no second row in {kind:?}"
    );

    // That line said again with other words, typed in the messenger itself: an edit of a person's line keeps
    // their name, their no agent and the words as they were said again.
    let again = "helper, typed again";

    receiver
      .edited(
        &line(kind, MESSENGER_WORDS, again, false, false),
        &Context {
          spoken_text: Some(again.to_owned()),
          ..Context::default()
        },
        room,
      )
      .await
      .unwrap();

    let edited = kept(&scratch, kind, MESSENGER_WORDS).await;

    assert_eq!(edited.text, again, "an edited person's line keeps its new words in {kind:?}");
    assert_eq!(
      (edited.name.as_str(), edited.agent.as_deref()),
      (PERSON_NAME, None),
      "and their name under no agent in {kind:?}"
    );

    // Their typing mark: it stands through the agent's own line kept under their number, which is what a room read
    // through their account files both under, and it ends at a line of theirs
    // (docs/receiver.md, 「A typing mark」).
    receiver.present().mark(
      receiver.news_shared(),
      Mark {
        room: kind.room,
        who: Who::Person {
          via: kind.road.to_owned(),
          person: kind.person,
        },
        via: Some(kind.road.to_owned()),
        on: true,
        lasts: Some(std::time::Duration::from_secs(600)),
        speaker: None,
      },
    );

    assert_eq!(receiver.present().writing_in(kind.room).len(), 1, "the mark stands in {kind:?}");

    receiver
      .message(&line(kind, AGENT_TYPING, &format!("{tag}\nanswered again"), false, true), &said, room)
      .await
      .unwrap();

    assert_eq!(
      receiver.present().writing_in(kind.room).len(),
      1,
      "the agent's line under their number ends no mark of theirs in {kind:?}"
    );

    receiver
      .message(&line(kind, PERSON_TYPING, "helper, said while typing", false, false), &said, room)
      .await
      .unwrap();

    assert!(
      receiver.present().writing_in(kind.room).is_empty(),
      "and a line of theirs ends their own mark in {kind:?}"
    );
  }
}

// How many rows of a room hold these words.
async fn held(scratch: &Scratch, room: i64, text: &str) -> i64 {
  scratch
    .count(
      r#"SELECT count(*) FROM "messages" WHERE "chat_id" = $1 AND "text" = $2"#,
      vec![room.into(), text.into()],
    )
    .await
}

/// A bot's group that the same service also reads through a person's own account, as the live rooms answering
/// `bot-account`, `human-reader` and `human-avatar` on one road do: its identity is the bot's own number, and a
/// person's line carried there names the account that read it. The room names the default answerer and one
/// supervisor beside it, whose words the road files under a number of their own.
struct BotGroup {
  scratch: Scratch,
  _data: tempfile::TempDir,
  stand: Standing,
  room: i64,
}

const GROUP: i64 = -9_010;
/// The other supervisor of the group, and the number its road gave it there.
const OTHER: &str = "agent-b";
const OTHER_NAME: &str = "Agent B";
const OTHER_NUMBER: i64 = 8;
/// A member of the group, typing in the messenger itself.
const MEMBER: i64 = 99;
const MEMBER_NAME: &str = "member";

impl BotGroup {
  async fn new() -> Self {
    let scratch = Scratch::new().await;
    let data = tempfile::tempdir().unwrap();
    let chat = Arc::new(
      StandInChat::new("road-a")
        .holding(&[GROUP])
        .agent_in(GROUP, BOT)
        .room_moding(GROUP, &OWN_ACCOUNT[..]),
    );

    for voice in [ChatVoice::BotAccount, ChatVoice::HumanReader, ChatVoice::HumanAvatar] {
      chat.moding(voice, ChatModeStanding::Active);
    }

    let stand = woken(standing(scratch.db(), DataRoot::new(data.path()), vec![chat]));

    stand.agency.registering(vec![
      registration(AGENT, SENDER, vec!["helper"], None),
      registration(OTHER, OTHER_NAME, vec!["other"], None),
    ]);
    rows::allow_chat(scratch.db(), GROUP).await.unwrap();
    scratch
      .run(
        r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2), ($1, $3)"#,
        vec![GROUP.into(), AGENT.into(), OTHER.into()],
      )
      .await;
    scratch
      .run(
        r#"INSERT INTO "provider_users" ("provider", "user_id", "sender_id") VALUES ($1, $2, $3)"#,
        vec!["road-a".into(), OTHER.into(), OTHER_NUMBER.into()],
      )
      .await;

    BotGroup {
      scratch,
      _data: data,
      stand,
      room: GROUP,
    }
  }

  fn room(&self) -> Room {
    Room {
      identity: Some(BOT),
      private_to: None,
      sealed: false,
    }
  }

  /// A line the room's chat service hands over: `sender` typed it, through the person's account where
  /// `through` names one, in the voice the road read it.
  fn handed(
    &self,
    message: i64,
    sender: i64,
    name: &str,
    text: &str,
    voice: &str,
    through: bool,
  ) -> Inbound {
    Inbound {
      chat_id: self.room,
      message_id: message,
      sender_id: Some(sender),
      sender_name: name.to_owned(),
      sent_at: 1_760_000_000_000 + message,
      text: text.to_owned(),
      image_path: None,
      image_state: None,
      transcript: None,
      voice_seconds: None,
      voice_state: None,
      reply_to_message_id: None,
      quoted_passage: None,
      via: "road-a".to_owned(),
      mode: Some(voice.to_owned()),
      via_reader: None,
      agents_own: None,
      reader_account: through.then_some(ACCOUNT),
      album: None,
    }
  }

  /// Who the record keeps a row's words under: its name, its agent and its words.
  async fn kept(&self, message: i64) -> (String, Option<String>, String) {
    let held = self
      .scratch
      .texts(&format!(
        r#"SELECT concat_ws('|', "sender_name", COALESCE("agent_name", '~'), "text")
           FROM "messages" WHERE "chat_id" = {} AND "message_id" = {}"#,
        self.room, message
      ))
      .await;
    let row = held.first().unwrap_or_else(|| panic!("the group holds no message {message}")).clone();
    let mut parts = row.splitn(3, '|');

    (
      parts.next().unwrap_or_default().to_owned(),
      match parts.next().unwrap_or("~") {
        "~" => None,
        agent => Some(agent.to_owned()),
      },
      parts.next().unwrap_or_default().to_owned(),
    )
  }

  fn woken(&self) -> usize {
    self
      .stand
      .taken
      .handed()
      .into_iter()
      .filter(|handed| handed.chat_id == self.room)
      .count()
  }

  /// A member's message whose file the service is still gathering, and then the patch carrying that file.
  async fn gathered(&self, message: i64, text: &str, context: Context, file: MessageFile) -> Inbound {
    let handed = self.handed(message, MEMBER, MEMBER_NAME, text, "bot-account", false);
    let context = Context {
      gathering: true,
      ..context
    };
    let receiver = &self.stand.receiver;

    receiver
      .attachment(&handed, &context, self.room(), &[] as &[MessageFile])
      .await
      .unwrap();
    assert_eq!(self.woken(), 0, "nothing is woken ahead of the bytes");
    receiver
      .gathered(self.room, message, "road-a", &GatheredPatch::kept(vec![file]))
      .await
      .unwrap();

    handed
  }
}

fn video_sticker() -> MessageFile {
  MessageFile {
    id: "4".into(),
    name: "sticker.webm".into(),
    mime: "video/webm".into(),
    bytes: vec![0x1a, 0x45].into(),
    kind: Some(ChatFileKind::Sticker),
  }
}

#[tokio::test]
async fn a_sticker_gathered_later_is_no_call_by_its_sets_name_and_rides_the_request_after_it() {
  let group = BotGroup::new().await;
  let set = "[Sticker ❤️ (cat_by_helper_bot)]";
  let sticker = group.gathered(1, set, Context::default(), video_sticker()).await;

  assert_eq!(group.woken(), 0, "the set's name the service wrote calls nobody");
  assert!(
    !wake::wakes(&group.stand.receiver, AGENT, &sticker, group.room()).await.unwrap(),
    "nor does it where a restart weighs the kept line again"
  );

  let request = group.handed(2, MEMBER, MEMBER_NAME, "helper, look", "bot-account", false);

  group.stand.receiver.message(&request, &Context::default(), group.room()).await.unwrap();

  assert_eq!(group.woken(), 1);
  assert_eq!(
    group.stand.taken.handed()[0].files,
    [1],
    "the sticker woke nobody, so it leads the request"
  );
}

#[tokio::test]
async fn a_file_gathered_later_wakes_by_the_words_its_sender_typed() {
  let typed = |words: &str, carries_file: bool| Context {
    spoken_text: Some(words.to_owned()),
    carries_file,
    ..Context::default()
  };

  for (text, context) in [
    ("[Video]", typed("helper, look", true)),
    ("helper, do this", typed("helper, do this", false)),
  ] {
    let group = BotGroup::new().await;

    group.gathered(1, text, context, video_sticker()).await;

    assert_eq!(group.woken(), 1, "{text}");
    assert_eq!(group.stand.taken.handed()[0].agent, AGENT, "{text}");
  }
}

#[tokio::test]
async fn a_name_tag_typed_by_a_member_of_the_group_stays_their_own_line_and_wakes_as_any() {
  let group = BotGroup::new().await;
  let tag = default_name_tag(SENDER);
  let said = format!("{tag} helper, do this");

  group
    .stand
    .receiver
    .message(
      &group.handed(1, MEMBER, MEMBER_NAME, &said, "bot-account", false),
      &Context::default(),
      group.room(),
    )
    .await
    .unwrap();

  let (name, agent, text) = group.kept(1).await;

  assert_eq!(
    (name.as_str(), agent.as_deref()),
    (MEMBER_NAME, None),
    "the tag is no member's agent's mark: their line stands under them"
  );
  assert_eq!(text, said, "and its words keep the tag they began with");
  assert_eq!(group.woken(), 1, "and it wakes the answerer it calls, as any member's word does");
  assert_eq!(group.stand.taken.handed()[0].agent, AGENT, "the room's answerer was woken");
}

#[tokio::test]
async fn the_groups_own_bot_line_read_back_through_a_persons_account_stays_the_agents_and_wakes_nobody() {
  let group = BotGroup::new().await;

  group
    .stand
    .receiver
    .message(
      &group.handed(1, BOT, "Bot", "answered by the group's bot", "human-reader", true),
      &Context::default(),
      group.room(),
    )
    .await
    .unwrap();

  let (name, agent, text) = group.kept(1).await;

  assert_eq!(
    (name.as_str(), agent.as_deref()),
    (SENDER, Some(AGENT)),
    "a line under the room's own number stays the agent's though a person's account read it"
  );
  assert_eq!(text, "answered by the group's bot");
  assert_eq!(group.woken(), 0, "and the agent is never woken by its own line");
}

#[tokio::test]
async fn another_supervisors_line_under_its_own_number_stays_its_own_and_is_neither_unread_nor_a_wake() {
  let group = BotGroup::new().await;
  let receiver = &group.stand.receiver;
  let said = "said by the other answerer";
  // The receiver sends it as the other supervisor's, the road giving it the number it filed that agent under,
  // and answers with the number of its copy there.
  let row = receiver
    .speech()
    .kept(group.room, said, Some(("road-a", Some(COPY))), Some(OTHER), None)
    .await
    .unwrap();
  let back = providers::copied(group.scratch.db(), group.room, "road-a", COPY).await.unwrap();

  assert_eq!(back, Some(row), "the copy the service made is read as the row it was carried from");

  // The service hands the copy back, under the other supervisor's own number, which is not the room's identity.
  receiver
    .message(
      &group.handed(row, OTHER_NUMBER, OTHER_NAME, said, "bot-account", false),
      &Context::default(),
      group.room(),
    )
    .await
    .unwrap();

  let (name, agent, text) = group.kept(row).await;

  assert_eq!(
    (name.as_str(), agent.as_deref()),
    (OTHER_NAME, Some(OTHER)),
    "the line stands under the agent the road gave that number, not the default answerer"
  );
  assert_eq!(text, said);

  // The same supervisor's next line, typed in the messenger itself, which the record never held: the number this
  // road gave that agent says whose it is, where the room's identity names only the voice the road speaks in.
  let direct = 200;

  receiver
    .message(
      &group.handed(direct, OTHER_NUMBER, OTHER_NAME, "asked there directly", "bot-account", false),
      &Context::default(),
      group.room(),
    )
    .await
    .unwrap();

  let (name, agent, _) = group.kept(direct).await;

  assert_eq!(
    (name.as_str(), agent.as_deref()),
    (OTHER_NAME, Some(OTHER)),
    "a line the room never held is kept as the agent the road numbers, not as a member's"
  );
  assert_eq!(group.woken(), 0, "and no answerer of the room is woken by another's words");

  // The restart backlog skips exactly the rows the record keeps as an agent's, by this same reading.
  let after = rows::messages_after(group.scratch.db(), group.room, 0, "road-a").await.unwrap();
  let agents = rows::agent_message_ids(group.scratch.db(), group.room, &after).await.unwrap();

  for line in [row, direct] {
    assert!(agents.contains(&line), "and message {line} is no unread word of the backlog");
  }
}

/// An open chat read through a person's account by a service that hands over every line it reads there in the
/// avatar voice, because with it the voice says which account read the line and not who spoke it
/// (bmo-kakaotalk's `docs/kakao.md`, 「The avatar mode」).
const KAKAO: i64 = -9_011;

#[tokio::test]
async fn a_members_line_handed_in_the_avatar_voice_stays_theirs_and_wakes_as_any() {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let chat = Arc::new(StandInChat::new("kakaotalk").holding(&[KAKAO]).agent_in(KAKAO, OWNER));

  chat.moding(ChatVoice::HumanAvatar, ChatModeStanding::Active);

  let stand = woken(standing(scratch.db(), DataRoot::new(data.path()), vec![chat]));

  stand.agency.registering(vec![registration(AGENT, SENDER, vec!["helper"], None)]);
  rows::allow_chat(scratch.db(), KAKAO).await.unwrap();
  scratch
    .run(
      r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2)"#,
      vec![KAKAO.into(), AGENT.into()],
    )
    .await;

  // A third member of the open chat: their line the road read through the account's person, so it comes in the
  // avatar voice, and under the member's own number, which is neither the room's identity nor a number the road
  // gave any agent.
  let said = "helper, a word from a member";
  let member = Inbound {
    chat_id: KAKAO,
    message_id: 1,
    sender_id: Some(MEMBER),
    sender_name: MEMBER_NAME.to_owned(),
    sent_at: 1_760_000_000_001,
    text: said.to_owned(),
    image_path: None,
    image_state: None,
    transcript: None,
    voice_seconds: None,
    voice_state: None,
    reply_to_message_id: None,
    quoted_passage: None,
    via: "kakaotalk".to_owned(),
    mode: Some("human-avatar".to_owned()),
    via_reader: None,
    agents_own: None,
    reader_account: Some(ACCOUNT),
    album: None,
  };

  stand
    .receiver
    .message(
      &member,
      &Context::default(),
      Room {
        identity: Some(OWNER),
        private_to: None,
        sealed: false,
      },
    )
    .await
    .unwrap();

  let held = scratch
    .texts(&format!(
      r#"SELECT concat_ws('|', "sender_name", COALESCE("agent_name", '~'), "text")
         FROM "messages" WHERE "chat_id" = {KAKAO} AND "message_id" = 1"#
    ))
    .await;
  let row = held.first().expect("the member's line was kept").clone();
  let mut parts = row.splitn(3, '|');

  assert_eq!(
    (parts.next().unwrap_or_default(), parts.next().unwrap_or_default()),
    (MEMBER_NAME, "~"),
    "the avatar voice says nothing of who spoke: the member's own number keeps them their line's person"
  );
  assert_eq!(
    parts.next().unwrap_or_default(),
    said,
    "and its words stand as they came, with nothing taken off them"
  );
  let woken = stand
    .taken
    .handed()
    .into_iter()
    .filter(|handed| handed.chat_id == KAKAO)
    .collect::<Vec<_>>();

  assert_eq!(woken.len(), 1, "and the line wakes the room's answerer, as any member's word does");
  assert_eq!(woken[0].agent, AGENT, "the room's answerer was woken");
}

/// A one-to-one read through the owner's own account, which its road answers as its identity, where the agent
/// answers through that account: the live room's shape (docs/receiver.md, 「A room read through a person's
/// account」).
const ANSWERED_THROUGH: i64 = -9_012;
const ROUTE_TOKEN: &str = "the-token";

// A line the room's road hands over through the owner's account: `sender` typed it, in the voice the road read it.
fn read_through(message: i64, sender: i64, name: &str, text: &str, voice: &str) -> Inbound {
  Inbound {
    chat_id: ANSWERED_THROUGH,
    message_id: message,
    sender_id: Some(sender),
    sender_name: name.to_owned(),
    sent_at: 1_760_000_000_000 + message,
    text: text.to_owned(),
    image_path: None,
    image_state: None,
    transcript: None,
    voice_seconds: None,
    voice_state: None,
    reply_to_message_id: None,
    quoted_passage: None,
    via: "road-a".to_owned(),
    mode: Some(voice.to_owned()),
    via_reader: None,
    agents_own: None,
    reader_account: Some(ACCOUNT),
    album: None,
  }
}

#[tokio::test]
async fn the_agents_answer_sent_through_a_persons_account_stays_its_own_beside_the_persons_lines() {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let chat = Arc::new(
    StandInChat::new("road-a")
      .holding(&[ANSWERED_THROUGH])
      .agent_in(ANSWERED_THROUGH, OWNER)
      .room_moding(ANSWERED_THROUGH, &PERSONS_ACCOUNT[..]),
  );

  chat.moding(ChatVoice::HumanAvatar, ChatModeStanding::Active);

  let stand = woken(standing(scratch.db(), DataRoot::new(data.path()), vec![chat]));

  stand.agency.registering(vec![registration(AGENT, SENDER, vec!["helper"], None)]);
  rows::allow_chat(scratch.db(), ANSWERED_THROUGH).await.unwrap();
  scratch
    .run(
      r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2)"#,
      vec![ANSWERED_THROUGH.into(), AGENT.into()],
    )
    .await;

  let receiver = &stand.receiver;
  let room = Room {
    identity: Some(OWNER),
    private_to: None,
    sealed: false,
  };
  let said = Context::default();
  let tag = default_name_tag(SENDER);
  // The agent's picture, set before it answers: it never goes on the owner's number its answers stand under.
  scratch
    .run(
      r#"INSERT INTO "agent_avatar_sets" ("agent_name", "path", "set_at") VALUES ($1, $2, $3)"#,
      vec![AGENT.into(), "/avatars/set/agent/agent.jpg".into(), 1.into()],
    )
    .await;

  // The owner's words put in on the console, kept on the record under his own number.
  let console = Inbound {
    via: Road::Record.key().to_owned(),
    mode: None,
    reader_account: None,
    ..read_through(-1, OWNER, PERSON_NAME, "a word from the console", "")
  };

  receiver.message(&console, &said, room).await.unwrap();

  // The agent's answer, sent by the receiver itself through the owner's account in the agent's avatar voice: the
  // road answers it with the number of its copy there, and the row stands under that number and the room's
  // identity, which is the owner's own.
  let answer = receiver
    .speech()
    .kept(
      ANSWERED_THROUGH,
      "answered",
      Some(("road-a", Some(COPY))),
      None,
      Some(ChatVoice::HumanAvatar),
    )
    .await
    .unwrap();

  assert_eq!(answer, COPY, "the answer stands under the number of its copy on the road");

  // The road reads that copy back through the account, as the agent's: under the identity, in the avatar voice,
  // its words behind the tag. It lands on the same row and wakes nobody.
  let before = stand.taken.handed().len();

  receiver
    .message(
      &read_through(COPY, OWNER, SENDER, &format!("{tag}\nanswered"), "human-avatar"),
      &said,
      room,
    )
    .await
    .unwrap();

  assert_eq!(
    stand.taken.handed().len(),
    before,
    "the agent is never woken by its own answer read back"
  );
  assert_eq!(
    held(&scratch, ANSWERED_THROUGH, "answered").await,
    1,
    "the copy read back is the same one row"
  );

  // The owner's next line, typed in the messenger itself under the same number.
  receiver
    .message(
      &read_through(21, OWNER, PERSON_NAME, "typed in the messenger", "bot-account"),
      &said,
      room,
    )
    .await
    .unwrap();

  // What the console reads: each line's agent on the messages route, the one verdict a reader of the room draws
  // its name, its face and its side from. The owner's lines and the agent's share one number here.
  let port = routes(receiver.clone(), ROUTE_TOKEN);
  let request = Request::get(format!("/rooms/{ANSWERED_THROUGH}/messages?limit=10"))
    .header("authorization", format!("Bearer {ROUTE_TOKEN}"))
    .body(Body::empty())
    .unwrap();
  let answered = port.oneshot(request).await.unwrap();

  assert_eq!(answered.status(), StatusCode::OK);

  let page: Value =
    serde_json::from_slice(&to_bytes(answered.into_body(), usize::MAX).await.unwrap()).unwrap();
  let lines: Vec<(i64, Option<String>, String, i64)> = page["items"]
    .as_array()
    .expect("the page lists its messages")
    .iter()
    .map(|item| {
      (
        item["id"].as_i64().unwrap_or_default(),
        item["agentName"].as_str().map(str::to_owned),
        item["senderName"].as_str().unwrap_or_default().to_owned(),
        item["senderId"].as_i64().unwrap_or_default(),
      )
    })
    .collect();
  let line = |message: i64| {
    lines
      .iter()
      .find(|(id, ..)| *id == message)
      .cloned()
      .unwrap_or_else(|| panic!("the page holds no message {message}: {lines:?}"))
  };

  assert_eq!(
    line(-1),
    (-1, None, PERSON_NAME.to_owned(), OWNER),
    "the owner's console line is his, under no agent"
  );
  assert_eq!(
    line(COPY),
    (COPY, Some(AGENT.to_owned()), SENDER.to_owned(), OWNER),
    "the agent's answer through his account is the agent's, under the same number"
  );
  assert_eq!(
    line(21),
    (21, None, PERSON_NAME.to_owned(), OWNER),
    "the owner's messenger line is his, under no agent"
  );
  assert!(
    scratch
      .texts(&format!(
        r#"SELECT "path" FROM "avatar_sets" WHERE "kind" = 'person' AND "subject_id" = {OWNER}"#
      ))
      .await
      .is_empty(),
    "the agent's answers through his account, sent and read back, leave the owner's number its own face"
  );
}

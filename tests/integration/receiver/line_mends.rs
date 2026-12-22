//! Taking back lines the fault misfiled as an agent's (docs/messages.md, 「The archive」): on a scratch store
//! standing in for the live one, the pass lists the rows first and writes nothing; the mending gives the person
//! their name and no agent and leaves the avatar lines, the agent's own record sends and the receiver's fixed
//! lines; it is asked again and takes nothing; a misfiled picture row is asked of the chat service by the number
//! its delivery there was answered under, and kept; a sender that no longer stands as the agent's anywhere loses
//! the picture it had been made to wear; a bot's own rows are never on the list; and where files are asked, a
//! voice note of the room whose recording stands and was never heard is heard again, in a room with nothing to
//! mend as in one with something; a line kept as the agent's under another person's own number is taken back by
//! the same one decision that judges a hand-over; a row left with neither words nor file is filled from the copy
//! the room's road holds, asked by that copy's number and only again by the second the row holds; and a copy the
//! road answers as nothing is asked the second way, which is where a picture the fault lost comes back.

use std::sync::Arc;

use bmo_chat_client::MessageFile;
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::one;
use bmo_receiver::receiver::line_mends;
use bmo_receiver::receiver::rows;
use bmo_receiver::roads::Road;
use receiver_client::{FillOutcome, LineMend};

use crate::integration::common::Scratch;
use crate::integration::common::helpers::png4 as png;
use crate::integration::common::units::{
  AGENT, FilesAnswer, OWNER, SENDER, StandInChat, Standing, standing,
};

/// A room read through the owner's own account, whose identity is his number: the fault's shape.
const THROUGH: i64 = -6_007;
/// A room with a person's misfiled line and no line of the agent's under their number anywhere.
const PLAIN: i64 = -7_777;
/// A group the bot speaks in, where the agent's rows are what they say they are.
const BOT_ROOM: i64 = -7_778;
const ROAD: &str = "road-a";
const ACCOUNT: i64 = 1;
/// A person of another room, whose number stands nowhere as the agent's.
const MEMBER: i64 = 4242;
/// The record number the agent was given when its rooms were stood up.
const AGENT_NUMBER: i64 = -5;
/// The number the room's chat service answered the misfiled picture under.
const COPY: i64 = 7_700_001;
const PICTURE_PATH: &str = "/avatars/set/agent/6167656e742d61.jpg";

// One row as the fault and the honest record leave them: road, sender, the name it wears, whose agent it holds,
// the voice it was kept in and the account that heard it.
#[allow(clippy::too_many_arguments)]
async fn row(
  scratch: &Scratch,
  room: i64,
  message: i64,
  via: &str,
  sender: i64,
  name: &str,
  agent: Option<&str>,
  voice: Option<&str>,
  reader: Option<i64>,
) {
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via", "agent_name", "voice", "reader_account")
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)"#,
      vec![
        room.into(),
        message.into(),
        sender.into(),
        name.into(),
        (1_760_000_000_000 + message).into(),
        "words".into(),
        via.into(),
        agent.into(),
        voice.into(),
        reader.into(),
      ],
    )
    .await;
}

async fn marking(scratch: &Scratch, room: i64, message: i64, kind: &str) {
  scratch
    .run(
      r#"UPDATE "messages" SET "kind" = $3 WHERE "chat_id" = $1 AND "message_id" = $2"#,
      vec![room.into(), message.into(), kind.into()],
    )
    .await;
}

// The store as the fault left it: eight misfiled rows of the owner's in `THROUGH`, five avatar lines and the
// record's own agent lines beside them, the picture row carried out and answered a number; one misfiled row of
// another person's in `PLAIN`, their number made to wear the agent's picture; a bot's own rows in `BOT_ROOM`.
async fn faulted(chat: StandInChat) -> (Scratch, tempfile::TempDir, Standing, Arc<StandInChat>) {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  // What each room's road answers as its identity: the account's own number where the room is read through it,
  // and the bot's own number in the group the bot speaks in.
  let chat = Arc::new(chat.holding(&[THROUGH, BOT_ROOM]).agent_in(THROUGH, OWNER).agent_in(BOT_ROOM, 7));
  let standing = standing(scratch.db(), DataRoot::new(data.path()), vec![chat.clone()]);

  // The person who is not the owner: a user the web unit links, so their number proves a person's.
  standing.web.linking(MEMBER, "member-name".to_owned());

  for message in 10..17 {
    row(&scratch, THROUGH, message, Road::Record.key(), OWNER, SENDER, Some(AGENT), None, None).await;
  }

  row(
    &scratch,
    THROUGH,
    20,
    ROAD,
    OWNER,
    SENDER,
    Some(AGENT),
    Some("human-reader"),
    Some(ACCOUNT),
  )
  .await;

  for message in 30..35 {
    row(
      &scratch,
      THROUGH,
      message,
      ROAD,
      OWNER,
      SENDER,
      Some(AGENT),
      Some("human-avatar"),
      Some(ACCOUNT),
    )
    .await;
  }

  // The agent's own lines on the record: the receiver's fixed line and the agent's send under its number.
  row(&scratch, THROUGH, 40, Road::Record.key(), AGENT_NUMBER, SENDER, Some(AGENT), None, None).await;
  marking(&scratch, THROUGH, 40, "fixed-line").await;
  row(&scratch, THROUGH, 41, Road::Record.key(), AGENT_NUMBER, SENDER, Some(AGENT), None, None).await;

  // The misfiled picture row (the last of the seven): kept with no bytes, its one copy the number the road
  // answered when the fault carried it out.
  scratch
    .run(
      r#"INSERT INTO "room_deliveries" ("chat_id", "message_id", "provider", "provider_message_id", "delivered_at")
         VALUES ($1, $2, $3, $4, $5)"#,
      vec![THROUGH.into(), 16.into(), ROAD.into(), COPY.into(), 1_760_000_001_000_i64.into()],
    )
    .await;

  // A healthy row of the same person, which is where their name is read back from.
  row(&scratch, THROUGH, 1, ROAD, OWNER, "ahas", None, None, Some(ACCOUNT)).await;

  row(&scratch, PLAIN, 60, Road::Record.key(), MEMBER, SENDER, Some(AGENT), None, None).await;

  // The agent's picture, set and worn by both persons' numbers by the fault.
  scratch
    .run(
      r#"INSERT INTO "agent_avatar_sets" ("agent_name", "path", "set_at") VALUES ($1, $2, $3)"#,
      vec![AGENT.into(), PICTURE_PATH.into(), 1.into()],
    )
    .await;

  for number in [OWNER, MEMBER] {
    scratch
      .run(
        r#"INSERT INTO "avatar_sets" ("kind", "subject_id", "path", "set_at") VALUES ('person', $1, $2, $3)"#,
        vec![number.into(), PICTURE_PATH.into(), 2.into()],
      )
      .await;
  }

  // The number the record gave the agent, and the bot's own rows, which are what they say they are.
  scratch
    .run(
      r#"INSERT INTO "provider_users" ("provider", "user_id", "sender_id") VALUES ($1, $2, $3)"#,
      vec![Road::Record.key().into(), AGENT.into(), AGENT_NUMBER.into()],
    )
    .await;
  row(&scratch, BOT_ROOM, 50, ROAD, 7, SENDER, Some(AGENT), Some("bot-account"), None).await;
  row(
    &scratch,
    BOT_ROOM,
    51,
    Road::Record.key(),
    AGENT_NUMBER,
    SENDER,
    Some(AGENT),
    None,
    None,
  )
  .await;

  (scratch, data, standing, chat)
}

async fn agents_held(scratch: &Scratch, room: i64) -> i64 {
  one(
    scratch.db(),
    r#"SELECT count(*) AS "n" FROM "messages" WHERE "chat_id" = $1 AND "agent_name" IS NOT NULL"#,
    vec![room.into()],
  )
  .await
  .unwrap()
  .map(|row| row.try_get::<i64>("", "n").unwrap())
  .unwrap_or(0)
}

async fn worn(scratch: &Scratch, number: i64) -> bool {
  one(
    scratch.db(),
    r#"SELECT 1 AS "one" FROM "avatar_sets" WHERE "kind" = 'person' AND "subject_id" = $1 AND "path" = $2"#,
    vec![number.into(), PICTURE_PATH.into()],
  )
  .await
  .unwrap()
  .is_some()
}

#[tokio::test]
async fn the_pass_lists_the_misfiled_rows_mends_them_and_leaves_the_agents_own() {
  let chat = StandInChat::new(ROAD).filing(
    COPY,
    FilesAnswer::Files(vec![MessageFile {
      id: "0".into(),
      name: "".into(),
      mime: "image/png".into(),
      bytes: png().into(),
      kind: None,
    }]),
  );
  let (scratch, _data, standing, chat) = faulted(chat).await;
  let receiver = &standing.receiver;
  let dry = LineMend {
    dry_run: true,
    fetch_files: true,
  };
  let real = LineMend {
    dry_run: false,
    fetch_files: true,
  };

  // The dry run: the eight fault rows, each with the name it would take, nothing written, no file asked.
  let listed = line_mends::mend(receiver, THROUGH, &dry).await.unwrap();

  assert!(listed.dry_run);
  assert_eq!(listed.rows.len(), 8, "seven record words and the one read in the person's voice");
  assert_eq!(
    listed.rows.iter().map(|row| row.message).collect::<Vec<_>>(),
    [10, 11, 12, 13, 14, 15, 16, 20],
    "the avatar lines, the agent's record sends, the fixed line and the person's healthy rows are not on it"
  );

  for row in &listed.rows {
    assert_eq!(
      (row.agent.as_str(), row.name.as_str()),
      (AGENT, "ahas"),
      "each names the person it belongs to"
    );
    assert!(row.files.is_empty() && row.outcome.is_none(), "a dry run asks no files");
  }

  assert_eq!(agents_held(&scratch, THROUGH).await, 15, "the dry run wrote nothing");
  assert_eq!(chat.asked_files(), Vec::<i64>::new(), "and asked nothing");

  // The mending, files asked with it.
  let mended = line_mends::mend(receiver, THROUGH, &real).await.unwrap();

  assert_eq!(mended.rows.len(), 8);

  let picture = mended
    .rows
    .iter()
    .find(|row| row.message == 16)
    .expect("the picture row was on the list");

  assert_eq!(picture.outcome, Some(FillOutcome::Filled));
  assert_eq!(picture.files.len(), 1);
  assert_eq!(picture.files[0].kind, "image");
  assert_eq!(
    chat.asked_files(),
    vec![COPY],
    "the row was asked by the number its delivery was answered under"
  );

  let kept = rows::message(receiver.db(), THROUGH, 16, Road::Record.key()).await.unwrap().unwrap();

  assert!(kept.image_path.is_some(), "and its picture stands on the row now");

  for message in 10..17 {
    let kept = rows::message(receiver.db(), THROUGH, message, Road::Record.key())
      .await
      .unwrap()
      .unwrap();

    assert_eq!(
      (kept.sender_name.as_str(), kept.sender_id),
      ("ahas", Some(OWNER)),
      "the person's name is back"
    );

    let agent: Option<String> = one(
      receiver.db(),
      r#"SELECT "agent_name" FROM "messages" WHERE "chat_id" = $1 AND "message_id" = $2"#,
      vec![THROUGH.into(), message.into()],
    )
    .await
    .unwrap()
    .and_then(|row| row.try_get("", "agent_name").ok().flatten());

    assert_eq!(agent, None, "and no agent stands on it");
  }

  let voice: Option<String> = one(
    receiver.db(),
    r#"SELECT "voice" FROM "messages" WHERE "chat_id" = $1 AND "message_id" = 20"#,
    vec![THROUGH.into()],
  )
  .await
  .unwrap()
  .and_then(|row| row.try_get("", "voice").ok().flatten());

  assert_eq!(voice.as_deref(), Some("human-reader"), "how the line was read stays on the row");
  assert_eq!(
    agents_held(&scratch, THROUGH).await,
    7,
    "the five avatar lines and the two record sends stand"
  );
  assert!(
    worn(&scratch, OWNER).await,
    "his number still carries the agent's lines there, so it still wears the picture"
  );

  // Asked again, the room holds nothing to take.
  let again = line_mends::mend(receiver, THROUGH, &real).await.unwrap();

  assert!(again.rows.is_empty(), "mending is asked once");

  // The bot's own rows are nobody's fault and stand.
  let untouched = line_mends::mend(receiver, BOT_ROOM, &dry).await.unwrap();

  assert!(untouched.rows.is_empty());
  assert_eq!(agents_held(&scratch, BOT_ROOM).await, 2);

  // The other person: their row mended to the name the web unit holds, and the picture comes off a number that
  // stands as no agent's anywhere.
  let plain = line_mends::mend(receiver, PLAIN, &real).await.unwrap();

  assert_eq!(plain.rows.len(), 1);
  assert_eq!(plain.rows[0].name, "member-name");
  assert_eq!(plain.rows[0].outcome, None, "the road holds no copy of it, so no file is asked");
  assert!(plain.rows[0].unworn, "and the number loses the picture the fault put on it");
  assert!(!worn(&scratch, MEMBER).await, "which comes off the store");
  assert_eq!(agents_held(&scratch, PLAIN).await, 0);
}

// A voice note whose recording stands on the disk and whose row says its hearing failed. Without `path` the room
// holds no recording of it, which is nothing to hear.
async fn unheard(scratch: &Scratch, room: i64, message: i64, path: Option<&str>) {
  row(
    scratch,
    room,
    message,
    ROAD,
    MEMBER,
    "member-name",
    None,
    Some("human-reader"),
    Some(ACCOUNT),
  )
  .await;
  scratch
    .run(
      r#"UPDATE "messages" SET "voice_state" = 'failed' WHERE "chat_id" = $1 AND "message_id" = $2"#,
      vec![room.into(), message.into()],
    )
    .await;

  let Some(path) = path else { return };

  scratch
    .run(
      r#"INSERT INTO "collected_items"
           ("chat_id", "message_id", "sender_name", "kind", "source", "file_unique_id", "stored_path", "summary", "collected_at")
         VALUES ($1, $2, $3, 'audio', 'chat', $4, $5, NULL, $6)"#,
      vec![
        room.into(),
        message.into(),
        "member-name".into(),
        format!("{message}-1").into(),
        path.into(),
        (1_760_000_000_000 + message).into(),
      ],
    )
    .await;
}

// What a row says of its hearing now: the transcript and the state beside it.
async fn heard(scratch: &Scratch, room: i64, message: i64) -> (Option<String>, Option<String>) {
  one(
    scratch.db(),
    r#"SELECT "transcript", "voice_state" FROM "messages" WHERE "chat_id" = $1 AND "message_id" = $2"#,
    vec![room.into(), message.into()],
  )
  .await
  .unwrap()
  .map(|row| {
    (
      row.try_get::<Option<String>>("", "transcript").ok().flatten(),
      row.try_get::<Option<String>>("", "voice_state").ok().flatten(),
    )
  })
  .unwrap_or_default()
}

#[tokio::test]
async fn a_voice_note_that_could_not_be_heard_is_heard_again_by_the_same_pass() {
  let (scratch, _data, standing, _chat) = faulted(StandInChat::new(ROAD)).await;
  let receiver = &standing.receiver;
  const RECORDING: &str = "collected/-7778/70-note.ogg";

  // A room of the bot's own, holding nothing to mend and one note the listening tool never heard.
  unheard(&scratch, BOT_ROOM, 70, Some(RECORDING)).await;
  unheard(&scratch, BOT_ROOM, 71, None).await;

  // A note already heard stands untouched.
  row(
    &scratch,
    BOT_ROOM,
    72,
    ROAD,
    MEMBER,
    "member-name",
    None,
    Some("human-reader"),
    Some(ACCOUNT),
  )
  .await;
  scratch
    .run(
      r#"UPDATE "messages" SET "transcript" = 'heard before', "voice_state" = 'heard'
         WHERE "chat_id" = $1 AND "message_id" = $2"#,
      vec![BOT_ROOM.into(), 72.into()],
    )
    .await;

  let listed = line_mends::mend(
    receiver,
    BOT_ROOM,
    &LineMend {
      dry_run: true,
      fetch_files: true,
    },
  )
  .await
  .unwrap();

  assert!(listed.rows.is_empty(), "the bot's own rows are nobody's fault and stand");
  assert_eq!(
    listed.reheard.iter().map(|note| note.message).collect::<Vec<_>>(),
    [70],
    "the note whose recording stands and was never heard, not the one with no recording kept nor the one heard"
  );
  assert_eq!(listed.reheard[0].state, None, "a dry run says the note and hears nothing");
  assert!(standing.hearing.asked().is_empty(), "and hands the tool no recording");
  assert_eq!(heard(&scratch, BOT_ROOM, 70).await, (None, Some("failed".to_owned())));

  standing.hearing.saying("said aloud", Some(3.0));

  let mended = line_mends::mend(
    receiver,
    BOT_ROOM,
    &LineMend {
      dry_run: false,
      fetch_files: true,
    },
  )
  .await
  .unwrap();

  assert_eq!(mended.reheard.len(), 1, "and the room holds one note left unheard");
  assert_eq!(mended.reheard[0].state.as_deref(), Some("heard"), "the note was heard");
  assert_eq!(mended.reheard[0].seconds, Some(3.0), "with the length the tool read");
  assert_eq!(mended.reheard[0].reason, None);
  assert_eq!(
    standing.hearing.asked(),
    [std::path::PathBuf::from(RECORDING)],
    "the recording the room keeps, by the path its file row names"
  );
  assert_eq!(
    heard(&scratch, BOT_ROOM, 70).await,
    (Some("said aloud".to_owned()), Some("heard".to_owned())),
    "its row now carries what was heard"
  );
  assert_eq!(
    heard(&scratch, BOT_ROOM, 72).await,
    (Some("heard before".to_owned()), Some("heard".to_owned())),
    "and the note already heard was left as it stood"
  );

  // A note the tool still cannot hear says so on its row and in the pass's answer.
  unheard(&scratch, BOT_ROOM, 73, Some("collected/-7778/73-note.ogg")).await;
  standing.hearing.failing("the tool is not listening");

  let held = line_mends::mend(
    receiver,
    BOT_ROOM,
    &LineMend {
      dry_run: false,
      fetch_files: true,
    },
  )
  .await
  .unwrap();

  assert_eq!(held.reheard.len(), 1, "the one note left: the row already heard is never asked again");
  assert_eq!(held.reheard[0].message, 73);
  assert_eq!(held.reheard[0].state.as_deref(), Some("failed"));
  assert!(
    held.reheard[0]
      .reason
      .as_deref()
      .is_some_and(|why| why.contains("the tool is not listening")),
    "the tool's own sentence is kept: {:?}",
    held.reheard[0].reason
  );
  assert_eq!(heard(&scratch, BOT_ROOM, 73).await, (None, Some("failed".to_owned())));

  // Without the asking of files the pass takes up no note.
  let plain = line_mends::mend(receiver, BOT_ROOM, &LineMend::default()).await.unwrap();

  assert!(plain.reheard.is_empty(), "a pass that asks no files hears nothing new");
}

// A row the fault left the room with nothing of: no words, no picture, no kept file, and a copy the road
// answered a number of its own under.
async fn emptied(scratch: &Scratch, room: i64, message: i64, copy: i64) {
  row(scratch, room, message, ROAD, MEMBER, "member-name", None, None, Some(ACCOUNT)).await;
  scratch
    .run(
      r#"UPDATE "messages" SET "text" = '' WHERE "chat_id" = $1 AND "message_id" = $2"#,
      vec![room.into(), message.into()],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "room_deliveries" ("chat_id", "message_id", "provider", "provider_message_id", "delivered_at")
         VALUES ($1, $2, $3, $4, $5)"#,
      vec![
        room.into(),
        (message as i32).into(),
        ROAD.into(),
        copy.into(),
        (1_760_000_001_000 + message).into(),
      ],
    )
    .await;
}

#[tokio::test]
async fn a_line_kept_as_an_agents_under_a_members_own_number_is_taken_back() {
  let (scratch, _data, standing, _chat) = faulted(StandInChat::new(ROAD)).await;
  let receiver = &standing.receiver;

  // The KakaoTalk shape: the service hands over every line it reads through the account's person in the avatar
  // voice, so a member's own word was kept as the agent's, under the member's number and not the room's identity.
  // The room holds that member's other lines with no agent on them, which is what says the number is theirs.
  row(&scratch, THROUGH, 79, ROAD, MEMBER, "member-name", None, None, Some(ACCOUNT)).await;

  scratch
    .run(
      r#"INSERT INTO "messages"
           ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via", "agent_name", "voice", "reader_account")
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)"#,
      vec![
        THROUGH.into(),
        80.into(),
        MEMBER.into(),
        "member-name".into(),
        1_760_000_000_080i64.into(),
        "a member's own word".into(),
        ROAD.into(),
        AGENT.into(),
        "human-avatar".into(),
        ACCOUNT.into(),
      ],
    )
    .await;

  let listed = line_mends::mend(
    receiver,
    THROUGH,
    &LineMend {
      dry_run: true,
      fetch_files: false,
    },
  )
  .await
  .unwrap();

  assert!(
    listed.rows.iter().any(|row| row.message == 80),
    "a line under a member's own number is on the list: {:?}",
    listed.rows.iter().map(|row| row.message).collect::<Vec<_>>()
  );

  let mended = line_mends::mend(
    receiver,
    THROUGH,
    &LineMend {
      dry_run: false,
      fetch_files: false,
    },
  )
  .await
  .unwrap();

  assert!(mended.rows.iter().any(|row| row.message == 80 && row.agent == AGENT));

  let held = one(
    scratch.db(),
    r#"SELECT "sender_name", "agent_name" FROM "messages" WHERE "chat_id" = $1 AND "message_id" = 80"#,
    vec![THROUGH.into()],
  )
  .await
  .unwrap()
  .unwrap();

  assert_eq!(
    held.try_get::<Option<String>>("", "agent_name").unwrap(),
    None,
    "its agent is taken off"
  );
  assert_eq!(
    held.try_get::<String>("", "sender_name").unwrap(),
    "member-name",
    "and the row takes the name the record or the web unit has for that sender"
  );
  assert_eq!(
    agents_held(&scratch, THROUGH).await,
    7,
    "the five lines under the room's own number and the two record sends of the agent stand"
  );

  // A number the room knows only as an agent's keeps its rows: a road's answer for a room can move under
  // them, and the record's own witness is what the pass trusts.
  row(
    &scratch,
    THROUGH,
    81,
    ROAD,
    8_000_000_000_013,
    SENDER,
    Some(AGENT),
    Some("human-avatar"),
    None,
  )
  .await;

  let again = line_mends::mend(
    receiver,
    THROUGH,
    &LineMend {
      dry_run: true,
      fetch_files: false,
    },
  )
  .await
  .unwrap();

  assert!(
    !again.rows.iter().any(|row| row.message == 81),
    "a number that speaks no person's line in the room is left as the agent's"
  );
}

#[tokio::test]
async fn a_row_left_with_neither_words_nor_file_is_filled_from_the_rooms_copy() {
  const LOST: i64 = 7_700_002;

  let screen = || {
    FilesAnswer::Files(vec![MessageFile {
      id: "9".into(),
      name: "screen.png".into(),
      mime: "image/png".into(),
      bytes: png().into(),
      kind: None,
    }])
  };
  let chat = StandInChat::new(ROAD).filing(LOST, screen()).filing(COPY, screen());
  let (scratch, _data, standing, _chat) = faulted(chat).await;
  let receiver = &standing.receiver;

  emptied(&scratch, THROUGH, 17, LOST).await;

  let listed = line_mends::mend(
    receiver,
    THROUGH,
    &LineMend {
      dry_run: true,
      fetch_files: true,
    },
  )
  .await
  .unwrap();

  assert_eq!(
    listed.refilled.iter().map(|row| row.message).collect::<Vec<_>>(),
    [17],
    "the room's one row holding neither words nor file, whose copy the road holds"
  );
  assert_eq!(listed.refilled[0].outcome, None, "a dry run asks the road nothing");
  assert_eq!(
    one(
      scratch.db(),
      r#"SELECT count(*) AS "n" FROM "message_file_asks" WHERE "chat_id" = $1"#,
      vec![THROUGH.into()]
    )
    .await
    .unwrap()
    .map(|row| row.try_get::<i64>("", "n").unwrap()),
    Some(0),
    "and records nothing"
  );

  let filled = line_mends::mend(
    receiver,
    THROUGH,
    &LineMend {
      dry_run: false,
      fetch_files: true,
    },
  )
  .await
  .unwrap();

  assert_eq!(filled.refilled.len(), 1);
  assert_eq!(filled.refilled[0].outcome, Some(FillOutcome::Filled), "the road gave the copy back");
  assert!(!filled.refilled[0].files.is_empty(), "and its file stands under the row");

  let row = one(
    scratch.db(),
    r#"SELECT "image_path" FROM "messages" WHERE "chat_id" = $1 AND "message_id" = 17"#,
    vec![THROUGH.into()],
  )
  .await
  .unwrap()
  .unwrap();

  assert!(
    row.try_get::<Option<String>>("", "image_path").unwrap().is_some(),
    "the picture is read back onto the row it was kept empty on"
  );

  let again = line_mends::mend(
    receiver,
    THROUGH,
    &LineMend {
      dry_run: false,
      fetch_files: true,
    },
  )
  .await
  .unwrap();

  assert!(again.refilled.is_empty(), "a row once asked is not asked again");
}

// A service that reads the room through a person's account looks a line up by the second an ask names, and a row
// whose file was never kept names a second the line is not found under: asked that way it answers there is no
// file, while the same copy asked by its number alone comes back whole.
#[tokio::test]
async fn a_copy_answered_empty_is_asked_again_naming_the_second_the_row_holds() {
  const GONE: i64 = 7_700_004;
  const THERE: i64 = 7_700_005;

  let screen = || {
    FilesAnswer::Files(vec![MessageFile {
      id: "9".into(),
      name: "screen.png".into(),
      mime: "image/png".into(),
      bytes: png().into(),
      kind: None,
    }])
  };
  let chat = StandInChat::new(ROAD)
    .filing_in_order(
      GONE,
      vec![
        FilesAnswer::Refused(
          404,
          bmo_chat_client::ErrorCode::Unavailable,
          "the account found no file under this message",
        ),
        screen(),
      ],
    )
    .filing(THERE, screen())
    .filing(COPY, screen());
  let (scratch, _data, standing, chat) = faulted(chat).await;
  let receiver = &standing.receiver;

  emptied(&scratch, THROUGH, 17, GONE).await;
  emptied(&scratch, THROUGH, 18, THERE).await;

  // A past ask that kept nothing says nothing of whether the copy can still be fetched, so its row stands in the
  // list again and the record of the ask carries what this pass fetched.
  scratch
    .run(
      r#"INSERT INTO "message_file_asks"
           ("chat_id", "message_id", "outcome", "reason", "files", "bytes", "asked_at")
         VALUES ($1, $2, $3, $4, 0, 0, $5)"#,
      vec![
        THROUGH.into(),
        18.into(),
        "unavailable".into(),
        "the account found no file under this message".into(),
        1_760_000_000_000i64.into(),
      ],
    )
    .await;

  let filled = line_mends::mend(
    receiver,
    THROUGH,
    &LineMend {
      dry_run: false,
      fetch_files: true,
    },
  )
  .await
  .unwrap();

  assert_eq!(
    filled.refilled.iter().map(|row| row.message).collect::<Vec<_>>(),
    [17, 18],
    "both rows the room holds nothing of are taken up"
  );
  assert_eq!(
    filled.refilled[0].outcome,
    Some(FillOutcome::Filled),
    "the copy the road first answered as nothing came back on the ask naming the row's second"
  );
  assert_eq!(filled.refilled[1].outcome, Some(FillOutcome::Filled));
  assert!(filled.refilled[0].files.len() == 1, "one picture stands under the row");

  let asked: Vec<(i64, Option<i64>)> = chat
    .asked_files_with_stamps()
    .into_iter()
    .filter(|(copy, _)| *copy == GONE || *copy == THERE)
    .collect();

  assert_eq!(
    asked,
    [(GONE, None), (GONE, Some(1_760_000_000_017)), (THERE, None)],
    "a copy is asked by its number alone, the second named only on the ask that follows one answered empty"
  );

  let record = one(
    scratch.db(),
    r#"SELECT "outcome", "files" FROM "message_file_asks" WHERE "chat_id" = $1 AND "message_id" = 18"#,
    vec![THROUGH.into()],
  )
  .await
  .unwrap()
  .unwrap();

  assert_eq!(record.try_get::<String>("", "outcome").unwrap(), "filled");
  assert_eq!(
    record.try_get::<i64>("", "files").unwrap(),
    1,
    "the ask the earlier pass left as unavailable now carries what this one fetched"
  );
}

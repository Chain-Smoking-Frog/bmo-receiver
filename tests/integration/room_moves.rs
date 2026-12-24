//! A room given another number (docs/receiver.md, 「A room given another number」): what the two rooms held stands once
//! under the new number, each message with the speaker, the voice and the words it was said in; no row of any table
//! names the old one; the files, the units, the old number's lead and the screens follow; a room another store names,
//! or a unit that refuses, is taken up again; and an undoing puts every row back.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::http::{Method, StatusCode};
use bmo_chat_client::{ChatReceiver, NumberSpan, RoomMove};
use sea_orm::{ConnectionTrait, DatabaseConnection};
use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};
use tower::ServiceExt;

use bmo_receiver::data_root::DataRoot;
use bmo_receiver::room_moves::elsewhere::HeldBy;
use bmo_receiver::room_moves::rows::{
  KEPT, MERGED, MESSAGE_COLUMNS, PATH_COLUMNS, SESSION_COLUMNS, key_moved, tables,
};
use bmo_receiver::room_moves::{led, led_to, pass, undo};
use bmo_receiver::routes::routes;
use bmo_receiver::store::pool::all;

use crate::integration::common::Scratch;
use crate::integration::common::queue::TOKEN;
use crate::integration::common::units::{OWNER, StandInChat, Standing, deployment, standing_on};

// A one-to-one as it stood under the other person's number, and as the person's own account numbers it.
const OLD: i64 = 7_001;
const NEW: i64 = -8_200;
const OTHER: i64 = -9_001;
// The account the new room is read through, and how far the old room's numbers stood below the account's own.
const READER: i64 = 1;
const BELOW: i64 = 1_000;
const ADMIN: &str = "90";

fn told() -> RoomMove {
  RoomMove {
    via: "road-a".to_owned(),
    from_room_id: OLD,
    to_room_id: NEW,
    numbers: vec![NumberSpan {
      first: -BELOW,
      last: -1,
      add: BELOW,
    }],
  }
}

struct Bench {
  scratch: Scratch,
  data: TempDir,
  standing: Standing,
}

impl Bench {
  fn db(&self) -> &DatabaseConnection {
    self.scratch.db()
  }

  // The move told as the chat service tells it, and carried as far as it goes now.
  async fn moves(&self) {
    self.standing.receiver.room_moved(told()).await.unwrap();
    pass(&self.standing.receiver).await;
  }

  async fn asked(&self, method: Method, path: &str) -> (StatusCode, Value) {
    let request = axum::http::Request::builder()
      .method(method)
      .uri(path)
      .header("authorization", format!("Bearer {TOKEN}"))
      .body(axum::body::Body::empty())
      .unwrap();
    let answer = routes(self.standing.receiver.clone(), TOKEN).oneshot(request).await.unwrap();
    let status = answer.status();
    let body = axum::body::to_bytes(answer.into_body(), usize::MAX).await.unwrap();

    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
  }

  // Each message of a room by its number, with the columns the tests read.
  async fn messages(&self, room: i64) -> BTreeMap<i64, Value> {
    all(
      self.db(),
      r#"SELECT "message_id", CAST(to_jsonb(m) AS TEXT) AS "row" FROM "messages" m WHERE "chat_id" = $1"#,
      vec![room.into()],
    )
    .await
    .unwrap()
    .iter()
    .map(|row| {
      let held: String = row.try_get("", "row").unwrap();

      (row.try_get("", "message_id").unwrap(), serde_json::from_str(&held).unwrap())
    })
    .collect()
  }

  // Every row of every table but the moves' own, as text.
  async fn whole(&self) -> BTreeMap<String, Vec<String>> {
    let mut whole = BTreeMap::new();

    for table in tables(self.db()).await.unwrap() {
      let name = table.name;
      let rows = all(
        self.db(),
        &format!(r#"SELECT CAST(to_jsonb(t) AS TEXT) AS "row" FROM "{name}" t ORDER BY 1"#),
        vec![],
      )
      .await
      .unwrap();

      whole.insert(name, rows.iter().map(|row| row.try_get("", "row").unwrap()).collect());
    }

    whole
  }
}

// The two rooms as they stand live: what the old one heard from the road and kept on the record, and its past as the
// account read it into the new one.
async fn bench() -> Bench {
  let scratch = Scratch::new().await;
  let data = tempdir().unwrap();
  let chats = vec![Arc::new(StandInChat::new("road-a").holding(&[NEW, OTHER]))];
  let standing = standing_on(scratch.db(), DataRoot::new(data.path()), chats, deployment());
  let place: Arc<str> = scratch.address().into();

  standing.receiver.hold_place(place);
  standing.web.admin(ADMIN.to_owned());

  let root = DataRoot::new(data.path());
  let picture = root.images().join(OLD.to_string()).join("-990.jpg");

  std::fs::create_dir_all(picture.parent().unwrap()).unwrap();
  std::fs::write(&picture, b"a picture").unwrap();

  let sql = format!(
    r#"
    INSERT INTO messages (chat_id, message_id, sender_id, sender_name, sent_at, text, via, image_path, image_state) VALUES
      ({OLD}, -990, 55, 'Mina', 1000, 'hello', 'road-a', '{picture}', 'kept'),
      ({OLD}, -980, 55, 'Mina', 5000, 'only here', 'road-a', NULL, NULL);
    INSERT INTO messages (chat_id, message_id, sender_id, sender_name, sent_at, text, via, agent_name, voice, reply_to_message_id, round) VALUES
      ({OLD}, -1, {OWNER}, 'Agent A', 2000, 'said by the agent', 'record', 'agent-a', 'human-avatar', -990, 'round:{OLD}:1:1'),
      ({OLD}, -2, {OWNER}, 'Owner', 3000, 'typed in the console', 'record', NULL, NULL, NULL, NULL),
      ({OLD}, -3, {OWNER}, 'Owner', 4000, 'never carried', 'record', NULL, NULL, NULL, NULL);
    INSERT INTO messages (chat_id, message_id, sender_id, sender_name, sent_at, text, via, reader_account, reply_to_message_id) VALUES
      ({NEW}, 10, 55, 'Mina K', 1000, 'hello', 'road-a', {READER}, NULL),
      ({NEW}, 12, {OWNER}, 'Owner', 2001, 'Agent: said by the agent', 'road-a', {READER}, 10),
      ({NEW}, 13, {OWNER}, 'Owner', 3001, 'typed in the', 'road-a', {READER}, NULL),
      ({NEW}, 14, {OWNER}, 'Owner', 3002, 'console', 'road-a', {READER}, NULL),
      ({NEW}, 30, 55, 'Mina K', 9000, 'new here', 'road-a', {READER}, 14);
    INSERT INTO messages (chat_id, message_id, sender_id, sender_name, sent_at, text, via, forwarded_room, forwarded_message) VALUES
      ({OTHER}, 1, 55, 'Mina', 9500, 'passed on', 'road-a', {OLD}, -990);
    INSERT INTO room_deliveries (chat_id, message_id, provider, provider_message_id, delivered_at) VALUES
      ({OLD}, -1, 'road-a', -988, 2000), ({OLD}, -2, 'road-a', -987, 3000), ({OLD}, -2, 'road-a', -986, 3000),
      ({OLD}, -3, 'road-a', NULL, 4000);
    INSERT INTO answer_watches (agent, chat_id, person, asked, awaited, why, "then", made_at)
      VALUES ('agent-a', {OLD}, '55', 'which day', 'a day', 'to book', 'book it', 2600);
    INSERT INTO message_reactions (chat_id, message_id, by, emoji, at) VALUES ({OLD}, -1, '55', '👍', 2500);
    INSERT INTO chat_titles (chat_id, title) VALUES ({OLD}, 'Mina at work'), ({NEW}, 'Mina K');
    INSERT INTO added_rooms (chat_id, added_at) VALUES ({OLD}, 900);
    INSERT INTO brain_signals (id, event, chat_id, at) VALUES ('waiting', 'spoken', {OLD}, 2600);
    INSERT INTO denied_chats (chat_id) VALUES ({NEW});
    INSERT INTO allowed_chats (chat_id) VALUES ({OLD});
    INSERT INTO chat_reads (chat_id, last_read_message_id) VALUES ({OLD}, -980), ({NEW}, 30);
    INSERT INTO message_number_marks (chat_id, lowest, highest) VALUES ({OLD}, -1000, 5), ({NEW}, 1, 30);
    INSERT INTO room_situations (chat_id, text, updated_at, read_through)
      SELECT {OLD}, 'a note', 5000, rowid FROM messages WHERE chat_id = {OLD} AND message_id = -980;
    INSERT INTO bmo_session_rooms (session_id, chat_id) VALUES ('agent-a@{OLD}', {OLD}), ('agent-a', {OLD});
    INSERT INTO avatars (kind, subject_id, path, updated_at) VALUES ('room', {OLD}, NULL, 1), ('person', {OLD}, NULL, 1);
    INSERT INTO settings (key, value) VALUES
      ('agent-a_transcript:{OLD}', 'tail'), ('agent-a_generation:agent-a@{OLD}', '1'),
      ('agent-a_active_route', '{{"session":"agent-a@{OLD}"}}'),
      ('agent-a_names_asked', '["{OLD}"]'), ('console_pinned_rooms', '[{OTHER},{OLD},{NEW}]');
    "#,
    picture = picture.display(),
  );

  scratch.db().execute_unprepared(&sql).await.unwrap();

  Bench {
    scratch,
    data,
    standing,
  }
}

#[tokio::test]
async fn two_rooms_of_one_chat_become_one_and_an_undoing_puts_them_back() {
  let bench = bench().await;
  let before = bench.whole().await;

  bench.moves().await;

  let messages = bench.messages(NEW).await;
  let said = |number: i64, column: &str| messages[&number][column].clone();

  assert!(bench.messages(OLD).await.is_empty());
  // The two parts of the one typed line are it, and the line never carried keeps the number it has.
  assert_eq!(messages.keys().copied().collect::<Vec<_>>(), [-3, 10, 12, 13, 20, 30]);

  // What this side said stands as it was said, and what the road knows of it beside.
  assert_eq!(said(12, "text"), "said by the agent");
  assert_eq!(
    (said(12, "agent_name"), said(12, "voice"), said(12, "via")),
    (json!("agent-a"), json!("human-avatar"), json!("record"))
  );
  assert_eq!((said(12, "sent_at"), said(12, "reply_to_message_id")), (json!(2001), json!(10)));
  assert_eq!(said(12, "reader_account"), json!(READER));
  assert_eq!(said(13, "text"), "typed in the console");
  // The reply to its second part answers it.
  assert_eq!(said(30, "reply_to_message_id"), json!(13));
  assert_eq!((said(10, "sender_name"), said(20, "text")), (json!("Mina K"), json!("only here")));
  // A line only the old room heard is read through the account the new one is.
  assert_eq!(said(20, "reader_account"), json!(READER));

  // The picture stands in the new room's folder and the old folder nowhere a room is read.
  let root = DataRoot::new(bench.data.path());
  let picture = root.images().join(NEW.to_string()).join("-990.jpg");

  assert_eq!(said(10, "image_path"), json!(picture.to_string_lossy()));
  assert_eq!(std::fs::read(&picture).unwrap(), b"a picture");
  assert!(root.room_folders(OLD).is_empty());

  let after = bench.whole().await;
  let of = |table: &str| after[table].join("\n");

  for (table, rows) in &after {
    for row in rows {
      let held: Value = serde_json::from_str(row).unwrap();

      assert_ne!(held["chat_id"], json!(OLD), "{table} still names the old room: {row}");
    }
  }

  assert!(of("chat_titles").contains("Mina at work") && !of("chat_titles").contains("Mina K"));
  assert!(of("allowed_chats").contains(&NEW.to_string()) && after["denied_chats"].is_empty());
  assert!(of("added_rooms").contains(&NEW.to_string()));
  assert!(of("chat_reads").contains(r#""last_read_message_id": 30"#));
  assert!(of("message_reactions").contains(r#""message_id": 12"#));
  assert!(of("answer_watches").contains("which day"));
  assert!(of("messages").contains(&format!(r#""forwarded_room": {NEW}"#)));
  assert!(of("messages").contains(r#""forwarded_message": 10"#));
  assert!(of("room_situations").contains("a note"));
  assert!(of("bmo_session_rooms").contains(&format!(r#""agent-a@{NEW}""#)));
  assert!(!of("room_deliveries").contains(r#""provider_message_id": -"#));

  // A key or a value naming the room follows it; a person's number, the same one, stays theirs.
  let settings = of("settings");

  assert!(settings.contains(&format!("agent-a_transcript:{NEW}")));
  assert!(settings.contains(&format!("agent-a_generation:agent-a@{NEW}")));
  assert!(settings.contains(&format!(r#"\"agent-a@{NEW}\""#)));
  assert!(settings.contains(&format!(r#"[\"{OLD}\"]"#)));
  assert!(settings.contains(&format!("[{OTHER},{NEW}]")));
  assert!(of("avatars").contains(&format!(r#""subject_id": {OLD}"#)));

  // Told again, it changes nothing.
  bench.moves().await;
  assert_eq!(bench.whole().await, after);

  let (status, _) = bench.asked(Method::DELETE, &format!("/room-moves/{OLD}?by=5")).await;

  assert_eq!(status, StatusCode::FORBIDDEN);

  let (status, undone) = bench.asked(Method::DELETE, &format!("/room-moves/{OLD}?by={ADMIN}")).await;

  assert_eq!((status, undone["owed"].clone()), (StatusCode::OK, json!([])));
  assert_eq!(bench.whole().await, before);
  assert_eq!(root.room_folders(OLD).len(), 1);

  // A room put back is not moved by the next telling.
  bench.moves().await;
  assert_eq!(bench.whole().await, before);
}

// A live line is timed by its sound, so the one read last may be timed before a line read earlier.
#[tokio::test]
async fn the_read_position_of_a_live_line_written_later_is_the_later_of_the_two() {
  let bench = bench().await;
  let sql = format!(
    r#"
    INSERT INTO messages (chat_id, message_id, sender_id, sender_name, sent_at, text, via, live) VALUES
      ({OLD}, -970, 55, 'Mina', 6000, 'heard live', 'record', '{{}}');
    UPDATE chat_reads SET last_read_message_id = -970 WHERE chat_id = {OLD};
    "#
  );

  bench.scratch.db().execute_unprepared(&sql).await.unwrap();
  bench.moves().await;

  let read = all(
    bench.db(),
    r#"SELECT "m"."text" FROM "chat_reads" "r" JOIN "messages" "m"
         ON "m"."chat_id" = "r"."chat_id" AND "m"."message_id" = "r"."last_read_message_id"
       WHERE "r"."chat_id" = $1"#,
    vec![NEW.into()],
  )
  .await
  .unwrap();

  assert_eq!(read[0].try_get::<String>("", "text").unwrap(), "heard live");
}

#[tokio::test]
async fn the_old_number_leads_to_the_new_room_and_the_screens_and_the_units_are_told() {
  let bench = bench().await;

  bench.moves().await;

  let receiver = &bench.standing.receiver;
  let units = bench.standing.followers.told.lock().unwrap().clone();

  assert_eq!(units.iter().map(|(unit, _)| unit.as_str()).collect::<Vec<_>>(), ["unit-a", "unit-b"]);
  assert_eq!((units[0].1.from_room_id, units[0].1.to_room_id), (OLD, NEW));
  // The line whose number is the same in both is not named.
  assert_eq!(
    units[0].1.messages.iter().map(|one| (one.from, one.to)).collect::<Vec<_>>(),
    [(-990, 10), (-980, 20), (-2, 13), (-1, 12)]
  );
  assert_eq!(
    bench.standing.heard.events("room-moved"),
    [json!({ "type": "room-moved", "chatId": OLD, "toRoomId": NEW, "messageId": null })]
  );

  assert_eq!(led_to(receiver, OLD, -990).await.unwrap(), Some((NEW, 10)));
  assert_eq!(led(receiver, NEW).await.unwrap(), None);

  let (status, lead) = bench.asked(Method::GET, &format!("/room-moves/{OLD}?messageId=-1")).await;

  assert_eq!(
    (status, lead),
    (StatusCode::OK, json!({ "fromRoomId": OLD, "toRoomId": NEW, "messageId": 12 }))
  );

  let old = bench.asked(Method::GET, &format!("/rooms/{OLD}/messages?limit=50")).await;
  let new = bench.asked(Method::GET, &format!("/rooms/{NEW}/messages?limit=50")).await;

  assert_eq!(old, new);
  assert_eq!(new.0, StatusCode::OK);

  // A chat that stands under the old number again is its own.
  bench
    .db()
    .execute_unprepared(&format!("INSERT INTO chat_titles (chat_id, title) VALUES ({OLD}, 'the bot')"))
    .await
    .unwrap();
  assert_eq!(led(receiver, OLD).await.unwrap(), None);
}

#[tokio::test]
async fn a_move_stopped_or_refused_is_taken_up_again() {
  let bench = bench().await;
  let units = &bench.standing.followers;
  let one = async || bench.asked(Method::GET, "/room-moves").await.1["items"][0].clone();

  *units.elsewhere.lock().unwrap() = vec![HeldBy {
    unit: "unit-c".to_owned(),
    rows: 2,
  }];
  bench.moves().await;
  assert_eq!(one().await["stopped"], "unit-c holds 2 row(s) of it, which no move carries");
  assert_eq!(bench.messages(OLD).await.len(), 5);

  units.elsewhere.lock().unwrap().clear();
  *units.refusing.lock().unwrap() = vec!["unit-b".to_owned()];
  pass(&bench.standing.receiver).await;
  assert_eq!(
    (one().await["stopped"].clone(), one().await["owed"].clone()),
    (Value::Null, json!(["unit-b"]))
  );

  units.refusing.lock().unwrap().clear();
  pass(&bench.standing.receiver).await;
  assert_eq!(one().await["owed"], json!([]));
  assert_eq!(
    units.told.lock().unwrap().iter().map(|(unit, _)| unit.clone()).collect::<Vec<_>>(),
    ["unit-a", "unit-b"]
  );
}

#[tokio::test]
async fn a_room_that_holds_only_its_title_leads_to_a_private_room_left_as_it_is_and_one_that_holds_more_is_not_moved_there()
 {
  let bench = bench().await;
  let bare = -8_200_000_000_023;
  let sql =
    format!("INSERT INTO chat_titles (chat_id, title) VALUES ({bare}, 'The bot'), ({OWNER}, 'Owner');
     INSERT INTO settings (key, value) VALUES ('agent-a_transcript:{OTHER}', 'the room {bare} was spoken of')");
  let tell = async |from: i64| {
    let told = RoomMove {
      from_room_id: from,
      to_room_id: OWNER,
      numbers: vec![],
      ..told()
    };

    bench.standing.receiver.room_moved(told).await.unwrap();
    pass(&bench.standing.receiver).await;
  };

  bench.db().execute_unprepared(&sql).await.unwrap();

  let before = bench.whole().await;

  tell(bare).await;

  let after = bench.whole().await;

  assert!(
    !after["chat_titles"].join("").contains("The bot") && after["chat_titles"].join("").contains("Owner")
  );
  assert_eq!(after["messages"], before["messages"]);
  assert_eq!(
    bench.asked(Method::GET, &format!("/room-moves/{bare}")).await.1["toRoomId"],
    json!(OWNER)
  );

  undo(&bench.standing.receiver, bare).await.unwrap();
  assert_eq!(bench.whole().await, before);

  tell(OLD).await;

  let moves = bench.asked(Method::GET, "/room-moves").await.1;
  let kept = moves["items"]
    .as_array()
    .unwrap()
    .iter()
    .find(|one| one["fromRoomId"] == json!(OLD))
    .unwrap();

  assert_eq!(
    kept["stopped"],
    "it holds more than its title, and a private room takes in no other room's"
  );
  assert_eq!(bench.whole().await, before);
}

#[tokio::test]
async fn a_room_held_under_no_number_and_the_owner_s_own_are_not_moved() {
  let bench = bench().await;

  for from in [4_004, OWNER] {
    let told = RoomMove {
      from_room_id: from,
      ..told()
    };

    bench.standing.receiver.room_moved(told).await.unwrap();
  }

  assert_eq!(bench.asked(Method::GET, "/room-moves").await.1["items"], json!([]));
}

// A key a kind of setting declares names its room in its own place; one that only ends in a person's number does not.
#[test]
fn a_setting_s_key_follows_its_room_alone() {
  assert_eq!(key_moved("people_digest_since:7", 7, 9), None);
  assert_eq!(key_moved("a_transcript:7", 7, 9).as_deref(), Some("a_transcript:9"));
  assert_eq!(key_moved("a_transcript:17", 7, 9), None);
  assert_eq!(key_moved("a_cache:a@7", 7, 9).as_deref(), Some("a_cache:a@9"));
}

/// Every column that names a message, a session or a file of a room, or that a kept message holds, is accounted for by
/// the move: a new one is declared beside the others or found here.
#[tokio::test]
async fn every_column_the_move_must_know_is_declared() {
  // The columns whose name says one of them and which hold another thing: a room's number on the road or its
  // name among servers, the note a
  // message wore, a picture set's file and what is read of a setting.
  const APART: [(&str, &str); 13] = [
    ("federation_rooms", "room_id"),
    ("federation_events", "room_id"),
    ("federation_outbox", "room_id"),
    ("federation_epochs", "room_id"),
    ("federation_invites", "room_id"),
    ("federation_media", "room_id"),
    ("federation_messages", "room_id"),
    ("agent_avatar_sets", "path"),
    ("avatar_sets", "path"),
    ("reload_pending", "path"),
    ("provider_rooms", "room_id"),
    ("room_deliveries", "provider_message_id"),
    ("instruction_rounds", "loaded"),
  ];
  let scratch = Scratch::new().await;
  let tables = tables(scratch.db()).await.unwrap();
  let declared: Vec<(&str, &str)> = [MESSAGE_COLUMNS, PATH_COLUMNS, SESSION_COLUMNS]
    .concat()
    .into_iter()
    .chain(APART)
    .collect();

  for (table, column) in &declared {
    assert!(
      tables
        .iter()
        .any(|one| one.name == *table && one.columns.iter().any(|held| held == column)),
      "{table}.{column} is declared and does not stand"
    );
  }

  for table in &tables {
    let messages = table.name == "messages";

    for column in &table.columns {
      let held = (table.name.as_str(), column.as_str());
      let known = if messages {
        KEPT.contains(&held.1) || MERGED.iter().any(|(merged, _)| *merged == held.1)
      } else {
        let names =
          ["message", "session", "path", "room", "reply"].iter().any(|name| held.1.contains(name));

        !names || declared.contains(&held)
      };

      assert!(known, "{}.{}: say what a move makes of it (src/room_moves/rows.rs)", held.0, held.1);
    }
  }
}

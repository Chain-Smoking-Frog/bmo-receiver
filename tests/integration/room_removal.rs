//! A room's registration removed from the console (docs/receiver.md, 「Removing a room's registration」): a room
//! filled across the receiver's own record, its files and the units it reaches is shown with nothing written,
//! then taken whole as shown; every other room stands untouched; a caller other than the administrator, the
//! administrator in another account's room he does not govern, a web unit that cannot say who the caller is, the
//! infrastructure room the configuration names and the administrator's own private chat write nothing; a declared holder's answer is shown in the preview and the
//! removal; and a room that speaks again afterwards is a new registration with an empty record.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::{AnyConnection, Connection};
use tempfile::tempdir;

use bmo_receiver::data_root::DataRoot;
use bmo_receiver::events::Events;
use bmo_receiver::receiver::{Context, Deployment, Inbound, Room};
use bmo_receiver::roads::program_room;
use bmo_receiver::room_record::chat_tables;
use bmo_receiver::routes::routes;
use receiver_ports::holders::Holding;

use crate::integration::common::Scratch;
use crate::integration::common::queue::{
  Front, Kicked, TOKEN, added_room, get, keyed, led_by, put, remove,
};
use crate::integration::common::units::{
  AGENT, OWNERS_ACCOUNT, StandInChat, default_registration, deployment, standing_on,
};

// The administrator's account, which the write guard judges as any account.
pub(super) const ADMIN: &str = "90";
// An account that owns a supervisor the rooms name, and so leads them.
const LEADER: i64 = 81;
pub(super) const ROOM: i64 = -4_300;
pub(super) const OTHER: i64 = -4_301;
// The room the chat service says is the administrator's own private chat.
const OWNERS: i64 = -4_302;
// The board for the machines, as the deployment under this test names it.
const BOARD: i64 = -4_303;
// A setting naming a room that no declaration covers, which the removal lists and keeps.
const UNDECLARED: &str = "people_digest_since:bmo";

// A deployment of the test's own, naming the board.
fn stood_deployment(board: i64) -> Deployment {
  let mut given = deployment();

  given.infra_room = Some(board);
  given
}

/// The front standing as the receiver for an owner, on a data root of its own, reaching one chat service that
/// holds the rooms and names one of them the administrator's private chat, and hearing its news in a stream of
/// its own the test reads.
pub(super) async fn bench() -> (Scratch, Front, Events) {
  bench_on(vec![Arc::new(
    StandInChat::new("road-a").holding(&[ROOM, OTHER, OWNERS]).owners(OWNERS),
  )])
  .await
}

// The same front, reaching the chat services given.
async fn bench_on(chats: Vec<Arc<StandInChat>>) -> (Scratch, Front, Events) {
  let scratch = Scratch::new().await;
  let data = tempdir().unwrap();
  let news = Events::new();
  let mut standing = standing_on(scratch.db(), DataRoot::new(data.path()), chats, stood_deployment(BOARD));

  let place: Arc<str> = scratch.address().into();

  standing.receiver.hold_place(place);
  standing.web.admin(ADMIN.to_owned());
  // The supervisor holds no messenger account, so who governs a room is read off the rooms' records alone.
  let mut supervisor = default_registration();

  supervisor.row.insert("accounts".to_owned(), json!([]));
  standing.agency.registering(vec![supervisor]);
  standing.receiver = standing.receiver.with_news(Arc::new(news.clone()));

  let kicked = Arc::new(Kicked(Mutex::default()));

  standing.receiver.hold_pass(kicked.clone());

  (
    scratch,
    Front {
      routes: routes(standing.receiver.clone(), TOKEN),
      data,
      standing,
      kicked,
    },
    news,
  )
}

/// A room filled across the receiver's record, its files and the units it reaches: its rows, its title and read
/// position, its picture, what its runs wrote down, a setting naming it that no declaration covers, and the three
/// folders of its files.
pub(super) async fn fill(scratch: &Scratch, data: &std::path::Path, room: i64) {
  let picture = data.join("avatars").join(format!("room-{room}.jpg"));

  for (sql, values) in [
    (
      r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES ($1, 'a room')"#,
      vec![room.into()],
    ),
    (
      r#"INSERT INTO "provider_rooms" ("provider", "room_id", "chat_id", "title") VALUES ('road-a', $2, $1, 'a room')"#,
      vec![room.into(), format!("r{room}").into()],
    ),
    (
      r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2)"#,
      vec![room.into(), AGENT.into()],
    ),
    (
      r#"INSERT INTO "chat_reads" ("chat_id", "last_read_message_id") VALUES ($1, 1)"#,
      vec![room.into()],
    ),
    (r#"INSERT INTO "photo_chats" ("chat_id", "look") VALUES ($1, 1)"#, vec![room.into()]),
    (
      r#"INSERT INTO "unlisted_rooms" ("chat_id", "set_at") VALUES ($1, 1)"#,
      vec![room.into()],
    ),
    (
      r#"INSERT INTO "random_draw_rooms" ("chat_id", "next_seed", "next_commitment") VALUES ($1, 's', 'c')"#,
      vec![room.into()],
    ),
    (
      r#"INSERT INTO "collected_items" ("chat_id", "message_id", "sender_name", "kind", "source", "collected_at")
         VALUES ($1, 1, 'tester', 'document', 'a road', 1)"#,
      vec![room.into()],
    ),
    (
      r#"INSERT INTO "instructions" ("chat_id", "agent", "text", "created_at") VALUES ($1, $2, 'say less', 1)"#,
      vec![room.into(), AGENT.into()],
    ),
    (
      r#"INSERT INTO "avatars" ("kind", "subject_id", "photo_id", "path", "updated_at") VALUES ('room', $1, 'p', $2, 1)"#,
      vec![room.into(), picture.display().to_string().into()],
    ),
    (
      r#"INSERT INTO "run_records" ("run", "kind", "text", "at") VALUES ($1, 'note', 'chat', 1)"#,
      vec![format!("chat:{room}:1:1").into()],
    ),
    (
      r#"INSERT INTO "settings" ("key", "value") VALUES ($1, '1')"#,
      vec![format!("{UNDECLARED}:{room}").into()],
    ),
  ] {
    scratch.run(sql, values).await;
  }

  scratch.message(room, 1, 7).await;
  scratch.message(room, 2, 8).await;
  scratch
    .run(
      r#"INSERT INTO "message_metadata" ("chat_id", "message_id", "metadata") VALUES ($1, 1, '{"kept":true}')"#,
      vec![room.into()],
    )
    .await;

  for folder in ["collected", "images", "outbox"] {
    let at = data.join(folder).join(room.to_string());

    std::fs::create_dir_all(&at).unwrap();
    std::fs::write(at.join("file.txt"), "a file").unwrap();
  }

  std::fs::create_dir_all(picture.parent().unwrap()).unwrap();
  std::fs::write(&picture, "png").unwrap();
}

/// How many rows naming a room each table the database says holds rooms keeps.
pub(super) async fn rows_of(scratch: &Scratch, room: i64) -> BTreeMap<String, i64> {
  sqlx::any::install_default_drivers();

  let mut archive = AnyConnection::connect(&scratch.address()).await.unwrap();
  let tables = chat_tables(&mut archive).await.unwrap();

  archive.close().await.unwrap();

  let mut counted: BTreeMap<String, i64> = BTreeMap::new();

  for table in tables {
    let rows = scratch
      .count(&format!(r#"SELECT count(*) FROM "{table}" WHERE "chat_id" = $1"#), vec![room.into()])
      .await;

    counted.insert(table, rows);
  }

  counted
}

// How many rows of one table a side of the confirmation counts.
fn shown_rows(list: &[Value], table: &str) -> i64 {
  list
    .iter()
    .filter(|counted| counted["table"] == table)
    .map(|counted| counted["rows"].as_i64().unwrap_or_default())
    .sum::<i64>()
}

#[tokio::test]
async fn a_room_is_shown_then_taken_whole_as_shown_and_every_other_room_left_standing() {
  let (scratch, front, news) = bench().await;
  let data = front.data.path().to_path_buf();

  fill(&scratch, &data, ROOM).await;
  fill(&scratch, &data, OTHER).await;
  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value") VALUES ('console_pinned_rooms', $1)"#,
      vec![format!("[{OTHER},{ROOM}]").into()],
    )
    .await;

  let other_before = rows_of(&scratch, OTHER).await;
  let before = rows_of(&scratch, ROOM).await;

  let (status, shown) = remove(&front, &format!("/rooms/{ROOM}?by={ADMIN}&dryRun=true")).await;

  assert_eq!(status, StatusCode::OK, "{shown}");
  assert!(shown["refused"].is_null(), "{shown}");
  assert_eq!(rows_of(&scratch, ROOM).await, before, "the preview writes nothing");

  let goes = shown["goes"].as_array().unwrap().clone();

  assert_eq!(shown_rows(&goes, "messages"), 2);
  assert_eq!(shown_rows(&goes, "chat_titles"), 1);
  assert_eq!(shown_rows(&goes, "message_metadata"), 1);
  assert_eq!(shown_rows(&goes, "avatars"), 1);
  assert_eq!(shown_rows(&goes, "run_records"), 1);
  assert_eq!(
    shown_rows(&goes, "unlisted_rooms"),
    1,
    "a room left off the list is swept by its chat_id"
  );
  assert!(shown["stays"].as_array().unwrap().is_empty());
  assert_eq!(shown["pictures"].as_array().unwrap().len(), 1);
  assert_eq!(shown["folders"].as_array().unwrap().len(), 3);
  assert!(shown["settings"]["taken"].as_array().unwrap().is_empty());
  assert_eq!(shown["settings"]["undeclared"].as_array().unwrap().len(), 1);
  assert_eq!(shown["settings"]["trimmed"], json!(["console_pinned_rooms"]));
  assert!(shown["warns"].as_array().unwrap().is_empty());
  assert!(
    shown.get("warnings").is_none(),
    "the warnings stand under `warned`, as docs/api.md names them"
  );
  let mut warned = shown["warned"].as_array().unwrap().clone();
  warned.sort_by_key(|warning| warning["code"].as_str().unwrap_or_default().to_owned());
  assert_eq!(
    json!(warned),
    json!([{ "code": "answerers", "names": [AGENT] }, { "code": "road", "road": "road-a" }]),
    "each warning is its code and fields, a road by its key, in no promised order: {shown}"
  );
  assert_eq!(shown["units"]["agency"]["gone"]["sessions"], 1);
  assert_eq!(
    shown["units"].as_object().unwrap().keys().collect::<Vec<_>>(),
    ["agency"],
    "only the agency is asked"
  );

  let (status, taken) = remove(&front, &format!("/rooms/{ROOM}?by={ADMIN}")).await;

  assert_eq!(status, StatusCode::OK, "{taken}");
  assert_eq!(taken["taken"], shown["goes"], "what the preview counted is what the removal took");
  assert_eq!(taken["cleared"], shown["stays"]);
  assert!(taken["couldNot"].as_array().unwrap().is_empty());
  assert_eq!(taken["pictures"].as_array().unwrap().len(), 1);
  assert_eq!(taken["folders"].as_array().unwrap().len(), 3);
  assert!(taken["holders"].as_array().unwrap().is_empty());

  for (table, rows) in rows_of(&scratch, ROOM).await {
    assert_eq!(rows, 0, "{table} after the removal");
  }

  assert_eq!(
    scratch
      .count(
        r#"SELECT count(*) FROM "settings" WHERE "key" = $1"#,
        vec![format!("{UNDECLARED}:{ROOM}").into()]
      )
      .await,
    1
  );
  assert_eq!(
    scratch
      .texts(r#"SELECT "value" FROM "settings" WHERE "key" = 'console_pinned_rooms'"#)
      .await,
    [format!("[{OTHER}]")],
    "the room is taken out of the pinned order and the rest of it stands",
  );
  assert_eq!(
    scratch
      .count(
        r#"SELECT count(*) FROM "avatars" WHERE "kind" = 'room' AND "subject_id" = $1"#,
        vec![ROOM.into()]
      )
      .await,
    0
  );
  assert_eq!(
    scratch
      .count(
        r#"SELECT count(*) FROM "run_records" WHERE "run" = $1"#,
        vec![format!("chat:{ROOM}:1:1").into()]
      )
      .await,
    0
  );

  for folder in ["collected", "images", "outbox"] {
    assert!(!data.join(folder).join(ROOM.to_string()).exists(), "{folder}");
    assert!(data.join(folder).join(OTHER.to_string()).exists(), "{folder}");
  }

  assert!(!data.join("avatars").join(format!("room-{ROOM}.jpg")).exists());
  assert!(data.join("avatars").join(format!("room-{OTHER}.jpg")).exists());

  assert_eq!(rows_of(&scratch, OTHER).await, other_before);
  assert!(
    news
      .held()
      .iter()
      .any(|event| event["type"] == "room-removed" && event["chatId"] == ROOM)
  );

  assert_eq!(front.standing.agency.forgotten.lock().unwrap().clone(), [(ROOM, true), (ROOM, false)]);
}

#[tokio::test]
async fn a_declared_holder_is_asked_at_its_address_and_its_holdings_are_shown() {
  let (scratch, front, _news) = bench().await;
  let address = "http://127.0.0.1:9";
  let held = vec![Holding {
    code: "room_records".to_owned(),
    count: 6,
  }];

  fill(&scratch, front.data.path(), ROOM).await;
  front.standing.holders.holds(address, held.clone());
  assert_eq!(
    put(&front, "/room-holders/unit-a", json!({ "address": address, "holdings": [] }))
      .await
      .0,
    StatusCode::NO_CONTENT
  );

  let answered = json!([{ "unit": "unit-a", "holdings": held, "failure": null }]);
  let (_, shown) = remove(&front, &format!("/rooms/{ROOM}?by={ADMIN}&dryRun=true")).await;
  let (_, taken) = remove(&front, &format!("/rooms/{ROOM}?by={ADMIN}")).await;

  assert_eq!(shown["warns"], answered, "{shown}");
  assert_eq!(taken["holders"], answered, "{taken}");
  assert_eq!(
    front.standing.holders.asked.lock().unwrap().clone(),
    [(address.to_owned(), ROOM), (address.to_owned(), ROOM)]
  );
}

#[tokio::test]
async fn anyone_but_the_administrator_is_refused_and_nothing_is_written() {
  let (scratch, front, _news) = bench().await;
  let data = front.data.path().to_path_buf();

  fill(&scratch, &data, ROOM).await;

  let before = rows_of(&scratch, ROOM).await;

  for by in ["7", ""] {
    assert_eq!(
      remove(&front, &format!("/rooms/{ROOM}?by={by}&dryRun=true")).await.0,
      StatusCode::FORBIDDEN
    );
    assert_eq!(remove(&front, &format!("/rooms/{ROOM}?by={by}")).await.0, StatusCode::FORBIDDEN);
  }

  assert_eq!(
    remove(&front, &format!("/rooms/not-a-room?by={ADMIN}&dryRun=true")).await.0,
    StatusCode::BAD_REQUEST
  );
  assert_eq!(rows_of(&scratch, ROOM).await, before, "a refusal writes nothing");
  assert!(data.join("collected").join(ROOM.to_string()).exists());
  assert_eq!(remove(&front, &format!("/rooms/{ROOM}?by={ADMIN}&dryRun=true")).await.0, StatusCode::OK);
}

#[tokio::test]
async fn the_administrator_removes_another_accounts_room_only_where_he_heads_its_leaders_unit() {
  let (scratch, front, _news) = bench().await;
  let data = front.data.path().to_path_buf();

  fill(&scratch, &data, ROOM).await;
  led_by(&front, ROOM, LEADER).await;

  let before = rows_of(&scratch, ROOM).await;

  // Another account's room is not the administrator's, shown or taken, and nothing is written.
  for dry_run in ["&dryRun=true", ""] {
    let (status, refused) = remove(&front, &format!("/rooms/{ROOM}?by={ADMIN}{dry_run}")).await;

    assert_eq!(
      (status, refused["code"].as_str()),
      (StatusCode::FORBIDDEN, Some("not-room-leader")),
      "{refused}"
    );
  }

  assert_eq!(rows_of(&scratch, ROOM).await, before, "a refusal writes nothing");

  // Heading the leader's unit, he governs the room and removes it, its owners going with its registration.
  front.standing.web.heads.lock().unwrap().insert((ADMIN.to_owned(), LEADER.to_string()));

  let owner = bmo_receiver::relations::tuple(
    bmo_receiver::relations::user(LEADER),
    bmo_receiver::relations::OWNER,
    bmo_receiver::relations::room(ROOM),
  );

  assert_eq!(remove(&front, &format!("/rooms/{ROOM}?by={ADMIN}&dryRun=true")).await.0, StatusCode::OK);
  assert!(
    front.standing.web.relations.lock().unwrap().contains(&owner),
    "the leader is written the room's owner"
  );

  let (status, taken) = remove(&front, &format!("/rooms/{ROOM}?by={ADMIN}")).await;

  assert_eq!(status, StatusCode::OK, "{taken}");
  assert!(
    !front.standing.web.relations.lock().unwrap().contains(&owner),
    "the room's owners are let go"
  );
}

#[tokio::test]
async fn a_removal_the_web_unit_cannot_judge_is_refused_as_a_call_that_did_not_reach_and_takes_nothing() {
  let (scratch, front, _news) = bench().await;
  let data = front.data.path().to_path_buf();

  fill(&scratch, &data, ROOM).await;

  let before = rows_of(&scratch, ROOM).await;

  front.standing.web.going_down();

  let (status, refused) = remove(&front, &format!("/rooms/{ROOM}?by={ADMIN}")).await;

  assert_eq!(
    (status, refused["code"].as_str()),
    (StatusCode::BAD_GATEWAY, Some("upstream-failed")),
    "{refused}"
  );
  assert_eq!(rows_of(&scratch, ROOM).await, before, "a refusal writes nothing");
}

#[tokio::test]
async fn the_board_for_the_machines_is_refused_untouched() {
  let (scratch, front, _news) = bench().await;
  let data = front.data.path().to_path_buf();

  fill(&scratch, &data, BOARD).await;

  let (status, shown) = remove(&front, &format!("/rooms/{BOARD}?by={ADMIN}&dryRun=true")).await;

  assert_eq!(status, StatusCode::OK);
  assert_eq!(shown["refused"], "infrastructure", "{shown}");

  let before = rows_of(&scratch, BOARD).await;
  let (status, refused) = remove(&front, &format!("/rooms/{BOARD}?by={ADMIN}")).await;

  assert_eq!(status, StatusCode::CONFLICT, "{refused}");
  assert_eq!(refused["code"], shown["refused"]);
  assert_eq!(rows_of(&scratch, BOARD).await, before);
  assert!(data.join("collected").join(BOARD.to_string()).exists());
}

// "No messenger room is the administrator's in particular": his own private chat is removed like any room, its
// registration and its record alone, and the chat service is never asked to leave it.
#[tokio::test]
async fn the_administrators_own_private_chat_is_removed_like_any_room() {
  let (scratch, front, _news) = bench().await;
  let data = front.data.path().to_path_buf();

  front.standing.web.linking(front.standing.receiver.owner_id(), ADMIN.to_owned());
  fill(&scratch, &data, OWNERS).await;

  let (status, shown) = remove(&front, &format!("/rooms/{OWNERS}?by={ADMIN}&dryRun=true")).await;

  assert_eq!(status, StatusCode::OK);
  assert!(shown["refused"].is_null(), "{shown}");

  let (status, taken) = remove(&front, &format!("/rooms/{OWNERS}?by={ADMIN}")).await;

  assert_eq!(status, StatusCode::OK, "{taken}");
  assert_eq!(
    rows_of(&scratch, OWNERS).await.get("messages").copied(),
    Some(0),
    "the record of his chat goes with it"
  );
  assert!(!data.join("collected").join(OWNERS.to_string()).exists());

  // What concerns the administrator afterwards never takes the removed chat up again, though the service still
  // answers it as his one-to-one.
  front.standing.web.admin(ADMIN.to_owned());
  assert!(!front.standing.receiver.administrators_private_rooms().await.contains(&OWNERS));
  assert_eq!(
    scratch
      .count(r#"SELECT count(*) FROM "private_rooms" WHERE "chat_id" = $1"#, vec![OWNERS.into()])
      .await,
    0,
    "the removed chat is kept as nobody's private room"
  );

  // Read again for itself, as its own words or the console read it, the chat is kept anew and found as his.
  let receiver = &front.standing.receiver;

  bmo_receiver::accounts::privacy(receiver, OWNERS).await.unwrap();
  assert!(receiver.administrators_private_rooms().await.contains(&OWNERS));
  assert!(bmo_receiver::accounts::removed_rooms(scratch.db()).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_room_that_speaks_again_afterwards_is_a_new_registration_with_an_empty_record() {
  let (scratch, front, _news) = bench().await;
  let data = front.data.path().to_path_buf();

  fill(&scratch, &data, ROOM).await;

  let (status, taken) = remove(&front, &format!("/rooms/{ROOM}?by={ADMIN}")).await;

  assert_eq!(status, StatusCode::OK, "{taken}");

  let back = Inbound {
    chat_id: ROOM,
    message_id: 3,
    sender_id: Some(7),
    sender_name: "tester".into(),
    sent_at: 1_760_000_000,
    text: "back again".into(),
    image_path: None,
    image_state: None,
    transcript: None,
    voice_seconds: None,
    voice_state: None,
    reply_to_message_id: None,
    quoted_passage: None,
    via: "road-a".into(),
    mode: None,
    via_reader: None,
    agents_own: None,
    reader_account: None,
    album: None,
  };
  let context = Context {
    room_title: Some("a room again".into()),
    ..Context::default()
  };

  front
    .standing
    .receiver
    .message(
      &back,
      &context,
      Room {
        identity: Some(7),
        private_to: None,
        sealed: false,
      },
    )
    .await
    .unwrap();

  let after = rows_of(&scratch, ROOM).await;

  assert_eq!(after["messages"], 1);
  assert_eq!(after["chat_titles"], 1);

  for (table, rows) in after {
    match table.as_str() {
      // The new message is also one the brain has yet to be told of.
      "messages" | "chat_titles" | "brain_signals" => assert_eq!(rows, 1, "{table}"),
      _ => assert_eq!(rows, 0, "{table}"),
    }
  }
}

// The room put on the record road under a supervisor's own name, as the supervisor's addition stands it.
async fn stand_own_room(scratch: &Scratch, room: i64, name: &str) {
  for (sql, values) in [
    (
      r#"INSERT INTO "provider_users" ("provider", "user_id", "sender_id") VALUES ('record', $1, -91) ON CONFLICT DO NOTHING"#,
      vec![name.into()],
    ),
    (
      r#"UPDATE "provider_rooms" SET "provider" = 'record', "room_id" = $2 WHERE "chat_id" = $1"#,
      vec![room.into(), name.into()],
    ),
  ] {
    scratch.run(sql, values).await;
  }
}

#[tokio::test]
async fn a_supervisors_default_room_is_refused_untouched_until_the_supervisor_is_gone() {
  let (scratch, front, _news) = bench().await;
  let data = front.data.path().to_path_buf();

  fill(&scratch, &data, ROOM).await;
  stand_own_room(&scratch, ROOM, AGENT).await;

  let (status, shown) = remove(&front, &format!("/rooms/{ROOM}?by={ADMIN}&dryRun=true")).await;

  assert_eq!(status, StatusCode::OK, "{shown}");
  assert_eq!(shown["refused"], "own-room", "{shown}");

  let before = rows_of(&scratch, ROOM).await;
  let (status, refused) = remove(&front, &format!("/rooms/{ROOM}?by={ADMIN}")).await;

  assert_eq!(status, StatusCode::CONFLICT, "{refused}");
  assert_eq!(refused["code"], "own-room");
  assert_eq!(rows_of(&scratch, ROOM).await, before);
  assert!(data.join("collected").join(ROOM.to_string()).exists());

  front.standing.agency.registering(vec![]);

  let (status, taken) = remove(&front, &format!("/rooms/{ROOM}?by={ADMIN}")).await;

  assert_eq!(status, StatusCode::OK, "{taken}");
  assert_eq!(rows_of(&scratch, ROOM).await.values().sum::<i64>(), 0);
}

#[tokio::test]
async fn a_held_room_is_refused_to_the_administrator_and_removed_by_its_holder_alone() {
  let (scratch, front, _news) = bench().await;
  let data = front.data.path().to_path_buf();

  fill(&scratch, &data, ROOM).await;

  let holding = format!("/rooms/{ROOM}/holder");

  for body in [json!({ "holder": " " }), json!({}), json!({ "holder": "unit-a", "by": ADMIN })] {
    let (status, refused) = put(&front, &holding, body).await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
  }

  let (status, refused) =
    keyed(&front, ADMIN.parse().unwrap(), "PUT", &holding, Some(json!({ "holder": "unit-a" }))).await;

  assert_eq!(status, StatusCode::BAD_REQUEST, "no account holds a room: {refused}");

  let (status, held) = put(&front, &holding, json!({ "holder": "unit-a" })).await;

  assert_eq!((status, held), (StatusCode::OK, json!({ "holder": "unit-a" })));

  let before = rows_of(&scratch, ROOM).await;
  let (status, shown) = remove(&front, &format!("/rooms/{ROOM}?by={ADMIN}&dryRun=true")).await;

  assert_eq!(status, StatusCode::OK, "{shown}");
  assert_eq!(shown["refused"], "held-room", "{shown}");

  let (status, refused) = remove(&front, &format!("/rooms/{ROOM}?by={ADMIN}")).await;

  assert_eq!(status, StatusCode::CONFLICT, "{refused}");
  assert_eq!(refused["code"], "held-room");

  let (status, refused) = remove(&front, &format!("/rooms/{ROOM}?holder=unit-a&by={ADMIN}")).await;

  assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");

  let (status, refused) =
    keyed(&front, ADMIN.parse().unwrap(), "DELETE", &format!("/rooms/{ROOM}?holder=unit-a"), None).await;

  assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");

  let (status, refused) = remove(&front, &format!("/rooms/{ROOM}?holder=unit-b")).await;

  assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
  assert_eq!(rows_of(&scratch, ROOM).await, before, "every refusal writes nothing");

  let (status, taken) = remove(&front, &format!("/rooms/{ROOM}?holder=unit-a")).await;

  assert_eq!(status, StatusCode::OK, "{taken}");
  assert_eq!(rows_of(&scratch, ROOM).await.values().sum::<i64>(), 0);

  let (status, gone) = remove(&front, &format!("/rooms/{ROOM}?holder=unit-a")).await;

  assert_eq!(status, StatusCode::NOT_FOUND, "{gone}");
}

#[tokio::test]
async fn both_room_reads_name_the_unit_that_holds_a_room() {
  let (scratch, front, _news) = bench().await;
  let data = front.data.path().to_path_buf();
  let other = ROOM + 1;

  fill(&scratch, &data, ROOM).await;
  fill(&scratch, &data, other).await;

  assert_eq!(holders_read(&front, ROOM).await, [Value::Null, Value::Null]);
  assert_eq!(holders_read(&front, other).await, [Value::Null, Value::Null]);

  let (status, held) = put(&front, &format!("/rooms/{ROOM}/holder"), json!({ "holder": "unit-a" })).await;

  assert_eq!(status, StatusCode::OK, "{held}");
  assert_eq!(holders_read(&front, ROOM).await, [json!("unit-a"), json!("unit-a")]);
  assert_eq!(holders_read(&front, other).await, [Value::Null, Value::Null]);
}

// The `holder` of a room as its own read and the room list answer it.
async fn holders_read(front: &Front, room: i64) -> [Value; 2] {
  let (_, one) = get(front, &format!("/rooms/{room}")).await;
  let (_, list) = get(front, "/rooms").await;
  let line = list["items"].as_array().unwrap().iter().find(|line| line["id"] == room).unwrap();

  [one.get("holder"), line.get("holder")].map(|holder| holder.expect("the answer carries holder").clone())
}

#[tokio::test]
async fn a_holder_meets_every_refusal_but_its_own_hold() {
  let (scratch, front, _news) = bench().await;
  let data = front.data.path().to_path_buf();

  fill(&scratch, &data, ROOM).await;
  stand_own_room(&scratch, ROOM, AGENT).await;

  let (status, _) = put(&front, &format!("/rooms/{ROOM}/holder"), json!({ "holder": "unit-a" })).await;

  assert_eq!(status, StatusCode::OK);

  let (status, refused) = remove(&front, &format!("/rooms/{ROOM}?holder=unit-a")).await;

  assert_eq!(status, StatusCode::CONFLICT, "{refused}");
  assert_eq!(refused["code"], "own-room");
}

#[tokio::test]
async fn a_removal_is_not_begun_where_the_agency_cannot_say_whether_the_supervisor_stands() {
  let (scratch, front, _news) = bench().await;
  let data = front.data.path().to_path_buf();

  fill(&scratch, &data, ROOM).await;
  stand_own_room(&scratch, ROOM, AGENT).await;
  front.standing.agency.going_down();

  let before = rows_of(&scratch, ROOM).await;
  let (status, refused) = remove(&front, &format!("/rooms/{ROOM}?by={ADMIN}")).await;

  assert_ne!(status, StatusCode::OK, "{refused}");
  assert_eq!(rows_of(&scratch, ROOM).await, before);
}

// A road's answer for a room removed from the console titles nothing, so the room is listed as one that can be
// added again and `POST /rooms` adds it with 201.
#[tokio::test]
async fn a_removed_room_a_road_answers_for_afresh_is_not_titled_and_can_be_added_again() {
  use bmo_chat_client::{ChatCapability, ChatModeStanding, ChatVoice};

  let road = Arc::new(
    StandInChat::new("road-a")
      .holding(&[ROOM])
      .titling(ROOM, "Titled by the road")
      .canning(&[ChatCapability::RoomList]),
  );

  road.moding(ChatVoice::BotAccount, ChatModeStanding::Active);

  let (scratch, front, _news) = bench_on(vec![road]).await;
  let adding = json!({ "provider": "road-a", "roomId": ROOM });
  let titles = format!(r#"SELECT count(*) FROM "chat_titles" WHERE "chat_id" = {ROOM}"#);

  let (status, added) = added_room(&front, adding.clone()).await;

  assert_eq!(status, StatusCode::CREATED, "{added}");

  let (status, taken) = remove(&front, &format!("/rooms/{ROOM}?by={OWNERS_ACCOUNT}")).await;

  assert_eq!(status, StatusCode::OK, "{taken}");
  assert_eq!(scratch.count(&titles, vec![]).await, 0);

  let (status, answered) = get(&front, &format!("/rooms/{ROOM}/answerers")).await;

  assert_eq!(status, StatusCode::OK, "{answered}");
  assert_eq!(
    scratch.count(&titles, vec![]).await,
    0,
    "the road's answer left a title of a removed room"
  );

  let (status, page) = get(&front, "/providers/road-a/rooms").await;
  let shown = page["items"]
    .as_array()
    .unwrap()
    .iter()
    .find(|room| room["id"] == ROOM)
    .cloned()
    .unwrap();

  assert_eq!(status, StatusCode::OK, "{page}");
  assert_eq!((shown["held"].clone(), shown["added"].clone()), (json!(false), json!(false)), "{shown}");

  let (status, again) = added_room(&front, adding).await;

  assert_eq!(status, StatusCode::CREATED, "{again}");
}

#[tokio::test]
async fn removing_a_room_leaves_the_rooms_linked_to_its_program_standing_and_unlinked() {
  let (scratch, front, _news) = bench().await;

  fill(&scratch, front.data.path(), ROOM).await;
  fill(&scratch, front.data.path(), OTHER).await;
  assert!(program_room::set(scratch.db(), OTHER, ROOM, None, 1).await.unwrap());

  let (status, taken) = remove(&front, &format!("/rooms/{ROOM}?by={ADMIN}")).await;

  assert_eq!(status, StatusCode::OK, "{taken}");
  assert_eq!(program_room::link_of(scratch.db(), OTHER).await.unwrap(), None);
  assert_eq!(get(&front, &format!("/rooms/{OTHER}")).await.0, StatusCode::OK);
}

//! What a console account's message that did not go is kept with to be sent again (docs/receiver.md, 「A room's
//! chat providers」): whether it certainly did not go or may have, a copy of its files, and which of its sends
//! went, so sending it once more sends the rest alone.

use std::path::Path;
use std::sync::Arc;

use axum::{
  Router,
  body::{Body, to_bytes},
  extract::Request,
  http::StatusCode,
};
use bmo_chat_client::{ChatCapability, ChatSend, ChatSent, ChatVerb, FileBody, FileItem, MissedPicture};
use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};
use tower::ServiceExt;

use crate::integration::common::Scratch;
use crate::integration::common::queue::as_console;
use crate::integration::common::units::{
  ADDRESS, AGENT, OWNER, OWNERS_ACCOUNT, SENDER, StandInChat, Standing, registration, standing,
};
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::receiver::{handover, resends};
use bmo_receiver::roads::providers::{self, Carried, Delivery, Outcome, SaidBy};
use bmo_receiver::routes::routes;
use bmo_receiver::{Fault, now_ms};

const TOKEN: &str = "the-token";
const MEMBER: i64 = 77;
const ROOM: i64 = -100;
const ROWS: &str = r#"SELECT concat_ws(' ', "provider", "state", "unsure"::text, "tries"::text, "reason", "code")
  FROM "message_undelivered" ORDER BY "message_id" DESC, "provider""#;

struct Stood {
  data: TempDir,
  scratch: Scratch,
  standing: Standing,
  port: Router,
}

// A receiver reaching these roads, the room on all of them and the owner speaking in his own account on each.
async fn stood(roads: &[Arc<StandInChat>]) -> Stood {
  let data = tempdir().unwrap();
  let scratch = Scratch::new().await;
  let standing = standing(scratch.db(), DataRoot::new(data.path()), roads.to_vec());
  let mut agent = registration(AGENT, SENDER, [ADDRESS].to_vec(), None);

  agent.row.insert("role".to_owned(), json!("chat"));
  standing.agency.registering([agent].to_vec());

  for road in roads {
    standing.owner_speaking_on(road).await;
  }

  scratch
    .run(r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES (-100, 'Alpha Room')"#, vec![])
    .await;

  let listed: Vec<String> = roads.iter().map(|road| road.key.clone()).collect();

  providers::choose(scratch.db(), ROOM, &listed).await.unwrap();

  let port = routes(standing.receiver.clone(), as_console(TOKEN));

  Stood {
    data,
    scratch,
    standing,
    port,
  }
}

fn road(key: &str) -> StandInChat {
  StandInChat::new(key).holding(&[ROOM]).owners(OWNER).canning(&[
    ChatCapability::Photo,
    ChatCapability::Album,
    ChatCapability::Document,
  ])
}

async fn posted(port: &Router, path: &str, content_type: &str, body: String) {
  let request = Request::post(path)
    .header("authorization", format!("Bearer {TOKEN}"))
    .header("content-type", content_type)
    .body(Body::from(body))
    .unwrap();
  let status = port.clone().oneshot(request).await.unwrap().status();

  assert!(status.is_success(), "{status}");
}

async fn said(port: &Router, text: &str) {
  let body = json!({ "account": OWNERS_ACCOUNT, "name": "owner-a", "text": text });

  posted(port, "/rooms/-100/words", "application/json", body.to_string()).await;
}

async fn put(port: &Router, files: &[(&str, &str)]) {
  let fields = format!(
    "--own\r\ncontent-disposition: form-data; name=\"account\"\r\n\r\n{OWNERS_ACCOUNT}\r\n\
     --own\r\ncontent-disposition: form-data; name=\"name\"\r\n\r\nowner-a\r\n"
  );
  let parts: String = files
    .iter()
    .map(|(mime, name)| {
      format!(
        "--own\r\ncontent-type: {mime}\r\ncontent-disposition: form-data; name=\"file\"; \
         filename=\"{name}\"\r\n\r\n{name}\r\n"
      )
    })
    .collect();

  posted(
    port,
    "/rooms/-100/word-files",
    "multipart/form-data; boundary=own",
    format!("{fields}{parts}--own--\r\n"),
  )
  .await;
}

// The folders kept to send files again, each as the files it holds read back in order.
fn kept(data: &Path) -> Vec<Vec<String>> {
  let Ok(folders) = std::fs::read_dir(data.join("resends")) else { return vec![] };

  folders
    .map(|folder| {
      let folder = folder.unwrap().path();
      let count = std::fs::read_dir(&folder).unwrap().count();

      (0..count)
        .map(|at| std::fs::read_to_string(folder.join(at.to_string())).unwrap())
        .collect()
    })
    .collect()
}

#[tokio::test]
async fn words_that_did_not_go_wait_or_are_held_by_whether_they_may_have_gone() {
  let chat = Arc::new(road("road-a"));
  let stood = stood(std::slice::from_ref(&chat)).await;

  said(&stood.port, "went").await;
  assert!(stood.scratch.texts(ROWS).await.is_empty(), "what went keeps no row");

  chat.cutting_sends(1);
  said(&stood.port, "cut").await;
  chat.unready_for(&[ChatVerb::Text]);
  said(&stood.port, "not ready").await;
  chat.unready_for(&[]);

  let offered = chat.sent().len();

  said(&stood.port, "behind").await;

  assert_eq!(chat.sent().len(), offered, "a message behind a waiting one is not tried ahead of it");
  assert_eq!(
    stood.scratch.texts(ROWS).await,
    [
      "road-a held true 1 refused unreached",
      "road-a waiting false 1 refused not-ready",
      "road-a waiting false 0 refused unreached",
    ]
  );
}

#[tokio::test]
async fn a_connection_nothing_answered_waits_and_a_silent_declaration_is_no_missing_voice() {
  let chat = Arc::new(road("road-a"));
  let refused = stood(std::slice::from_ref(&chat)).await;

  chat.failing_sends(1);
  said(&refused.port, "refused connection").await;
  assert_eq!(refused.scratch.texts(ROWS).await, ["road-a waiting false 1 refused unreached"]);

  let silent = Arc::new(road("road-a").down());
  let down = stood(std::slice::from_ref(&silent)).await;

  said(&down.port, "to a service that is down").await;
  assert_eq!(down.scratch.texts(ROWS).await, ["road-a waiting false 1 refused unreached"]);
}

#[tokio::test]
async fn each_messenger_keeps_its_own_copy_of_the_files_until_it_has_them() {
  let going = Arc::new(road("road-a"));
  let unready = Arc::new(road("road-b"));
  let stood = stood(&[going.clone(), unready.clone()]).await;

  unready.unready_for(&[ChatVerb::Document]);
  put(&stood.port, &[("application/pdf", "paper.pdf")]).await;

  assert_eq!(stood.scratch.texts(ROWS).await, ["road-b waiting false 1 refused not-ready"]);
  assert_eq!(kept(stood.data.path()), [["paper.pdf"]]);
  assert!(
    going
      .streamed
      .lock()
      .unwrap()
      .iter()
      .all(|path| path.starts_with(stood.data.path().join("resends"))),
    "the kept copy is what goes"
  );
}

#[tokio::test]
async fn sending_a_message_again_sends_only_the_part_that_did_not_go() {
  let chat = Arc::new(road("road-a"));
  let stood = stood(std::slice::from_ref(&chat)).await;
  let files = [("image/jpeg", "one.jpg"), ("application/pdf", "paper.pdf")];

  chat.unready_for(&[ChatVerb::Document]);
  put(&stood.port, &files).await;
  chat.unready_for(&[]);

  let first = chat.sent();
  let message_id = stood.scratch.count(r#"SELECT "message_id" FROM "message_undelivered""#, vec![]).await;
  let again = Delivery {
    chat_id: ROOM,
    message_id,
    reply_to: None,
    said_by: SaidBy::Account {
      account: OWNERS_ACCOUNT,
      name: "owner-a".to_owned(),
    },
    standing: vec!["record".to_owned()],
    barred: vec![],
    carried: Carried::Files {
      files: files
        .iter()
        .map(|(mime, name)| FileItem {
          name: (*name).to_owned(),
          mime: (*mime).to_owned(),
          bytes: FileBody::Inline(name.as_bytes().to_vec()),
        })
        .collect(),
      caption: String::new(),
    },
    prefix: None,
    quoted_passage: None,
  };
  let roads = stood.standing.receiver.roads();
  let took = providers::carry_to(stood.scratch.db(), roads, &again, "road-a", false).await;
  let sent = chat.sent();
  let [one] = &sent[first.len()..] else {
    panic!("one send goes again: {:?}", &sent[first.len()..]);
  };

  assert_eq!(took.outcome(), Outcome::Taken);
  assert!(matches!(&one.send, ChatSend::Document { file_name, .. } if file_name == "paper.pdf"));

  // A send whose row went while it was being made ready, the message deleted, carries nothing.
  stood.scratch.run(r#"DELETE FROM "message_undelivered""#, vec![]).await;
  stood.scratch.run(r#"DELETE FROM "room_deliveries""#, vec![]).await;
  providers::carry_to(stood.scratch.db(), roads, &again, "road-a", true).await;

  assert_eq!(chat.sent().len(), sent.len());
}

#[tokio::test]
async fn a_message_taken_without_some_of_its_files_is_told_and_keeps_nothing_to_send() {
  let chat = Arc::new(road("road-a"));
  let stood = stood(std::slice::from_ref(&chat)).await;

  *chat.answer.lock().unwrap() = Some(ChatSent {
    message_id: Some(1),
    missed: vec![MissedPicture {
      address: "paper.pdf".to_owned(),
      reason: bmo_chat_client::MissedPictureReason::Unfetched,
    }],
  });
  put(&stood.port, &[("application/pdf", "paper.pdf")]).await;

  assert_eq!(stood.scratch.texts(ROWS).await, ["road-a held false 1 refused partly"]);
  assert_eq!(
    stood
      .scratch
      .count(r#"SELECT COUNT(*) FROM "message_undelivered" WHERE "carried" IS NOT NULL"#, vec![])
      .await,
    0
  );
  assert_eq!(kept(stood.data.path()), Vec::<Vec<String>>::new());
}

#[tokio::test]
async fn a_reader_is_told_nothing_of_a_message_still_on_its_first_try() {
  let chat = Arc::new(road("road-a"));
  let stood = stood(std::slice::from_ref(&chat)).await;

  stood
    .scratch
    .run(
      r#"INSERT INTO "message_undelivered" ("chat_id", "message_id", "provider", "reason", "state", "at")
         VALUES (-100, 1, 'road-a', 'pending', 'sending', 0)"#,
      vec![],
    )
    .await;

  let told: Vec<Value> =
    bmo_receiver::receiver::reads::undelivered(stood.scratch.db(), ROOM, 1).await.unwrap();

  assert!(told.is_empty(), "{told:?}");
}

// A request as the console relay sends it, naming the signed-in caller.
async fn asked(port: &Router, method: &str, path: &str, caller: i64, body: Value) -> (StatusCode, Value) {
  let request = Request::builder()
    .method(method)
    .uri(path)
    .header("authorization", format!("Bearer {TOKEN}"))
    .header("owner-key", caller.to_string())
    .header("owner-role", "member")
    .header("content-type", "application/json")
    .body(if body.is_null() { Body::empty() } else { Body::from(body.to_string()) })
    .unwrap();
  let answer = port.clone().oneshot(request).await.unwrap();
  let status = answer.status();
  let written = to_bytes(answer.into_body(), usize::MAX).await.unwrap();

  (status, serde_json::from_slice(&written).unwrap_or(Value::Null))
}

// A pass as of a while from now, past every wait these tries set.
async fn passed(stood: &Stood) -> Result<(), Fault> {
  resends::pass(&stood.standing.receiver, now_ms() + 60_000).await
}

fn words(send: &ChatSend) -> &str {
  match send {
    ChatSend::Text { text, .. } => text,
    other => panic!("not words: {other:?}"),
  }
}

// The message said last, and its caller linked as the one who said it.
async fn spoken(stood: &Stood) -> i64 {
  let sender = stood
    .scratch
    .count(r#"SELECT "sender_id" FROM "messages" ORDER BY "rowid" DESC LIMIT 1"#, vec![])
    .await;

  stood.standing.web.linking(sender, OWNERS_ACCOUNT.to_string());

  stood
    .scratch
    .count(r#"SELECT "message_id" FROM "messages" ORDER BY "rowid" DESC LIMIT 1"#, vec![])
    .await
}

#[tokio::test]
async fn what_did_not_go_is_sent_again_in_order_under_the_same_tag_and_what_may_have_gone_is_not() {
  let chat = Arc::new(road("road-a"));
  let stood = stood(std::slice::from_ref(&chat)).await;

  chat.cutting_sends(1);
  said(&stood.port, "cut").await;
  chat.unready_for(&[ChatVerb::Text]);
  said(&stood.port, "first").await;
  chat.unready_for(&[]);
  said(&stood.port, "second").await;

  let tried = chat.sent();
  let woken = stood.standing.waking.woken().len();

  resends::pass(&stood.standing.receiver, now_ms()).await.unwrap();
  assert_eq!(
    chat.sent().len(),
    tried.len(),
    "what stands behind one not yet due does not go ahead of it"
  );

  passed(&stood).await.unwrap();

  let sent = chat.sent();
  let again = &sent[tried.len()..];

  assert_eq!(again.iter().map(|one| words(&one.send)).collect::<Vec<_>>(), ["first", "second"]);
  let tag = stood
    .scratch
    .count(r#"SELECT "id" FROM "room_deliveries" WHERE "message_id" = -2"#, vec![])
    .await;

  assert_eq!(again[0].tag, Some(tag.to_string()), "the tag it was first tried under");
  assert_eq!(stood.scratch.texts(ROWS).await, ["road-a held true 1 refused unreached"]);
  assert_eq!(stood.scratch.count(r#"SELECT COUNT(*) FROM "messages""#, vec![]).await, 3);
  assert_eq!(stood.standing.waking.woken().len(), woken, "a message sent again wakes nobody");
}

#[tokio::test]
async fn a_message_whose_tries_are_out_is_held() {
  let chat = Arc::new(road("road-a"));
  let stood = stood(std::slice::from_ref(&chat)).await;

  chat.unready_for(&[ChatVerb::Text]);
  said(&stood.port, "never ready").await;
  stood.scratch.run(r#"UPDATE "message_undelivered" SET "tries" = 11"#, vec![]).await;
  passed(&stood).await.unwrap();

  assert_eq!(stood.scratch.texts(ROWS).await, ["road-a held false 12 refused not-ready"]);
}

#[tokio::test]
async fn a_held_message_goes_once_however_often_its_writer_asks_and_nobody_else_may() {
  let chat = Arc::new(road("road-a"));
  let stood = stood(std::slice::from_ref(&chat)).await;

  chat.cutting_sends(1);
  said(&stood.port, "cut").await;

  let message = spoken(&stood).await;
  let path = format!("/rooms/{ROOM}/messages/{message}/resends");

  stood.standing.web.linking(MEMBER, "2".to_owned());

  let (status, refused) = asked(&stood.port, "POST", &path, 2, Value::Null).await;

  assert_eq!((status, refused["code"].as_str()), (StatusCode::FORBIDDEN, Some("message-forbidden")));

  let before = chat.sent().len();

  for _ in 0..2 {
    let (status, answer) = asked(&stood.port, "POST", &path, OWNERS_ACCOUNT, Value::Null).await;

    assert_eq!(status, StatusCode::OK, "{answer}");
  }

  stood.standing.receiver.sends().done().await;

  assert_eq!(chat.sent().len(), before + 1);
  assert!(stood.scratch.texts(ROWS).await.is_empty());
}

#[tokio::test]
async fn a_send_heard_back_under_its_tag_leaves_nothing_to_send_and_no_new_line() {
  let chat = Arc::new(road("road-a"));
  let stood = stood(std::slice::from_ref(&chat)).await;

  chat.cutting_sends(1);
  said(&stood.port, "cut").await;

  let tag = stood.scratch.count(r#"SELECT "id" FROM "room_deliveries""#, vec![]).await;
  let heard = json!({
    "origin": "live",
    "senderId": 55,
    "senderName": "tester",
    "sentAt": 1_760_000_000_000_i64,
    "text": "cut",
    "replyToMessageId": null,
    "via": "road-a",
    "album": null,
    "mode": "bot-account",
    "context": { "tag": tag.to_string() },
    "room": {},
  });
  let handovers = handover::routes(stood.standing.receiver.clone(), TOKEN);
  let (status, answer) =
    asked(&handovers, "PUT", &format!("/chat/rooms/{ROOM}/messages/555"), 0, heard).await;

  assert_eq!(status, StatusCode::OK, "{answer}");
  assert!(stood.scratch.texts(ROWS).await.is_empty());
  assert_eq!(stood.scratch.count(r#"SELECT COUNT(*) FROM "messages""#, vec![]).await, 1);
}

#[tokio::test]
async fn a_waiting_message_goes_as_edited_and_a_deleted_one_never() {
  let chat = Arc::new(road("road-a"));
  let stood = stood(std::slice::from_ref(&chat)).await;

  chat.unready_for(&[ChatVerb::Text, ChatVerb::Document]);
  said(&stood.port, "as written").await;

  let edited = spoken(&stood).await;

  put(&stood.port, &[("application/pdf", "paper.pdf")]).await;

  let deleted = spoken(&stood).await;
  let (status, answer) = asked(
    &stood.port,
    "PATCH",
    &format!("/rooms/{ROOM}/messages/{edited}"),
    OWNERS_ACCOUNT,
    json!({ "text": "as edited" }),
  )
  .await;

  assert_eq!((status, &answer["notCarried"]), (StatusCode::OK, &Value::Null), "{answer}");

  let (status, answer) = asked(
    &stood.port,
    "DELETE",
    &format!("/rooms/{ROOM}/messages/{deleted}"),
    OWNERS_ACCOUNT,
    Value::Null,
  )
  .await;

  assert_eq!((status, &answer["notCarried"]), (StatusCode::OK, &Value::Null), "{answer}");
  assert_eq!(kept(stood.data.path()), Vec::<Vec<String>>::new());

  let before = chat.sent().len();

  chat.unready_for(&[]);
  passed(&stood).await.unwrap();

  let sent = chat.sent();

  assert_eq!(sent[before..].iter().map(|one| words(&one.send)).collect::<Vec<_>>(), ["as edited"]);
}

#[tokio::test]
async fn what_a_stopped_service_left_under_way_is_held_where_it_may_have_gone_and_waits_where_it_did_not() {
  let chat = Arc::new(road("road-a"));
  let stood = stood(std::slice::from_ref(&chat)).await;
  let root = stood.data.path().join("resends");

  for folder in ["named", "stray"] {
    std::fs::create_dir_all(root.join(folder)).unwrap();
  }

  // Each on its first try: 3 cut off in a send, 2 answered nothing, 1 not sent at all.
  for message in [3, 2, 1] {
    stood
      .scratch
      .run(
        r#"INSERT INTO "message_undelivered" ("chat_id", "message_id", "provider", "reason", "state", "account",
             "carried", "kept_in", "at") VALUES (-100, $1, 'road-a', 'pending', 'sending', 1, '{}', 'named', 0)"#,
        vec![message.into()],
      )
      .await;
  }

  stood
    .scratch
    .run(
      r#"INSERT INTO "room_deliveries" ("chat_id", "message_id", "provider", "outcome", "delivered_at")
         VALUES (-100, 3, 'road-a', NULL, 0), (-100, 2, 'road-a', 'unsure', 0)"#,
      vec![],
    )
    .await;
  resends::recover(stood.scratch.db(), &DataRoot::new(stood.data.path())).await.unwrap();

  assert_eq!(
    stood.scratch.texts(ROWS).await,
    [
      "road-a held true 0 refused unreached",
      "road-a held true 0 refused unreached",
      "road-a waiting false 0 refused unreached",
    ]
  );
  assert!(root.join("named").exists() && !root.join("stray").exists());
}

#[tokio::test]
async fn files_of_which_a_part_went_are_not_renumbered_by_a_caption_written_since() {
  let chat = Arc::new(road("road-a"));
  let stood = stood(std::slice::from_ref(&chat)).await;

  chat.unready_for(&[ChatVerb::Album]);
  put(&stood.port, &[("application/pdf", "paper.pdf"), ("image/jpeg", "one.jpg")]).await;
  chat.unready_for(&[]);

  let message = spoken(&stood).await;
  let (status, answer) = asked(
    &stood.port,
    "PATCH",
    &format!("/rooms/{ROOM}/messages/{message}"),
    OWNERS_ACCOUNT,
    json!({ "text": "now with a caption" }),
  )
  .await;

  assert_eq!(status, StatusCode::OK, "{answer}");

  let before = chat.sent().len();

  passed(&stood).await.unwrap();

  let sent = chat.sent();

  assert!(
    matches!(&sent[before..], [one] if matches!(one.send, ChatSend::Album { .. })),
    "{sent:?}"
  );
  assert!(stood.scratch.texts(ROWS).await.is_empty());
}

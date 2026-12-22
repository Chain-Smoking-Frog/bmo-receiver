//! What a console account's message that did not go is kept with to be sent again (docs/receiver.md, 「A room's
//! chat providers」): whether it certainly did not go or may have, a copy of its files, and which of its sends
//! went, so sending it once more sends the rest alone.

use std::path::Path;
use std::sync::Arc;

use axum::{Router, body::Body, extract::Request};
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
use bmo_receiver::roads::providers::{self, Carried, Delivery, Outcome, SaidBy};
use bmo_receiver::routes::routes;

const TOKEN: &str = "the-token";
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
  let took =
    providers::carry_to(stood.scratch.db(), stood.standing.receiver.roads(), &again, "road-a").await;
  let sent = chat.sent();
  let [one] = &sent[first.len()..] else {
    panic!("one send goes again: {:?}", &sent[first.len()..]);
  };

  assert_eq!(took.outcome(), Outcome::Taken);
  assert!(matches!(&one.send, ChatSend::Document { file_name, .. } if file_name == "paper.pdf"));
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

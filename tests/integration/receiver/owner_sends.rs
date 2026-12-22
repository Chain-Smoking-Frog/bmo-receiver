//! What the owner's account says in the console, on the road every account says words on (docs/receiver.md,
//! 「Console rooms and accounts」): a line typed into any room kept under a console number, his own sender and the
//! name the console gives, handed to the room's session and carried to the room's chat service in the messenger
//! account he set, as anyone's words are, files put in with the words carried as the albums the road takes with the
//! caption on the first of them, words and files the room kept answered as kept and carried though the agency fails
//! after, a file of any size kept and carried whole where no provider of the room declares a limit and one past a
//! declared limit refused with it, a send asked of the receiver carried as its asker, and the owner's words taken
//! under the console relay's credential or a key holding them, never under the receiver's own token
//! (docs/receiver.md, 「Who may call the receiver」).

use std::path::Path;
use std::sync::Arc;

use axum::{
  Router,
  body::{Body, to_bytes},
  extract::Request,
  http::StatusCode,
};
use bmo_chat_client::{AlbumItem, ChatCapability, ChatMention, ChatSend, ChatVerb, ChatVoice, FileItem};
use serde_json::{Value, json};
use tempfile::tempdir;
use tower::ServiceExt;

use crate::integration::common::Scratch;
use crate::integration::common::queue::{RECEIVER_TOKEN, as_console};
use crate::integration::common::units::{
  ADDRESS, AGENT, OWNER, OWNERS_ACCOUNT, SENDER, StandInChat, Standing, Woken, registration, standing,
  woken,
};
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::routes::routes;
use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::roads::ROADS;

const TOKEN: &str = "the-token";
const ROOM: i64 = -100;

// A receiver over a scratch database, reaching one road that holds the room and the owner's chat.
async fn stood(rooms: &[i64]) -> (Scratch, Router, Arc<StandInChat>) {
  let (scratch, standing, road) = standing_over(rooms).await;

  (scratch, routes(standing.receiver.clone(), as_console(TOKEN)), road)
}

// What such a receiver stands on, for a test that sets more of it before the routes are made.
async fn standing_over(rooms: &[i64]) -> (Scratch, Standing, Arc<StandInChat>) {
  let data = tempdir().unwrap();

  standing_on(StandInChat::new("road-a").holding(rooms).owners(OWNER), data.path()).await
}

// What a road that serves a message's files declares of itself: the verbs a picture, an album of them, a sound or a
// document goes as. The receiver shapes what a message carries by that declaration and by nothing of its own.
const TAKES_FILES: &[ChatCapability] = &[
  ChatCapability::Photo,
  ChatCapability::Album,
  ChatCapability::Document,
  ChatCapability::Audio,
];

// A receiver over a scratch database and the data root `data`, reaching `road`.
async fn standing_on(road: StandInChat, data: &Path) -> (Scratch, Standing, Arc<StandInChat>) {
  let scratch = Scratch::new().await;
  let road = Arc::new(road);
  let standing = standing(scratch.db(), DataRoot::new(data), [road.clone()].to_vec());

  let mut agent = registration(AGENT, SENDER, [ADDRESS].to_vec(), None);

  agent.row.insert("role".to_owned(), serde_json::json!("chat"));
  standing.agency.registering([agent].to_vec());

  // The owner set his own messenger account on the road, so his words go out in it, as anyone's do who set one.
  standing.owner_speaking_on(&road).await;

  (scratch, standing, road)
}

fn post(path: &str, token: &str, body: String) -> Request {
  Request::post(path)
    .header("authorization", format!("Bearer {token}"))
    .body(Body::from(body))
    .unwrap()
}

// A form posted to a route, with the boundary the body is cut by.
fn posted(path: &str, token: &str, body: String) -> Request {
  Request::post(path)
    .header("authorization", format!("Bearer {token}"))
    .header("content-type", "multipart/form-data; boundary=own")
    .body(Body::from(body))
    .unwrap()
}

async fn form_asked(port: &Router, path: &str, body: String) -> (StatusCode, Value) {
  let answer = port.clone().oneshot(posted(path, TOKEN, body)).await.unwrap();
  let status = answer.status();
  let written = to_bytes(answer.into_body(), usize::MAX).await.unwrap();

  (status, serde_json::from_slice(&written).unwrap_or(Value::Null))
}

async fn read(port: &Router, path: &str) -> (StatusCode, Value) {
  let request = Request::get(path)
    .header("authorization", format!("Bearer {TOKEN}"))
    .body(Body::empty())
    .unwrap();
  let answer = port.clone().oneshot(request).await.unwrap();
  let status = answer.status();
  let written = to_bytes(answer.into_body(), usize::MAX).await.unwrap();

  (status, serde_json::from_slice(&written).unwrap_or(Value::Null))
}

async fn asked(port: &Router, path: &str, token: &str, body: String) -> (StatusCode, Value) {
  let answer = port.clone().oneshot(post(path, token, body)).await.unwrap();
  let status = answer.status();
  let written = to_bytes(answer.into_body(), usize::MAX).await.unwrap();

  (status, serde_json::from_slice(&written).unwrap_or(Value::Null))
}

// A JSON body posted to a route.
fn json_post(body: Value) -> String {
  body.to_string()
}

// A form body of the test's own: each field named, and each file with its type, its name and its bytes.
fn form(fields: &[(String, String)], files: &[(String, String, String)]) -> String {
  let parts = fields.iter().map(|(name, value)| format!("--own\r\ncontent-disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"))
    .chain(files.iter().map(|(mime, name, bytes)| format!("--own\r\ncontent-type: {mime}\r\ncontent-disposition: form-data; name=\"file\"; filename=\"{name}\"\r\n\r\n{bytes}\r\n")));

  parts.collect::<Vec<String>>().join("") + "--own--\r\n"
}

#[tokio::test]
async fn a_line_the_owner_typed_in_his_own_chat_is_kept_under_a_console_number_and_handed_to_his_session() {
  let (scratch, port, road) = stood(&[ROOM]).await;
  let (status, answer) = asked(
    &port,
    &format!("/rooms/{OWNER}/words"),
    TOKEN,
    json_post(json!({ "account": OWNERS_ACCOUNT, "name": "owner-a", "text": "  Later, please.  "})),
  )
  .await;

  assert_eq!(status, StatusCode::CREATED);
  assert!(answer["id"].is_i64(), "{answer:?}");
  assert_eq!(
    road
      .sent()
      .iter()
      .map(|held| (held.send.clone(), held.mode))
      .collect::<Vec<(ChatSend, Option<ChatVoice>)>>(),
    [(
      ChatSend::Text {
        text: "Later, please.".to_owned(),
        silent: false,
        fold: false,
        mentions: Vec::new(),
      },
      Some(ChatVoice::HumanReader)
    )],
    "his chat keeps the words, and the service that holds it is handed them in his own voice",
  );
  assert_eq!(
    scratch
      .texts(r#"SELECT "text" FROM "messages" WHERE "chat_id" = 42 AND "via" = 'record'"#)
      .await,
    ["Later, please.".to_owned()],
  );
  assert_eq!(
    scratch
      .texts(r#"SELECT "sender_name" FROM "messages" WHERE "chat_id" = 42 AND "via" = 'record'"#)
      .await,
    ["owner-a".to_owned()],
    "the owner's words stand under the name the console gives, never the agent's name",
  );
}

#[tokio::test]
async fn the_people_a_line_names_cross_to_the_room_service_as_spans_of_the_trimmed_words_in_utf16_units() {
  let (_scratch, port, road) = stood(&[ROOM]).await;
  let span =
    |offset: u32, length: u32, person: i64| json!({ "offset": offset, "length": length, "person": person });
  let (status, _) = asked(
    &port,
    &format!("/rooms/{OWNER}/words"),
    TOKEN,
    json_post(json!({
      "account": OWNERS_ACCOUNT,
      "name": "owner-a",
      "text": "  \u{1F600} Ada and Bo  ",
      // Ada after the picture, which counts as two units; one that starts in the trimmed blank, one past the end and one with no length.
      "mentions": [span(5, 3, 42), span(0, 4, 7), span(13, 2, 43), span(17, 9, 8), span(12, 0, 9)],
    })),
  )
  .await;

  assert_eq!(status, StatusCode::CREATED);
  assert_eq!(
    road.sent().iter().map(|held| held.send.clone()).collect::<Vec<ChatSend>>(),
    [ChatSend::Text {
      text: "\u{1F600} Ada and Bo".to_owned(),
      silent: false,
      fold: false,
      mentions: vec![
        ChatMention {
          offset: 3,
          length: 3,
          person: 42
        },
        ChatMention {
          offset: 11,
          length: 2,
          person: 43
        },
      ],
    }],
    "each name is carried at its own place in the words as they went out, and a span outside them is dropped",
  );
}

// A room with a road that declares `canning` and holds a message 7 for the words to answer.
async fn answering_on(canning: &[ChatCapability]) -> (Scratch, Router, Arc<StandInChat>) {
  let data = tempdir().unwrap();
  let (scratch, standing, road) =
    standing_on(StandInChat::new("road-a").holding(&[ROOM]).owners(OWNER).canning(canning), data.path())
      .await;

  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via")
         VALUES (-100, 7, 55, 'someone', 1000, 'the whole first message and then more', 'road-a')"#,
      vec![],
    )
    .await;

  (scratch, routes(standing.receiver.clone(), as_console(TOKEN)), road)
}

#[tokio::test]
async fn a_passage_the_words_quote_goes_to_a_road_that_declares_quote_as_its_quote_and_is_kept_on_the_row()
{
  let (scratch, port, road) = answering_on(&[ChatCapability::Quote]).await;
  let (status, answer) = asked(
    &port,
    &format!("/rooms/{ROOM}/words"),
    TOKEN,
    json_post(json!({
      "account": OWNERS_ACCOUNT,
      "name": "owner-a",
      "text": "about this\n\n> another part",
      "replyTo": 7,
      "quotedPassage": "then more",
    })),
  )
  .await;

  assert_eq!(status, StatusCode::CREATED, "{answer:?}");

  let sent = road.sent();

  assert_eq!(
    sent.iter().map(|held| held.send.clone()).collect::<Vec<ChatSend>>(),
    [ChatSend::Text {
      text: "about this\n\n> another part".to_owned(),
      silent: false,
      fold: false,
      mentions: Vec::new(),
    }],
    "the other quotes stand in the words as block quotes",
  );
  assert_eq!(
    (sent[0].reply_to_message_id, sent[0].quoted_passage.as_deref()),
    (Some(7), Some("then more")),
    "the road is handed the part of the message answered",
  );
  assert_eq!(
    scratch
      .texts(r#"SELECT "quoted_passage" FROM "messages" WHERE "chat_id" = -100 AND "via" = 'record' AND "message_id" <> 7"#)
      .await,
    ["then more".to_owned()],
    "the row keeps the passage, so the room reads a quote and not a reply to the whole",
  );
}

#[tokio::test]
async fn a_passage_the_road_cannot_quote_is_put_before_the_words_as_a_block_quote_and_the_mentions_move_with_it()
 {
  let (_scratch, port, road) = answering_on(&[]).await;
  let (status, answer) = asked(
    &port,
    &format!("/rooms/{ROOM}/words"),
    TOKEN,
    json_post(json!({
      "account": OWNERS_ACCOUNT,
      "name": "owner-a",
      "text": "Ada, see this",
      "replyTo": 7,
      "quotedPassage": "then more\n\n\u{1F600} and more",
      "mentions": [{ "offset": 0, "length": 3, "person": 42 }],
    })),
  )
  .await;

  assert_eq!(status, StatusCode::CREATED, "{answer:?}");

  let sent = road.sent();
  let before = "> then more\n>\n> \u{1F600} and more\n\n";

  assert_eq!(
    sent.iter().map(|held| held.send.clone()).collect::<Vec<ChatSend>>(),
    [ChatSend::Text {
      text: format!("{before}Ada, see this"),
      silent: false,
      fold: false,
      mentions: vec![ChatMention {
        offset: u32::try_from(before.encode_utf16().count()).unwrap(),
        length: 3,
        person: 42
      }],
    }],
  );
  assert_eq!(
    (sent[0].reply_to_message_id, sent[0].quoted_passage.clone()),
    (Some(7), None),
    "the answer stays an answer, and the passage is not handed on twice",
  );
}

#[tokio::test]
async fn a_passage_with_no_message_to_answer_is_refused_and_a_blank_one_is_none() {
  let (scratch, port, road) = answering_on(&[ChatCapability::Quote]).await;
  let path = format!("/rooms/{ROOM}/words");
  let (status, answer) = asked(
    &port,
    &path,
    TOKEN,
    json_post(json!({
      "account": OWNERS_ACCOUNT, "name": "owner-a", "text": "words", "quotedPassage": "a part",
    })),
  )
  .await;

  assert_eq!(
    (status, answer["code"].clone()),
    (StatusCode::BAD_REQUEST, json!("bad-request")),
    "{answer:?}"
  );
  assert!(road.sent().is_empty(), "nothing is carried for a refused line");

  let (status, _) = asked(
    &port,
    &path,
    TOKEN,
    json_post(json!({
      "account": OWNERS_ACCOUNT, "name": "owner-a", "text": "words", "replyTo": 7, "quotedPassage": "  ",
    })),
  )
  .await;

  assert_eq!(status, StatusCode::CREATED);
  assert_eq!(road.sent()[0].quoted_passage, None);
  assert_eq!(
    scratch
      .texts(r#"SELECT COALESCE("quoted_passage", 'none') FROM "messages" WHERE "chat_id" = -100 AND "via" = 'record' AND "message_id" <> 7"#)
      .await,
    ["none".to_owned()],
  );
}

#[tokio::test]
async fn the_owners_words_under_the_receivers_own_token_are_refused_and_the_console_relays_are_filed() {
  let (scratch, port, road) = stood(&[ROOM]).await;
  let words =
    json_post(json!({ "account": OWNERS_ACCOUNT, "name": "owner-a", "text": "Spoken as the owner." }));
  let path = format!("/rooms/{OWNER}/words");
  let kept = r#"SELECT "text" FROM "messages" WHERE "chat_id" = 42 AND "via" = 'record'"#;

  let (status, answer) = asked(&port, &path, RECEIVER_TOKEN, words.clone()).await;

  assert_eq!(
    (status, answer["code"].clone()),
    (StatusCode::FORBIDDEN, json!("forbidden")),
    "{answer:?}"
  );
  assert!(scratch.texts(kept).await.is_empty(), "nothing is filed under the receiver's own token");
  assert!(road.sent().is_empty(), "nothing is carried under the receiver's own token");

  let (status, answer) = asked(&port, &path, TOKEN, words).await;

  assert_eq!(status, StatusCode::CREATED, "{answer:?}");
  assert_eq!(scratch.texts(kept).await, ["Spoken as the owner.".to_owned()]);
}

#[tokio::test]
async fn a_line_the_owner_typed_in_another_room_is_kept_as_his_and_carried_to_its_road_and_an_unknown_room_is_refused()
 {
  let (scratch, port, road) = stood(&[ROOM]).await;

  scratch
    .run(r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES (-100, 'Alpha Room')"#, vec![])
    .await;

  assert_eq!(
    asked(
      &port,
      &format!("/rooms/{ROOM}/words"),
      TOKEN,
      json_post(json!({ "account": OWNERS_ACCOUNT, "name": "owner-a", "text": "The game begins."}))
    )
    .await
    .0,
    StatusCode::CREATED
  );
  assert!(
    road.sent().iter().all(|held| held.mode == Some(ChatVoice::HumanReader)),
    "the owner's words go in the owner's own voice"
  );
  assert_eq!(
    scratch
      .texts(r#"SELECT "sender_name" FROM "messages" WHERE "chat_id" = -100 AND "via" = 'record'"#)
      .await,
    ["owner-a".to_owned()],
    "the room keeps the words as the owner's, under the name the console gives",
  );
  assert_eq!(
    road.sent().iter().map(|held| held.send.clone()).collect::<Vec<ChatSend>>(),
    [ChatSend::Text {
      text: "The game begins.".to_owned(),
      silent: false,
      fold: false,
      mentions: Vec::new(),
    }]
    .to_vec(),
  );
  assert_eq!(
    asked(
      &port,
      "/rooms/-7/words",
      TOKEN,
      json_post(json!({ "account": OWNERS_ACCOUNT, "name": "owner-a", "text": "Hello"}))
    )
    .await
    .0,
    StatusCode::NOT_FOUND
  );
  assert_eq!(
    asked(
      &port,
      &format!("/rooms/{ROOM}/words"),
      TOKEN,
      json_post(json!({ "account": OWNERS_ACCOUNT, "name": "owner-a", "text": " "}))
    )
    .await
    .0,
    StatusCode::BAD_REQUEST
  );
}

#[tokio::test]
async fn words_the_rooms_chat_service_refuses_are_kept_with_why_and_the_screens_are_told() {
  let data = tempdir().unwrap();
  let refusing = StandInChat::new("road-a")
    .holding(&[ROOM])
    .owners(OWNER)
    .refusing_in(ChatVoice::HumanReader, &[ChatVerb::Text]);
  let (scratch, standing, _) = standing_on(refusing, data.path()).await;
  let port = routes(standing.receiver.clone(), as_console(TOKEN));

  scratch
    .run(r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES (-100, 'Alpha Room')"#, vec![])
    .await;

  let (status, _) = asked(
    &port,
    &format!("/rooms/{ROOM}/words"),
    TOKEN,
    json_post(json!({ "account": OWNERS_ACCOUNT, "name": "owner-a", "text": "The game begins." })),
  )
  .await;

  assert_eq!(status, StatusCode::CREATED, "the room keeps the words all the same");

  let (_, line) = read(&port, "/rooms/-100/messages").await;
  let kept = &line["items"][0];
  let why = &kept["undelivered"][0];

  assert_eq!(kept["text"], json!("The game begins."));
  assert_eq!(
    (why["provider"].clone(), why["reason"].clone(), why["code"].clone()),
    (json!("road-a"), json!("refused"), json!("platform")),
    "{kept}"
  );
  assert!(why["detail"].as_str().is_some_and(|detail| !detail.is_empty()), "{kept}");
  assert_eq!(
    standing.heard.events("message-changed"),
    [json!({ "type": "message-changed", "chatId": ROOM, "messageId": kept["id"] })]
  );
}

#[tokio::test]
async fn words_in_a_room_no_road_carries_say_so() {
  let (scratch, port, road) = stood(&[]).await;

  scratch
    .run(r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES (-100, 'Alpha Room')"#, vec![])
    .await;
  asked(
    &port,
    &format!("/rooms/{ROOM}/words"),
    TOKEN,
    json_post(json!({ "account": OWNERS_ACCOUNT, "name": "owner-a", "text": "Anyone?" })),
  )
  .await;

  let (_, line) = read(&port, "/rooms/-100/messages").await;

  assert_eq!(road.sent().len(), 0);
  assert_eq!(
    line["items"][0]["undelivered"],
    json!([{
      "provider": "", "reason": "no-road", "code": null, "detail": null, "files": [],
      "state": "held", "unsure": false, "resend": false
    }])
  );
}

#[tokio::test]
async fn a_reply_to_a_message_the_room_does_not_hold_is_refused_and_one_it_holds_answers_the_first_part() {
  let (scratch, port, road) = stood(&[ROOM]).await;

  scratch
    .run(r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES (-100, 'Alpha Room')"#, vec![])
    .await;
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via")
         VALUES (-100, 7, 55, 'someone', 1000, 'words', 'road-a')"#,
      vec![],
    )
    .await;

  assert_eq!(
    asked(
      &port,
      &format!("/rooms/{ROOM}/words"),
      TOKEN,
      json_post(json!({ "account": OWNERS_ACCOUNT, "name": "owner-a", "text": "words", "replyTo": 999}))
    )
    .await
    .0,
    StatusCode::CONFLICT
  );
  assert_eq!(
    asked(
      &port,
      &format!("/rooms/{ROOM}/words"),
      TOKEN,
      json_post(json!({ "account": OWNERS_ACCOUNT, "name": "owner-a", "text": "words", "replyTo": 7}))
    )
    .await
    .0,
    StatusCode::CREATED
  );
  assert_eq!(
    road.sent().iter().map(|held| held.send.clone()).collect::<Vec<ChatSend>>(),
    [ChatSend::Text {
      text: "words".to_owned(),
      silent: false,
      fold: false,
      mentions: Vec::new(),
    }]
    .to_vec(),
  );
  assert_eq!(
    road.sent()[0].reply_to_message_id,
    Some(7),
    "the message answered stands on the road as itself"
  );
}

#[tokio::test]
async fn files_the_owner_put_in_a_room_go_as_the_albums_the_road_takes_with_the_caption_on_the_first() {
  let data = tempdir().unwrap();
  let (scratch, standing, road) = standing_on(
    StandInChat::new("road-a").holding(&[ROOM]).owners(OWNER).canning(TAKES_FILES),
    data.path(),
  )
  .await;
  let port = routes(standing.receiver.clone(), as_console(TOKEN));

  scratch
    .run(r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES (-100, 'Alpha Room')"#, vec![])
    .await;

  let body = form(
    &[
      ("account".to_owned(), OWNERS_ACCOUNT.to_string()),
      ("name".to_owned(), "owner-a".to_owned()),
      ("text".to_owned(), "Two pictures\nand a paper".to_owned()),
    ],
    &[
      ("image/jpeg".to_owned(), "one.jpg".to_owned(), "jpeg".to_owned()),
      ("image/png".to_owned(), "two.png".to_owned(), "png".to_owned()),
      ("application/pdf".to_owned(), "paper.pdf".to_owned(), "pdf".to_owned()),
    ],
  );
  let (status, answer) = form_asked(&port, "/rooms/-100/word-files", body).await;

  assert_eq!(status, StatusCode::OK, "{answer:?}");
  assert_eq!(answer["sent"].as_array().map(Vec::len), Some(3), "{answer:?}");
  assert!(road.sent().iter().all(|held| held.mode == Some(ChatVoice::HumanReader)));
  assert!(answer["failed"].as_array().unwrap().is_empty(), "{answer:?}");
  assert_eq!(
    road.sent().iter().map(|held| held.send.clone()).collect::<Vec<ChatSend>>(),
    [
      ChatSend::Album {
        items: [
          AlbumItem::File(FileItem {
            name: "one.jpg".to_owned(),
            mime: "image/jpeg".to_owned(),
            bytes: b"jpeg".to_vec().into()
          }),
          AlbumItem::File(FileItem {
            name: "two.png".to_owned(),
            mime: "image/png".to_owned(),
            bytes: b"png".to_vec().into()
          })
        ]
        .to_vec(),
        caption: Some("Two pictures\nand a paper".to_owned()),
      },
      ChatSend::Document {
        bytes: b"pdf".to_vec().into(),
        file_name: "paper.pdf".to_owned(),
      },
    ]
    .to_vec(),
  );
}

#[tokio::test]
async fn a_message_whose_files_the_road_turned_down_keeps_which_ones_and_how_large_each_was() {
  let data = tempdir().unwrap();
  // The road takes an album and turns every album down: the two pictures go together and neither went, the paper
  // goes on its own and did.
  let (scratch, standing, road) = standing_on(
    StandInChat::new("road-a")
      .holding(&[ROOM])
      .owners(OWNER)
      .canning(TAKES_FILES)
      .refusing_in(ChatVoice::HumanReader, &[ChatVerb::Album]),
    data.path(),
  )
  .await;
  let port = routes(standing.receiver.clone(), as_console(TOKEN));

  scratch
    .run(r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES (-100, 'Alpha Room')"#, vec![])
    .await;

  let body = form(
    &[
      ("account".to_owned(), OWNERS_ACCOUNT.to_string()),
      ("name".to_owned(), "owner-a".to_owned()),
    ],
    &[
      ("image/jpeg".to_owned(), "one.jpg".to_owned(), "jpeg".to_owned()),
      ("image/png".to_owned(), "two.png".to_owned(), "png".to_owned()),
      ("application/pdf".to_owned(), "paper.pdf".to_owned(), "pdf".to_owned()),
    ],
  );
  let (status, answer) = form_asked(&port, "/rooms/-100/word-files", body).await;

  assert_eq!(status, StatusCode::OK, "{answer:?}");
  // The road keeps what it took, not what it turned down: the paper went on its own, and no picture went with it or
  // after it, so nothing the room was shown twice.
  let went = road.sent();
  let [one] = went.as_slice() else {
    panic!("the paper alone went out, not the pictures: {} sends reached the road", went.len());
  };

  assert!(
    matches!(&one.send, ChatSend::Document { file_name, .. } if file_name == "paper.pdf"),
    "the send that went out is the paper: {one:?}"
  );

  let (_, line) = read(&port, "/rooms/-100/messages").await;
  let kept = &line["items"][0];
  let why = &kept["undelivered"][0];

  assert_eq!(
    (why["provider"].clone(), why["reason"].clone()),
    (json!("road-a"), json!("refused")),
    "{kept}"
  );
  // Each file that did not go stands in the record as data of its own, named and measured: no screen reads a
  // sentence to find out what did not go (docs/api.md, 「Messages」).
  assert_eq!(
    why["files"],
    json!([
      { "name": "one.jpg", "bytes": 4 },
      { "name": "two.png", "bytes": 3 }
    ]),
    "{kept}"
  );
  assert!(
    why["detail"]
      .as_str()
      .is_some_and(|detail| detail.contains("one.jpg") && detail.contains("two.png")),
    "{kept}"
  );
}

#[tokio::test]
async fn files_the_room_kept_are_answered_sent_and_carried_though_the_agency_then_fails() {
  let (scratch, standing, road) = standing_over(&[ROOM]).await;
  // The receiver's own wake, which reads the agency's rest before it wakes anybody.
  let standing = woken(standing);
  let port = routes(standing.receiver.clone(), as_console(TOKEN));

  scratch
    .run(r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES (-100, 'Alpha Room')"#, vec![])
    .await;
  bmo_receiver::receiver::rows::allow_chat(scratch.db(), ROOM).await.unwrap();
  standing.agency.rest_unreadable();

  let body = form(
    &[
      ("account".to_owned(), OWNERS_ACCOUNT.to_string()),
      ("name".to_owned(), "owner-a".to_owned()),
    ],
    &[
      ("image/jpeg".to_owned(), "one.jpg".to_owned(), "jpeg".to_owned()),
      ("application/pdf".to_owned(), "paper.pdf".to_owned(), "pdf".to_owned()),
    ],
  );
  let (status, answer) = form_asked(&port, "/rooms/-100/word-files", body).await;

  assert_eq!(status, StatusCode::OK, "{answer:?}");
  assert_eq!(
    answer["sent"]
      .as_array()
      .unwrap()
      .iter()
      .map(|held| held["name"].clone())
      .collect::<Vec<Value>>(),
    [json!("one.jpg"), json!("paper.pdf")],
    "{answer:?}",
  );
  assert!(answer["failed"].as_array().unwrap().is_empty(), "{answer:?}");

  assert_eq!(answer["sent"][0]["id"], answer["sent"][1]["id"], "{answer:?}");
  assert_eq!(
    scratch
      .texts(
        r#"SELECT CAST("message_id" AS TEXT) FROM "messages" WHERE "chat_id" = -100 AND "via" = 'record'"#,
      )
      .await,
    [answer["id"].to_string()],
    "the files stand in the room as one message, under the number the answer gives",
  );
  assert_eq!(road.sent().len(), 2, "the kept files still go on to the room's other providers");
}

#[tokio::test]
async fn files_put_in_with_words_in_one_press_stand_as_one_message_carrying_every_file_and_the_words_once()
{
  let (scratch, standing, _road) = standing_over(&[ROOM]).await;
  let port = routes(standing.receiver.clone(), as_console(TOKEN));

  scratch
    .run(r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES (-100, 'Alpha Room')"#, vec![])
    .await;
  bmo_receiver::receiver::rows::allow_chat(scratch.db(), ROOM).await.unwrap();

  let body = form(
    &[
      ("account".to_owned(), OWNERS_ACCOUNT.to_string()),
      ("name".to_owned(), "owner-a".to_owned()),
      ("caption".to_owned(), "Both trips.".to_owned()),
    ],
    &[
      ("application/pdf".to_owned(), "plan.pdf".to_owned(), "first plan".to_owned()),
      ("image/jpeg".to_owned(), "one.jpg".to_owned(), "jpeg one".to_owned()),
      ("application/pdf".to_owned(), "plan.pdf".to_owned(), "second plan".to_owned()),
      ("image/jpeg".to_owned(), "two.jpg".to_owned(), "jpeg two".to_owned()),
    ],
  );
  let (status, answer) = form_asked(&port, "/rooms/-100/word-files", body).await;

  assert_eq!(status, StatusCode::OK, "{answer:?}");
  assert_eq!(answer["sent"].as_array().map(Vec::len), Some(4), "{answer:?}");
  assert!(
    answer["sent"].as_array().unwrap().iter().all(|one| one["id"] == answer["id"]),
    "every file answers the one message it stands on: {answer:?}"
  );
  assert_eq!(
    scratch
      .texts(r#"SELECT "text" FROM "messages" WHERE "chat_id" = -100 AND "via" = 'record'"#)
      .await,
    ["Both trips.".to_owned()],
    "the press stands as one message with the words once",
  );

  let id = answer["id"].as_i64().unwrap();
  let first = scratch
    .texts(&format!(
      r#"SELECT "image_path" FROM "messages" WHERE "chat_id" = -100 AND "message_id" = {id}"#
    ))
    .await;

  let pictures = bmo_receiver::receiver::files::pictures_of(&first[0], id);

  assert_eq!(pictures.len(), 2, "both pictures stand on the message, the first named on its row");
  assert_eq!(
    std::fs::read_to_string(&pictures[1]).unwrap(),
    "jpeg two",
    "the pictures keep the order they were put in, a file between them taking no place"
  );
  assert_eq!(
    standing.waking.woken(),
    [Woken::File {
      chat_id: ROOM,
      message_id: id,
      owner: true,
      caption: "Both trips.".to_owned()
    }],
    "the agent is woken once, for the one message, on the words put in with its files"
  );

  let (_, line) = read(&port, "/rooms/-100/messages").await;
  let kept = line["items"].as_array().unwrap().iter().find(|one| one["id"] == json!(id)).unwrap();

  assert_eq!(kept["pictures"].as_array().map(Vec::len), Some(2), "{kept}");
  assert_eq!(kept["files"].as_array().map(Vec::len), Some(2), "{kept}");

  // The agent reads the one message as one line naming every file it carries.
  let message = bmo_receiver::receiver::rows::message(standing.receiver.db(), ROOM, id, "record")
    .await
    .unwrap()
    .unwrap();
  let read_line = bmo_receiver::chat::shape::Reading {
    receiver: &standing.receiver,
  }
  .lines(&[message])
  .await
  .unwrap();

  assert_eq!(read_line.len(), 1, "{read_line:?}");
  assert_eq!(read_line[0].matches("Both trips.").count(), 1, "{read_line:?}");
  assert_eq!(read_line[0].matches("\nfile: ").count(), 2, "{read_line:?}");
  let unlooked = format!("\n{}", CHAT_ROUND.shape.image_attached_blind);
  assert_eq!(read_line[0].matches(&unlooked).count(), 2, "{read_line:?}");

  // An agent that looks at the room's pictures is handed each of them on the same line.
  scratch
    .run(r#"INSERT INTO "photo_chats" ("chat_id", "look") VALUES (-100, 1)"#, vec![])
    .await;

  let message = bmo_receiver::receiver::rows::message(standing.receiver.db(), ROOM, id, "record")
    .await
    .unwrap()
    .unwrap();
  let looked = bmo_receiver::chat::shape::Reading {
    receiver: &standing.receiver,
  }
  .lines(&[message])
  .await
  .unwrap();

  assert_eq!(looked.len(), 1, "{looked:?}");
  for picture in &pictures {
    assert_eq!(looked[0].matches(picture.to_str().unwrap()).count(), 1, "{looked:?}");
  }
  assert_eq!(
    scratch
      .texts(&format!(
        r#"SELECT "source" FROM "collected_items" WHERE "chat_id" = -100 AND "message_id" = {id} ORDER BY "id""#
      ))
      .await,
    ["plan.pdf".to_owned(), "plan.pdf".to_owned()],
    "two files of one name stand on the message apart"
  );
}

#[tokio::test]
async fn words_the_room_kept_are_answered_with_their_number_and_carried_though_the_agency_then_fails() {
  let (scratch, standing, road) = standing_over(&[ROOM]).await;
  // The receiver's own wake, which reads the agency's rest before it wakes anybody.
  let standing = woken(standing);
  let port = routes(standing.receiver.clone(), as_console(TOKEN));

  scratch
    .run(r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES (-100, 'Alpha Room')"#, vec![])
    .await;
  bmo_receiver::receiver::rows::allow_chat(scratch.db(), ROOM).await.unwrap();
  standing.agency.rest_unreadable();

  let (status, answer) = asked(
    &port,
    &format!("/rooms/{ROOM}/words"),
    TOKEN,
    json_post(json!({ "account": OWNERS_ACCOUNT, "name": "owner-a", "text": "The game begins." })),
  )
  .await;

  assert_eq!(status, StatusCode::CREATED, "{answer:?}");
  assert_eq!(
    scratch
      .texts(
        r#"SELECT CAST("message_id" AS TEXT) FROM "messages" WHERE "chat_id" = -100 AND "via" = 'record'"#,
      )
      .await,
    [answer["id"].to_string()],
    "the words stand in the room once, under the number the answer gives",
  );
  assert_eq!(road.sent().len(), 1, "the kept words still go on to the room's other providers");
}

#[tokio::test]
async fn a_voice_note_the_owner_recorded_is_kept_as_a_sound_and_carried_as_a_voice_message() {
  let (scratch, port, road) = stood(&[ROOM]).await;

  scratch
    .run(r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES (-100, 'Alpha Room')"#, vec![])
    .await;

  let body = form(
    &[
      ("account".to_owned(), OWNERS_ACCOUNT.to_string()),
      ("name".to_owned(), "owner-a".to_owned()),
      ("text".to_owned(), "The news".to_owned()),
      ("voice".to_owned(), "true".to_owned()),
    ],
    &[("audio/ogg".to_owned(), "voice.ogg".to_owned(), "OggSvoice".to_owned())],
  );
  let (status, answer) = form_asked(&port, "/rooms/-100/word-files", body).await;

  assert_eq!(status, StatusCode::OK, "{answer:?}");
  assert_eq!(answer["sent"].as_array().map(Vec::len), Some(1), "{answer:?}");
  assert!(answer["failed"].as_array().unwrap().is_empty(), "{answer:?}");
  assert_eq!(
    road.sent().iter().map(|held| held.send.clone()).collect::<Vec<ChatSend>>(),
    [ChatSend::Voice {
      audio: b"OggSvoice".to_vec().into(),
      said: "The news".to_owned(),
      caption: Some("The news".to_owned()),
      transcript: None,
    }]
    .to_vec(),
  );
  assert!(road.sent().iter().all(|held| held.mode == Some(ChatVoice::HumanReader)));

  let message_id = answer["sent"][0]["id"].as_i64().unwrap();

  assert_eq!(
    scratch
      .texts(&format!(
        r#"SELECT "text" FROM "messages" WHERE "chat_id" = -100 AND "message_id" = {message_id}"#
      ))
      .await,
    [format!("{} The news", ROADS.marks.voice)],
    "the room keeps the voice word and the caption beside it",
  );
  assert_eq!(
    scratch
      .texts(&format!(
        r#"SELECT "kind" FROM "collected_items" WHERE "chat_id" = -100 AND "message_id" = {message_id}"#
      ))
      .await,
    ["audio".to_owned()],
    "the recording itself stands in the room's files as a sound",
  );
}

#[tokio::test]
async fn a_voice_note_with_more_than_one_file_or_no_sound_is_refused() {
  let (_scratch, port, _road) = stood(&[ROOM]).await;

  let two = form(
    &[
      ("account".to_owned(), OWNERS_ACCOUNT.to_string()),
      ("name".to_owned(), "owner-a".to_owned()),
      ("voice".to_owned(), "true".to_owned()),
    ],
    &[
      ("audio/ogg".to_owned(), "one.ogg".to_owned(), "OggSone".to_owned()),
      ("audio/ogg".to_owned(), "two.ogg".to_owned(), "OggStwo".to_owned()),
    ],
  );

  assert_eq!(
    form_asked(&port, &format!("/rooms/{OWNER}/word-files"), two).await.0,
    StatusCode::BAD_REQUEST
  );

  let paper = form(
    &[
      ("account".to_owned(), OWNERS_ACCOUNT.to_string()),
      ("name".to_owned(), "owner-a".to_owned()),
      ("voice".to_owned(), "true".to_owned()),
    ],
    &[("application/pdf".to_owned(), "paper.pdf".to_owned(), "pdf".to_owned())],
  );

  assert_eq!(
    form_asked(&port, &format!("/rooms/{OWNER}/word-files"), paper).await.0,
    StatusCode::BAD_REQUEST
  );
}

#[tokio::test]
async fn a_send_asked_of_the_receiver_is_carried_as_its_asker() {
  let (scratch, standing, road) = standing_over(&[ROOM]).await;

  // The road declares no person's voice here, so the room is not read in the owner's account alone and the send
  // goes into it.
  road.modes.lock().unwrap().clear();
  standing.receiver.roads().declaration_now(&road.key).await;

  let port = routes(standing.receiver.clone(), as_console(TOKEN));

  scratch
    .run(r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES (-100, 'Alpha Room')"#, vec![])
    .await;

  let (status, answer) = asked(
    &port,
    "/sends",
    TOKEN,
    json_post(json!({
      "asker": { "room": ROOM, "agentName": AGENT, "by": format!("chat:{ROOM}") },
      "tool": "pin",
      "input": { "chat": ROOM, "message": 7, "unpin": false },
    })),
  )
  .await;

  assert_eq!(status, StatusCode::OK);
  assert_eq!(answer["lines"].as_array().unwrap().len(), 1, "{answer:?}");
  assert_eq!(answer["refusal"], Value::Null, "{answer:?}");
}

const MEBIBYTE: usize = 1024 * 1024;

// The owner's files posted into the titled room, each a paper of `bytes` bytes.
async fn papers_sent(port: &Router, sizes: &[usize]) -> (StatusCode, Value) {
  let papers = sizes
    .iter()
    .enumerate()
    .map(|(at, bytes)| ("text/plain".to_owned(), format!("paper-{at}.txt"), "a".repeat(*bytes)))
    .collect::<Vec<(String, String, String)>>();
  let body = form(
    &[
      ("account".to_owned(), OWNERS_ACCOUNT.to_string()),
      ("name".to_owned(), "owner-a".to_owned()),
    ],
    &papers,
  );

  form_asked(port, &format!("/rooms/{ROOM}/word-files"), body).await
}

#[tokio::test]
async fn a_file_past_fifty_mebibytes_is_kept_and_carried_whole_where_no_provider_of_the_room_declares_a_limit()
 {
  let data = tempdir().unwrap();
  let (scratch, standing, road) = standing_on(
    StandInChat::new("road-a").holding(&[ROOM]).owners(OWNER).canning(TAKES_FILES),
    data.path(),
  )
  .await;
  let port = routes(standing.receiver.clone(), as_console(TOKEN));

  scratch
    .run(r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES (-100, 'Alpha Room')"#, vec![])
    .await;

  let sizes = [50 * MEBIBYTE + 1, MEBIBYTE / 2];
  let (status, answer) = papers_sent(&port, &sizes).await;

  assert_eq!(status, StatusCode::OK, "{answer:?}");
  assert_eq!(answer["sent"].as_array().map(Vec::len), Some(sizes.len()), "{answer:?}");

  let carried = road
    .sent()
    .iter()
    .map(|held| match &held.send {
      ChatSend::Document {
        bytes: bmo_chat_client::FileBody::Inline(bytes),
        ..
      } => bytes.len(),
      other => panic!("a paper goes as a document, not {other:?}"),
    })
    .collect::<Vec<usize>>();

  assert_eq!(carried, sizes, "each file reaches the road whole");

  let kept = scratch
    .texts(r#"SELECT "stored_path" FROM "collected_items" WHERE "chat_id" = -100 ORDER BY "id""#)
    .await
    .iter()
    .map(|path| usize::try_from(std::fs::metadata(path).unwrap().len()).unwrap())
    .collect::<Vec<usize>>();

  assert_eq!(kept, sizes, "each file is kept whole");
  assert_eq!(
    std::fs::read_dir(data.path().join("incoming")).unwrap().count(),
    0,
    "the files the form carried are gone with its request"
  );
}

#[tokio::test]
async fn a_file_past_the_limit_a_provider_of_the_room_declares_is_refused_with_that_limit_which_the_console_reads()
 {
  let data = tempdir().unwrap();
  let limited = StandInChat::new("road-a")
    .holding(&[ROOM])
    .owners(OWNER)
    .taking_files_up_to(MEBIBYTE as u64);
  let (scratch, standing, road) = standing_on(limited, data.path()).await;
  let port = routes(standing.receiver.clone(), as_console(TOKEN));

  scratch
    .run(r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES (-100, 'Alpha Room')"#, vec![])
    .await;

  let (status, answer) = papers_sent(&port, &[MEBIBYTE + 1]).await;

  assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{answer:?}");
  assert_eq!(answer["code"], "too-large", "{answer:?}");

  let why = answer["error"].as_str().unwrap_or_default();

  assert!(why.contains(&MEBIBYTE.to_string()) && why.contains("road-a"), "{why}");
  assert!(road.sent().is_empty(), "nothing is carried");
  assert!(
    scratch.texts(r#"SELECT "source" FROM "collected_items""#).await.is_empty(),
    "nothing is kept"
  );

  // Within one form, the file past the limit is turned away by its name and the other goes.
  let (status, answer) = papers_sent(&port, &[MEBIBYTE + 1, 10]).await;

  assert_eq!(status, StatusCode::OK, "{answer:?}");
  assert_eq!(answer["sent"][0]["name"], "paper-1.txt", "{answer:?}");
  assert_eq!(answer["failed"][0]["name"], "paper-0.txt", "{answer:?}");
  assert_eq!(
    answer["failed"][0]["reason"],
    json!({
      "kind": "too-large",
      "name": "paper-0.txt",
      "size_bytes": MEBIBYTE + 1,
      "largest_bytes": MEBIBYTE,
      "provider": "road-a",
    }),
    "the file turned away is its `FileUnsent` kind, never a sentence: {answer:?}"
  );

  let (_, room) = read(&port, "/rooms/-100/providers").await;
  let (_, providers) = read(&port, "/providers").await;
  let declared = providers["items"]
    .as_array()
    .unwrap()
    .iter()
    .find(|item| item["key"] == "road-a")
    .cloned();

  assert_eq!(room["fileLimit"], json!({ "provider": "road-a", "bytes": MEBIBYTE }), "{room}");
  assert_eq!(declared.map(|item| item["fileBytes"].clone()), Some(json!(MEBIBYTE)), "{providers}");
}

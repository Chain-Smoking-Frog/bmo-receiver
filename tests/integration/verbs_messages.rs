//! The sends of the receiver's verbs over a scratch database (docs/messages.md): the acts on a message, a room's
//! file kept to its room, pictures and files carried with no caption, and the record's own acts.

use std::io::Cursor;
use std::sync::Arc;

use bmo_chat_client::{
  AlbumItem, ChatCapability, ChatSend, ChatSent, FileItem, MissedPicture, MissedPictureReason,
};
use tempfile::tempdir;

use bmo_receiver::chat::shape::Reading;
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::receiver::Receiver;
use bmo_receiver::receiver::rows;
use bmo_receiver::verbs::VerbError;
use bmo_receiver::verbs::messages::{Picture, SendFile, file, photo, pin, react, sticker};
use bmo_receiver::verbs::room_files::{Asking, room_file_refusal, room_stores};
use bmo_receiver::verbs::sends::{Sends, verb_refusal};
use room_calls::reach::Reach;

use crate::integration::common::Scratch;
use crate::integration::common::units::{
  ADDRESS, AGENT, OWNER, SENDER, StandInChat, registration, standing,
};

const ROOM: i64 = -300;
const MESSAGE: i64 = 7;

// A receiver over a scratch database, reaching one road that holds the room and the owner's chat.
async fn stood() -> (Scratch, Arc<StandInChat>, Receiver) {
  let scratch = Scratch::new().await;
  let data = tempdir().unwrap();
  let road = Arc::new(StandInChat::new("road-a").holding(&[ROOM]).owners(OWNER));
  let standing = standing(scratch.db(), DataRoot::new(data.path()), [road.clone()].to_vec());

  let mut agent = registration(AGENT, SENDER, [ADDRESS].to_vec(), None);

  agent.row.insert("role".to_owned(), serde_json::json!("chat"));
  standing.agency.registering([agent].to_vec());

  (scratch, road, standing.receiver.clone())
}

#[tokio::test]
async fn a_pin_goes_quietly_and_the_acts_the_road_does_not_perform_are_refused_in_one_sentence() {
  let (_scratch, road, receiver) = stood().await;
  let sends = Sends::new(receiver.clone(), Some(AGENT.to_owned()), None);

  let lines = pin(&sends, ROOM, MESSAGE, false).await.unwrap();

  assert_eq!(lines, ["pinned message 7"].to_vec());
  assert_eq!(
    road.sent().iter().map(|held| held.send.clone()).collect::<Vec<ChatSend>>(),
    [ChatSend::Pin {
      message_id: MESSAGE,
      on: true,
      silent: true
    }]
    .to_vec(),
  );

  let Err(VerbError::Refused(why)) = react(&sends, ROOM, MESSAGE, "thumbs up").await else {
    panic!("the road declares no reaction");
  };
  assert_eq!(why, verb_refusal("the road-a road", "reaction"), "{why}");

  let Err(VerbError::Refused(why)) = sticker(&sends, ROOM, "balloon", None).await else {
    panic!("the road declares no sticker");
  };
  assert!(why.contains("sticker"), "{why}");
}

#[tokio::test]
async fn a_rooms_file_never_goes_into_another_room_and_a_job_sends_none_of_it() {
  let (_scratch, _road, receiver) = stood().await;
  let sends = Sends::new(receiver.clone(), None, None);
  let data = tempdir().unwrap();
  let root = DataRoot::new(data.path());
  let stores = room_stores(&root);
  let kept = stores[0].join(ROOM.to_string()).join("7-report.pdf");

  std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
  std::fs::write(&kept, b"pdf").unwrap();

  let path = kept.to_string_lossy().into_owned();

  assert_eq!(room_file_refusal(&path, ROOM, &stores, Asking::Round), None);
  assert!(
    room_file_refusal(&path, -400, &stores, Asking::Round)
      .unwrap()
      .contains("is kept for room")
  );
  assert!(
    room_file_refusal(&path, ROOM, &stores, Asking::Job)
      .unwrap()
      .contains("a job sends none")
  );

  let pictures = [Picture {
    url: path,
    label: None,
  }]
  .to_vec();
  let Err(VerbError::Refused(why)) =
    photo(&Reach::whole_machine(), &sends, &root, -400, &pictures, None, Asking::Round).await
  else {
    panic!("the file is kept for another room");
  };
  assert!(why.contains("is kept for room"), "{why}");
}

#[tokio::test]
async fn a_picture_the_road_does_not_perform_is_refused_in_one_sentence() {
  let scratch = Scratch::new().await;
  let data = tempdir().unwrap();
  let root = DataRoot::new(data.path());
  let road = Arc::new(StandInChat::new("road-b").holding(&[ROOM]));
  let standing = standing(scratch.db(), root.clone(), [road.clone()].to_vec());
  let sends = Sends::new(standing.receiver.clone(), None, None);

  let pictures = [Picture {
    url: "https://example.org/a.png".to_owned(),
    label: None,
  }]
  .to_vec();
  let Err(VerbError::Refused(why)) =
    photo(&Reach::whole_machine(), &sends, &root, ROOM, &pictures, None, Asking::Round).await
  else {
    panic!("the road performs no album send");
  };

  assert_eq!(why, verb_refusal("the road-b road", "album"), "{why}");
}

// A scratch receiver over a data root of the test's own, reaching one road that holds the room and declares the
// album send, with the sends those two stand on.
async fn picturing_road() -> (Scratch, Arc<StandInChat>, DataRoot, tempfile::TempDir, Sends) {
  road_canning(&[ChatCapability::Album]).await
}

// The same, on a road that declares the sends named.
async fn road_canning(
  verbs: &[ChatCapability],
) -> (Scratch, Arc<StandInChat>, DataRoot, tempfile::TempDir, Sends) {
  road_standing(StandInChat::new("road-a").holding(&[ROOM]).canning(verbs)).await
}

// The same, on the road given, which holds the room.
async fn road_standing(
  road: StandInChat,
) -> (Scratch, Arc<StandInChat>, DataRoot, tempfile::TempDir, Sends) {
  let scratch = Scratch::new().await;
  let data = tempdir().unwrap();
  let root = DataRoot::new(data.path());
  let road = Arc::new(road);
  let standing = standing(scratch.db(), root.clone(), [road.clone()].to_vec());
  let sends = Sends::new(standing.receiver.clone(), None, None);

  (scratch, road, root, data, sends)
}

fn png() -> Vec<u8> {
  let mut out = Cursor::new(Vec::new());

  image::RgbImage::from_pixel(8, 8, image::Rgb([10, 200, 30]))
    .write_to(&mut out, image::ImageFormat::Png)
    .unwrap();
  out.into_inner()
}

#[tokio::test]
async fn a_picture_under_the_data_root_goes_as_its_bytes_and_is_kept_under_its_message() {
  let (scratch, road, root, _data, sends) = picturing_road().await;
  let picture = png();
  let folder = root.collected().join(ROOM.to_string());

  std::fs::create_dir_all(&folder).unwrap();
  let path = folder.join("drawing.png");
  std::fs::write(&path, &picture).unwrap();

  let pictures = [Picture {
    url: path.to_string_lossy().into_owned(),
    label: None,
  }]
  .to_vec();
  let lines = photo(&Reach::whole_machine(), &sends, &root, ROOM, &pictures, None, Asking::Round)
    .await
    .unwrap();

  assert_eq!(lines, ["sent".to_owned()].to_vec());
  assert_eq!(
    road.sent().iter().map(|held| held.send.clone()).collect::<Vec<ChatSend>>(),
    [ChatSend::Album {
      items: [AlbumItem::File(FileItem {
        name: "drawing.png".to_owned(),
        mime: "image/png".to_owned(),
        bytes: picture.clone().into(),
      })]
      .to_vec(),
      caption: None,
    }]
    .to_vec(),
    "a file under the data root goes as its bytes, not as a path the road cannot read"
  );

  let stored = scratch
    .texts(&format!(
      r#"SELECT COALESCE("image_path", '') FROM "messages" WHERE "chat_id" = {ROOM} AND "message_id" = 900"#
    ))
    .await
    .concat();

  assert!(stored.ends_with(&format!("images/{ROOM}/900.jpg")), "{stored}");
  assert_eq!(std::fs::read(&stored).unwrap(), picture, "the picture sent is the picture kept");
}

// An album of ten an agent sent is kept as one row and its later pictures beside its first, and reads as a received
// album does: one line, a note for each picture and their number (docs/pictures.md, 「Pictures received」).
#[tokio::test]
async fn an_album_of_ten_an_agent_sent_reads_as_one_line_with_every_picture_and_their_number() {
  let (scratch, _road, root, _data, sends) = picturing_road().await;
  let folder = root.collected().join(ROOM.to_string());

  std::fs::create_dir_all(&folder).unwrap();
  let pictures: Vec<Picture> = (0..10)
    .map(|place| {
      let path = folder.join(format!("drawing-{place}.png"));

      std::fs::write(&path, png()).unwrap();
      Picture {
        url: path.to_string_lossy().into_owned(),
        label: None,
      }
    })
    .collect();
  photo(&Reach::whole_machine(), &sends, &root, ROOM, &pictures, None, Asking::Round)
    .await
    .unwrap();
  scratch
    .run(r#"INSERT INTO "photo_chats" ("chat_id", "look") VALUES ($1, 1)"#, vec![ROOM.into()])
    .await;

  let receiver = sends.receiver();
  let row = rows::message(receiver.db(), ROOM, 900, "road-a").await.unwrap().unwrap();
  let lines = Reading {
    receiver: &receiver,
  }
  .lines(&[row])
  .await
  .unwrap();

  assert_eq!(lines.len(), 1, "{lines:?}");
  let names = ["900.jpg".to_owned()]
    .into_iter()
    .chain((1..10).map(|place| format!("900-{place}.jpg")));
  for name in names {
    assert!(lines[0].contains(&format!("images/{ROOM}/{name}")), "{name} is noted: {}", lines[0]);
  }
  assert!(lines[0].contains("\nalbum: 10 pictures"), "{}", lines[0]);
}

#[tokio::test]
async fn a_file_sent_is_kept_under_its_message_and_a_picture_among_them_as_its_picture() {
  let (scratch, road, root, _data, sends) = road_canning(&[ChatCapability::Document]).await;
  let made = tempdir().unwrap();
  let picture = png();
  let drawing = made.path().join("drawing.png");
  let notes = made.path().join("notes.txt");

  std::fs::write(&drawing, &picture).unwrap();
  std::fs::write(&notes, b"what was measured").unwrap();

  for path in [&drawing, &notes] {
    let files = [SendFile {
      path: path.to_string_lossy().into_owned(),
      name: None,
    }]
    .to_vec();

    file(&Reach::whole_machine(), &sends, &root, ROOM, &files, None, Asking::Round)
      .await
      .unwrap();
  }

  assert_eq!(road.sent().len(), 2, "each file went as a document of its own");

  let stored = scratch
    .texts(&format!(
      r#"SELECT COALESCE("image_path", '') FROM "messages" WHERE "chat_id" = {ROOM} AND "message_id" = 900"#
    ))
    .await
    .concat();

  assert!(stored.ends_with(&format!("images/{ROOM}/900.jpg")), "{stored}");
  assert_eq!(
    std::fs::read(&stored).unwrap(),
    picture,
    "a picture sent as a file is the message's picture"
  );

  let kept = scratch
    .texts(&format!(
      r#"SELECT "message_id" || ' ' || "kind" || ' ' || "source" || ' ' || COALESCE("stored_path", '')
         FROM "collected_items" WHERE "chat_id" = {ROOM} ORDER BY "id""#
    ))
    .await;

  assert_eq!(kept.len(), 1, "the picture stands in the picture store alone: {kept:?}");
  assert!(kept[0].starts_with("901 document notes.txt "), "{kept:?}");

  let path = kept[0].rsplit(' ').next().unwrap();

  assert!(path.ends_with(&format!("collected/{ROOM}/901-notes.txt")), "{path}");
  assert_eq!(std::fs::read(path).unwrap(), b"what was measured");
}

#[tokio::test]
async fn a_file_past_the_limit_the_rooms_road_declares_is_refused_naming_it_and_goes_where_none_is_declared()
 {
  let verbs = [ChatCapability::Document];
  let made = tempdir().unwrap();
  let paper = made.path().join("notes.txt");

  std::fs::write(&paper, b"what was measured").unwrap();

  let files = [SendFile {
    path: paper.to_string_lossy().into_owned(),
    name: None,
  }]
  .to_vec();
  let limited = StandInChat::new("road-a").holding(&[ROOM]).canning(&verbs).taking_files_up_to(8);
  let (scratch, road, root, _data, sends) = road_standing(limited).await;
  let refused = file(&Reach::whole_machine(), &sends, &root, ROOM, &files, None, Asking::Round).await;
  let Err(VerbError::Refused(why)) = &refused else { panic!("refused, not {refused:?}") };

  assert!(why.contains("past the 8 bytes road-a takes a file at"), "{why}");

  assert!(road.sent().is_empty(), "nothing went");
  assert!(
    scratch.texts(r#"SELECT "source" FROM "collected_items""#).await.is_empty(),
    "nothing is kept"
  );

  // The same files go on a road that declares no limit.
  let (_scratch, road, root, _data, sends) = road_canning(&verbs).await;

  file(&Reach::whole_machine(), &sends, &root, ROOM, &files, None, Asking::Round)
    .await
    .unwrap();
  assert_eq!(road.sent().len(), 1, "the file went");
}

#[tokio::test]
async fn a_picture_outside_the_data_root_or_missing_there_is_refused_before_anything_goes() {
  let (_scratch, road, root, _data, sends) = picturing_road().await;
  let outside = tempdir().unwrap();
  let outside_path = outside.path().join("drawing.png");

  std::fs::write(&outside_path, png()).unwrap();

  let pictures = [Picture {
    url: outside_path.to_string_lossy().into_owned(),
    label: None,
  }]
  .to_vec();
  let Err(VerbError::Refused(why)) =
    photo(&Reach::whole_machine(), &sends, &root, ROOM, &pictures, None, Asking::Round).await
  else {
    panic!("a file outside the data root may not be sent");
  };
  assert!(why.contains("outside the data folder"), "{why}");

  let pictures = [Picture {
    url: root.collected().join(ROOM.to_string()).join("gone.png").to_string_lossy().into_owned(),
    label: None,
  }]
  .to_vec();
  let Err(VerbError::Refused(why)) =
    photo(&Reach::whole_machine(), &sends, &root, ROOM, &pictures, None, Asking::Round).await
  else {
    panic!("a file that is not there may not be sent");
  };
  assert!(why.contains("no such file"), "{why}");
  assert!(road.sent().is_empty(), "nothing went out");
}

#[tokio::test]
async fn a_picture_the_road_did_not_take_is_said_with_why_and_the_send_fails() {
  let (_scratch, road, root, _data, sends) = picturing_road().await;
  let picture = png();
  let folder = root.collected().join(ROOM.to_string());

  std::fs::create_dir_all(&folder).unwrap();
  std::fs::write(folder.join("drawing.png"), &picture).unwrap();
  *road.answer.lock().unwrap() = Some(ChatSent {
    message_id: None,
    missed: [MissedPicture {
      address: "drawing.png".to_owned(),
      reason: MissedPictureReason::Platform {
        detail: "the platform refused it".to_owned(),
      },
    }]
    .to_vec(),
  });

  let pictures = [Picture {
    url: folder.join("drawing.png").to_string_lossy().into_owned(),
    label: None,
  }]
  .to_vec();
  let Err(VerbError::Partly { lines, refusal }) =
    photo(&Reach::whole_machine(), &sends, &root, ROOM, &pictures, None, Asking::Round).await
  else {
    panic!("no picture went, so the send says so");
  };
  let said = lines.join("\n");

  assert_eq!(refusal, "no picture was sent");
  assert!(said.contains("not sent as pictures (1)"), "{said}");
  assert!(said.contains("the platform refused it"), "{said}");
}

#[tokio::test]
async fn on_a_record_room_the_record_keeps_a_reaction_a_pin_an_edit_a_delete_and_a_sticker_and_carries_them()
 {
  use bmo_receiver::roads::providers;

  let (scratch, road, receiver) = stood().await;
  let sends = Sends::new(receiver.clone(), Some(AGENT.to_owned()), None);
  let column = |id: i64, name: &str| {
    let scratch = &scratch;
    let sql = format!(
      r#"SELECT COALESCE("{name}"::text, '') FROM "messages" WHERE "chat_id" = {ROOM} AND "message_id" = {id}"#
    );
    async move { scratch.texts(&sql).await.concat() }
  };

  // The room on the record first and the road beside it: a line kept goes to the road under a number of its own.
  providers::choose(receiver.db(), ROOM, &["record".to_owned(), "road-a".to_owned()])
    .await
    .unwrap();

  let kept = receiver.speech().kept(ROOM, "a line on the record", None, None, None).await.unwrap();
  let carried = road.sent().len();

  assert_eq!(
    react(&sends, ROOM, kept, "👍").await.unwrap(),
    [format!("reacted 👍 to message {kept}")]
  );
  assert_eq!(
    scratch
      .texts(&format!(r#"SELECT "emoji" || '|' || "by" FROM "message_reactions" WHERE "chat_id" = {ROOM} AND "message_id" = {kept}"#))
      .await,
    [format!("👍|{AGENT}")],
    "the record keeps the reaction under who put it there"
  );
  assert!(
    road.sent()[carried..].iter().any(|held| matches!(held.send, ChatSend::Reaction { .. })),
    "the act goes on to the road where the message stands under its number: {:?}",
    road.sent()
  );

  react(&sends, ROOM, kept, "none").await.unwrap();
  assert!(
    scratch
      .texts(&format!(r#"SELECT "emoji" FROM "message_reactions" WHERE "message_id" = {kept}"#))
      .await
      .is_empty(),
    "an empty emoji takes the reactor's off"
  );

  pin(&sends, ROOM, kept, false).await.unwrap();
  assert!(!column(kept, "pinned_at").await.is_empty(), "the pin stands as when it was pinned");
  pin(&sends, ROOM, kept, true).await.unwrap();
  assert!(column(kept, "pinned_at").await.is_empty(), "an unpin takes it off");

  let going = sends.road(ROOM, "edit").await.unwrap();

  sends
    .send(
      &going,
      &bmo_chat_client::ChatSendRequest::new(
        ROOM,
        ChatSend::Edit {
          message_id: kept,
          text: "edited".to_owned(),
        },
      ),
    )
    .await
    .unwrap();
  assert_eq!(column(kept, "text").await, "edited");
  assert!(!column(kept, "edited_at").await.is_empty());

  sends
    .send(
      &going,
      &bmo_chat_client::ChatSendRequest::new(ROOM, ChatSend::Delete { message_id: kept }),
    )
    .await
    .unwrap();
  assert_eq!(column(kept, "text").await, "", "a delete clears the words and keeps the row");
  assert!(!column(kept, "deleted_at").await.is_empty());

  sticker(&sends, ROOM, "🎈", None).await.unwrap();
  assert_eq!(
    scratch
      .texts(&format!(
        r#"SELECT "text" || '|' || "kind" FROM "messages" WHERE "chat_id" = {ROOM} AND "kind" IS NOT NULL"#
      ))
      .await,
    ["🎈|sticker"],
    "a sticker is a message of its own"
  );

  // An act on a message the record does not keep is refused.
  assert!(react(&sends, ROOM, 999_999, "👍").await.is_err());
}

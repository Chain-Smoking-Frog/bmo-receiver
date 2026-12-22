//! The files a message carried, kept as they are handed over (docs/room-files.md, 「Message files」; docs/pictures.md,
//! 「Pictures received」): a picture filed under its message, brought down and laid on white where it must be; a sound
//! or a video with no name named for what it is; the same file, by its message and id, kept once and two files of one
//! name kept apart; a file that arrived in the spool moved in by a link and one standing elsewhere copied; a sticker
//! or an animation that moves kept as it came, a still sticker keeping its transparency and a sticker's message
//! marked whatever the sticker's type; a message saying its file is on its way or cannot arrive, and the room's
//! screen told once that ends; a
//! file that could not be written leaving its row for a later hand-over; and the stored files of a room some
//! words name, read from that room's rows alone.

use std::io::Cursor;
use std::sync::Arc;

use axum::http::StatusCode;
use bmo_chat_client::{ChatCapability, ChatFileKind, FileBody, GatheredPatch, MessageFile};
use bmo_receiver::chat::shape::Reading;
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::receiver::{Context, Room, rows};
use bmo_receiver::verbs::messages::{Picture, photo};
use bmo_receiver::verbs::room_files::Asking;
use bmo_receiver::verbs::sends::Sends;
use image::codecs::gif::GifEncoder;
use image::{Frame, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::roads::ROADS;
use room_calls::reach::Reach;
use serde_json::{Value, json};

use super::inbound;
use crate::integration::common::Scratch;
use crate::integration::common::helpers::{attached as file, stood_holding};
use crate::integration::common::queue::{get, stood_on};
use crate::integration::common::units::{StandInChat, Standing};

const ROOM: i64 = -120;

// The room's folder in the message-file store stood in for by a plain file, so no file of the room can be written
// there until it is taken away.
fn unwritable(data: &tempfile::TempDir) -> std::path::PathBuf {
  let blocker = data.path().join(format!("collected/{ROOM}"));

  std::fs::create_dir_all(blocker.parent().unwrap()).unwrap();
  std::fs::write(&blocker, b"").unwrap();

  blocker
}

fn carrying() -> Context {
  Context {
    carries_file: true,
    ..Context::default()
  }
}

async fn handed(standing: &Standing, message_id: i64, files: &[MessageFile]) {
  handed_text(standing, message_id, "[file]", files).await;
}

async fn handed_text(standing: &Standing, message_id: i64, text: &str, files: &[MessageFile]) {
  standing
    .receiver
    .attachment(&inbound(ROOM, message_id, 55, text), &carrying(), Room::default(), files)
    .await
    .unwrap();
}

fn voice() -> MessageFile {
  MessageFile {
    id: "1".into(),
    name: "voice.oga".into(),
    mime: "audio/ogg".into(),
    bytes: vec![0x4f, 0x67, 0x67, 0x53, 0x00].into(),
    kind: Some(ChatFileKind::VoiceNote),
  }
}

async fn voice_row(scratch: &Scratch, message_id: i64) -> String {
  scratch
    .texts(&format!(
      r#"SELECT COALESCE("transcript", '') || '|' || COALESCE("voice_seconds"::text, '') || '|' || COALESCE("voice_state", '')
         FROM "messages" WHERE "chat_id" = {ROOM} AND "message_id" = {message_id}"#
    ))
    .await
    .into_iter()
    .next()
    .unwrap_or_default()
}

async fn voice_line(standing: &Standing, message_id: i64) -> String {
  let message = rows::message(standing.receiver.db(), ROOM, message_id, "road-a")
    .await
    .unwrap()
    .unwrap();

  Reading {
    receiver: &standing.receiver,
  }
  .lines(&[message])
  .await
  .unwrap()
  .remove(0)
}

async fn line(standing: &Standing, message_id: i64) -> String {
  let message = rows::message(standing.receiver.db(), ROOM, message_id, "road-a")
    .await
    .unwrap()
    .unwrap();

  Reading {
    receiver: &standing.receiver,
  }
  .lines(&[message])
  .await
  .unwrap()
  .remove(0)
}

// The head of a line the helpers' messages stand under: their sender, and the time 1_760_000_000 ms is at UTC+9.
fn head(message_id: i64) -> String {
  format!("[chat:{ROOM}][user:55][message:{message_id}]")
}

// The same head for a voice message, whose words were said aloud.
fn voice_head(message_id: i64) -> String {
  format!("[chat:{ROOM}][voice][user:55][message:{message_id}]")
}

const THEN: &str = "[time:01-21 17:53]";

fn encoded(picture: image::DynamicImage, format: ImageFormat) -> Vec<u8> {
  let mut out = Cursor::new(Vec::new());

  picture.write_to(&mut out, format).unwrap();
  out.into_inner()
}

// Pixels no encoder can fold away, so the picture stands past the threshold by its size alone.
fn noise(width: u32, height: u32) -> Vec<u8> {
  let mut state: u32 = 0x2545_f491;
  let picture = RgbImage::from_fn(width, height, |_, _| {
    state ^= state << 13;
    state ^= state >> 17;
    state ^= state << 5;

    let [red, green, blue, _] = state.to_le_bytes();

    Rgb([red, green, blue])
  });

  encoded(picture.into(), ImageFormat::Png)
}

async fn image_path(scratch: &Scratch, message_id: i64) -> String {
  scratch
    .texts(&format!(
      r#"SELECT "image_path" FROM "messages" WHERE "chat_id" = {ROOM} AND "message_id" = {message_id}"#
    ))
    .await
    .remove(0)
}

#[tokio::test]
async fn a_large_picture_is_brought_inside_its_longest_side_and_filed_as_a_jpeg_under_its_message() {
  let (scratch, data, standing) = stood_holding(ROOM).await;
  let large = noise(2000, 1100);

  assert!(
    large.len() > ROADS.pictures.kept_threshold_bytes,
    "the picture stands past the threshold"
  );

  handed(&standing, 1, &[file("1", "big.png", "image/png", large)]).await;

  let path = image_path(&scratch, 1).await;
  let kept = std::fs::read(&path).unwrap();
  let read = image::load_from_memory(&kept).unwrap();

  assert_eq!(path, data.path().join(format!("images/{ROOM}/1.jpg")).to_string_lossy());
  assert_eq!(image::guess_format(&kept).unwrap(), ImageFormat::Jpeg);
  assert_eq!((read.width(), read.height()), (ROADS.pictures.kept_max_dimension, 862));
}

#[tokio::test]
async fn a_transparent_picture_is_laid_on_white_and_filed_as_a_jpeg() {
  let (scratch, _data, standing) = stood_holding(ROOM).await;
  let clear = encoded(RgbaImage::from_pixel(8, 8, Rgba([0, 0, 0, 0])).into(), ImageFormat::Png);

  handed(&standing, 2, &[file("1", "clear.png", "image/png", clear)]).await;

  let kept = std::fs::read(image_path(&scratch, 2).await).unwrap();
  let read = image::load_from_memory(&kept).unwrap().to_rgb8();

  assert_eq!(image::guess_format(&kept).unwrap(), ImageFormat::Jpeg);
  assert!(read.pixels().all(|pixel| pixel.0.iter().all(|channel| *channel > 245)), "laid on white");
}

// A file handed over as what `kind` names.
fn handed_as(kind: ChatFileKind, file: MessageFile) -> MessageFile {
  MessageFile {
    kind: Some(kind),
    ..file
  }
}

// A GIF of two frames of different colours.
fn moving_gif() -> Vec<u8> {
  let mut out = vec![];
  let frames = [Rgba([200, 30, 30, 255]), Rgba([30, 30, 200, 255])]
    .map(|colour| Frame::new(RgbaImage::from_pixel(8, 8, colour)));

  GifEncoder::new(&mut out).encode_frames(frames).unwrap();
  out
}

async fn message_kind(scratch: &Scratch, message_id: i64) -> String {
  scratch
    .texts(&format!(
      r#"SELECT COALESCE("kind", '') FROM "messages" WHERE "chat_id" = {ROOM} AND "message_id" = {message_id}"#
    ))
    .await
    .remove(0)
}

#[tokio::test]
async fn a_sticker_that_moves_is_kept_as_it_came_under_its_own_type_and_marks_its_message_a_sticker() {
  let (scratch, data, standing) = stood_holding(ROOM).await;
  let moving = include_bytes!("../../fixtures/sticker-moving.webp").to_vec();
  let folder = data.path().join(format!("images/{ROOM}"));

  handed(
    &standing,
    4,
    &[handed_as(
      ChatFileKind::Sticker,
      file("1", "4412207.emot_001.webp", "image/webp", moving.clone()),
    )],
  )
  .await;

  assert_eq!(image_path(&scratch, 4).await, folder.join("4.webp").to_string_lossy());
  assert_eq!(std::fs::read(folder.join("4.webp")).unwrap(), moving, "kept byte for byte");
  assert_eq!(message_kind(&scratch, 4).await, "sticker");

  // The same picture handed over as a photo is drawn as any picture is.
  handed(&standing, 5, &[file("1", "photo.webp", "image/webp", moving)]).await;

  assert_eq!(image_path(&scratch, 5).await, folder.join("5.jpg").to_string_lossy());
  assert_eq!(message_kind(&scratch, 5).await, "");
}

// A still sticker past the threshold by its size alone: noise whose left half is fully transparent.
fn large_transparent_sticker() -> Vec<u8> {
  let mut picture = image::load_from_memory(&noise(2000, 1100)).unwrap().to_rgba8();

  for (x, _, pixel) in picture.enumerate_pixels_mut() {
    if x < 1000 {
      pixel.0[3] = 0;
    }
  }

  encoded(picture.into(), ImageFormat::Png)
}

#[tokio::test]
async fn an_animation_of_frames_is_kept_as_a_gif_and_a_still_sticker_keeps_its_transparency_as_png() {
  let (scratch, data, standing) = stood_holding(ROOM).await;
  let folder = data.path().join(format!("images/{ROOM}"));
  let gif = moving_gif();
  let still = encoded(
    RgbaImage::from_fn(8, 8, |x, _| Rgba([20, 120, 220, (x * 32) as u8])).into(),
    ImageFormat::Png,
  );
  let large = large_transparent_sticker();

  assert!(
    large.len() > ROADS.pictures.kept_threshold_bytes,
    "the sticker stands past the threshold"
  );

  handed(
    &standing,
    6,
    &[handed_as(ChatFileKind::Animation, file("1", "loop.gif", "image/gif", gif.clone()))],
  )
  .await;
  handed(
    &standing,
    7,
    &[handed_as(ChatFileKind::Sticker, file("1", "still.png", "image/png", still.clone()))],
  )
  .await;
  handed(
    &standing,
    8,
    &[handed_as(ChatFileKind::Sticker, file("1", "large.png", "image/png", large))],
  )
  .await;

  assert_eq!(std::fs::read(folder.join("6.gif")).unwrap(), gif, "kept byte for byte");
  assert_eq!(message_kind(&scratch, 6).await, "", "an animation is no sticker");
  assert_eq!(image_path(&scratch, 7).await, folder.join("7.png").to_string_lossy());
  assert_eq!(std::fs::read(folder.join("7.png")).unwrap(), still, "kept byte for byte");
  assert_eq!(message_kind(&scratch, 7).await, "sticker");

  let brought = std::fs::read(folder.join("8.png")).unwrap();
  let read = image::load_from_memory(&brought).unwrap().to_rgba8();

  assert_eq!(image_path(&scratch, 8).await, folder.join("8.png").to_string_lossy());
  assert_eq!(image::guess_format(&brought).unwrap(), ImageFormat::Png);
  assert_eq!((read.width(), read.height()), (ROADS.pictures.kept_max_dimension, 862));
  assert_eq!(read.get_pixel(0, 0).0[3], 0, "its transparent half stays transparent");
  assert_eq!(read.get_pixel(read.width() - 1, 0).0[3], 255, "its opaque half stays opaque");
}

#[tokio::test]
async fn a_small_jpeg_is_kept_as_it_came_and_the_messages_first_picture_names_its_row() {
  let (scratch, data, standing) = stood_holding(ROOM).await;
  let small = encoded(RgbImage::from_pixel(8, 8, Rgb([10, 200, 30])).into(), ImageFormat::Jpeg);
  let opaque = encoded(RgbImage::from_pixel(8, 8, Rgb([200, 10, 30])).into(), ImageFormat::Png);

  handed(
    &standing,
    3,
    &[
      file("1", "a.jpg", "image/jpeg", small.clone()),
      file("2", "b.png", "image/png", opaque.clone()),
    ],
  )
  .await;

  let folder = data.path().join(format!("images/{ROOM}"));

  assert_eq!(image_path(&scratch, 3).await, folder.join("3.jpg").to_string_lossy());
  assert_eq!(std::fs::read(folder.join("3.jpg")).unwrap(), small);
  // An opaque picture under the threshold is kept as it came too.
  assert_eq!(std::fs::read(folder.join("3-1.jpg")).unwrap(), opaque);
}

#[tokio::test]
async fn a_sound_or_a_video_with_no_name_is_named_for_what_it_is() {
  let (scratch, _data, standing) = stood_holding(ROOM).await;

  handed(
    &standing,
    4,
    &[
      file("1", "", "video/webm", b"webm".to_vec()),
      file("2", "", "video/x-unknown", b"what".to_vec()),
      file("3", "", "audio/ogg; codecs=opus", b"ogg".to_vec()),
      file("4", "clip.mov", "video/quicktime", b"mov".to_vec()),
    ],
  )
  .await;

  assert_eq!(
    scratch
      .texts(&format!(
        r#"SELECT "source" || ' ' || "kind" FROM "collected_items" WHERE "chat_id" = {ROOM} AND "message_id" = 4 ORDER BY "source""#
      ))
      .await,
    ["clip.mov video", "video.mp4 video", "video.webm video", "voice.ogg audio"]
  );
}

#[tokio::test]
async fn a_sticker_and_an_animation_keep_their_own_kind_and_a_sticker_file_marks_its_message_a_sticker() {
  let (scratch, _data, standing) = stood_holding(ROOM).await;
  let kinded = |id: &str, name: &str, mime: &str, kind: ChatFileKind| MessageFile {
    kind: Some(kind),
    ..file(id, name, mime, b"bytes".to_vec())
  };

  handed(
    &standing,
    40,
    &[
      kinded("1", "sticker-1.tgs", "application/x-tgsticker", ChatFileKind::Sticker),
      kinded("2", "sticker-2.webm", "video/webm", ChatFileKind::Sticker),
      kinded("3", "", "video/mp4", ChatFileKind::Animation),
      kinded("4", "clip.mp4", "video/mp4", ChatFileKind::Video),
    ],
  )
  .await;

  assert_eq!(
    scratch
      .texts(&format!(
        r#"SELECT "source" || ' ' || "kind" FROM "collected_items" WHERE "chat_id" = {ROOM} AND "message_id" = 40 ORDER BY "source""#
      ))
      .await,
    ["clip.mp4 video", "sticker-1.tgs sticker", "sticker-2.webm sticker", "video.mp4 animation"]
  );
  assert_eq!(message_kind(&scratch, 40).await, "sticker");

  // An animation alone is no sticker.
  handed(&standing, 41, &[kinded("1", "", "video/mp4", ChatFileKind::Animation)]).await;

  assert_eq!(message_kind(&scratch, 41).await, "");
}

#[tokio::test]
async fn inline_emoticon_pictures_are_kept_as_files_of_a_text_message_and_read_to_the_agent_as_emoticons() {
  let scratch = Scratch::new().await;
  let road = Arc::new(StandInChat::new("road-a").holding(&[ROOM]));
  let front = stood_on(&scratch, 55, vec![road]).await;
  let picture = encoded(RgbaImage::from_pixel(8, 8, Rgba([200, 30, 30, 120])).into(), ImageFormat::Png);
  let emoticon =
    |id: &str, name: &str| handed_as(ChatFileKind::Sticker, file(id, name, "image/png", picture.clone()));

  front
    .receiver()
    .attachment(
      &inbound(ROOM, 44, 55, "(first)(second)"),
      &carrying(),
      Room::default(),
      &[emoticon("1", "emoji-100.emot_001.png"), emoticon("2", "emoji-100.emot_002.png")],
    )
    .await
    .unwrap();

  assert_eq!(message_kind(&scratch, 44).await, "");
  assert_eq!(
    scratch
      .texts(&format!(
        r#"SELECT COALESCE("image_path", '') FROM "messages" WHERE "chat_id" = {ROOM} AND "message_id" = 44"#
      ))
      .await,
    [""]
  );
  assert!(!std::path::Path::new(&front.data.path().join(format!("images/{ROOM}/44.png"))).exists());

  let (status, listed) = get(&front, &format!("/rooms/{ROOM}/messages/44/files")).await;

  assert_eq!(status, StatusCode::OK, "{listed}");

  let names: Vec<(&str, &str, bool)> = listed["items"]
    .as_array()
    .unwrap()
    .iter()
    .map(|item| {
      (
        item["kind"].as_str().unwrap(),
        item["name"].as_str().unwrap(),
        item["kept"].as_bool().unwrap(),
      )
    })
    .collect();

  assert_eq!(
    names,
    [("sticker", "emoji-100.emot_001.png", true), ("sticker", "emoji-100.emot_002.png", true)]
  );

  let message = rows::message(front.receiver().db(), ROOM, 44, "road-a").await.unwrap().unwrap();
  let lines = Reading {
    receiver: &front.receiver(),
  }
  .lines(&[message])
  .await
  .unwrap();
  let notes: Vec<&str> = lines[0].lines().filter(|line| line.starts_with("emoticon: ")).collect();

  assert_eq!(notes.len(), 2, "{}", lines[0]);
  assert!(notes[0].ends_with("44-emoji-100.emot_001.png"), "{}", notes[0]);
  assert!(notes[1].ends_with("emoji-100.emot_002.png"), "{}", notes[1]);
  assert!(!lines[0].contains("\nfile: "), "{}", lines[0]);
}

#[tokio::test]
async fn a_file_a_gathering_promised_reads_as_on_its_way_until_it_is_kept_or_fails() {
  let (scratch, _data, standing) = stood_holding(ROOM).await;
  let gathering = Context {
    carries_file: true,
    gathering: true,
    ..Context::default()
  };

  // The message stands under its placeholder before its bytes, told once as it is kept.
  standing
    .receiver
    .attachment(&inbound(ROOM, 42, 55, "[sticker]"), &gathering, Room::default(), &[] as &[MessageFile])
    .await
    .unwrap();

  assert_eq!(standing.heard.told(), [(ROOM, 42)]);
  assert_eq!(message_kind(&scratch, 42).await, "");
  assert_eq!(file_state(&scratch, 42).await, "gathering");

  // A gathering that failed says so on the row and tells the screen to read it again.
  let failed = GatheredPatch::not_kept("the platform refused the file");

  standing.receiver.gathered(ROOM, 42, "road-a", &failed).await.unwrap();

  assert_eq!(file_state(&scratch, 42).await, "failed");
  assert_eq!(standing.heard.told(), [(ROOM, 42), (ROOM, 42)]);

  // The scene it promised, kept, marks the message a sticker and tells the screen to read the row again.
  let scene = GatheredPatch::kept(vec![handed_as(
    ChatFileKind::Sticker,
    file("1", "sticker-1.tgs", "application/x-tgsticker", b"scene".to_vec()),
  )]);

  standing.receiver.gathered(ROOM, 42, "road-a", &scene).await.unwrap();

  assert_eq!(message_kind(&scratch, 42).await, "sticker");
  assert_eq!(file_state(&scratch, 42).await, "");
  assert_eq!(standing.heard.told(), [(ROOM, 42), (ROOM, 42), (ROOM, 42)]);
}

async fn file_state(scratch: &Scratch, message_id: i64) -> String {
  scratch
    .texts(&format!(
      r#"SELECT COALESCE("file_state", '') FROM "messages" WHERE "chat_id" = {ROOM} AND "message_id" = {message_id}"#
    ))
    .await
    .concat()
}

#[tokio::test]
async fn the_same_file_handed_over_twice_is_kept_once() {
  let (scratch, _data, standing) = stood_holding(ROOM).await;

  handed(&standing, 5, &[file("1", "notes.txt", "text/plain", b"first".to_vec())]).await;

  let again = GatheredPatch::kept(vec![file("1", "notes.txt", "text/plain", b"second".to_vec())]);

  standing.receiver.gathered(ROOM, 5, "road-a", &again).await.unwrap();

  let rows = scratch
    .texts(&format!(
      r#"SELECT "stored_path" FROM "collected_items" WHERE "chat_id" = {ROOM} AND "message_id" = 5"#
    ))
    .await;

  assert_eq!(rows.len(), 1);
  assert_eq!(std::fs::read(&rows[0]).unwrap(), b"first");
}

#[tokio::test]
async fn a_file_in_the_spool_is_filed_by_a_link_and_a_file_standing_elsewhere_is_copied() {
  use std::os::unix::fs::MetadataExt;

  let (_scratch, data, standing) = stood_holding(ROOM).await;
  let spool = DataRoot::new(data.path()).spool();
  let arrived = spool.join("part-1");
  let elsewhere = data.path().join("report.txt");

  std::fs::create_dir_all(&spool).unwrap();
  std::fs::write(&arrived, b"arrived").unwrap();
  std::fs::write(&elsewhere, b"the sender's").unwrap();

  let stored = |id: &str, name: &str, path: &std::path::Path| MessageFile {
    bytes: FileBody::stored(path),
    ..file(id, name, "text/plain", vec![])
  };

  handed(
    &standing,
    12,
    &[stored("a", "arrived.txt", &arrived), stored("b", "report.txt", &elsewhere)],
  )
  .await;

  let folder = data.path().join(format!("collected/{ROOM}"));
  let inode = |path: &std::path::Path| std::fs::metadata(path).unwrap().ino();

  assert_eq!(
    inode(&folder.join("12-arrived.txt")),
    inode(&arrived),
    "moved within the disk, not copied"
  );
  assert_ne!(
    inode(&folder.join("12-report.txt")),
    inode(&elsewhere),
    "the sender's file is left its own"
  );
  assert_eq!(std::fs::read(folder.join("12-report.txt")).unwrap(), b"the sender's");
}

#[tokio::test]
async fn two_files_of_one_name_in_a_message_are_two_files_filed_apart() {
  let (scratch, data, standing) = stood_holding(ROOM).await;

  handed(&standing, 7, &[file("a", "notes.txt", "text/plain", b"first".to_vec())]).await;

  let other = GatheredPatch::kept(vec![file("b", "notes.txt", "text/plain", b"second".to_vec())]);

  standing.receiver.gathered(ROOM, 7, "road-a", &other).await.unwrap();

  let folder = data.path().join(format!("collected/{ROOM}"));

  assert_eq!(
    scratch
      .texts(&format!(
        r#"SELECT "file_unique_id" || ' ' || "stored_path" FROM "collected_items" WHERE "chat_id" = {ROOM} AND "message_id" = 7 ORDER BY "file_unique_id""#
      ))
      .await,
    [
      format!("a {}", folder.join("7-notes.txt").to_string_lossy()),
      format!("b {}", folder.join("7-2-notes.txt").to_string_lossy()),
    ]
  );
  assert_eq!(std::fs::read(folder.join("7-notes.txt")).unwrap(), b"first");
  assert_eq!(std::fs::read(folder.join("7-2-notes.txt")).unwrap(), b"second");
}

#[tokio::test]
async fn a_row_that_names_no_id_is_taken_by_the_first_file_of_its_name() {
  let (scratch, data, standing) = stood_holding(ROOM).await;

  scratch
    .run(
      r#"INSERT INTO "collected_items" ("chat_id", "message_id", "sender_name", "kind", "source", "collected_at")
         VALUES ($1, 8, 'tester', 'document', 'notes.txt', 0)"#,
      vec![ROOM.into()],
    )
    .await;
  handed(&standing, 8, &[file("a", "notes.txt", "text/plain", b"kept".to_vec())]).await;

  let stored = data.path().join(format!("collected/{ROOM}/8-notes.txt"));

  assert_eq!(
    scratch
      .texts(&format!(
        r#"SELECT "file_unique_id" || ' ' || "stored_path" FROM "collected_items" WHERE "chat_id" = {ROOM} AND "message_id" = 8"#
      ))
      .await,
    [format!("a {}", stored.to_string_lossy())]
  );
}

#[tokio::test]
async fn a_file_that_could_not_be_written_keeps_its_row_without_the_file_until_a_later_hand_over_keeps_it()
{
  let (scratch, data, standing) = stood_holding(ROOM).await;
  let blocker = unwritable(&data);

  handed(&standing, 6, &[file("1", "big.bin", "application/octet-stream", b"held".to_vec())]).await;

  let sql = format!(
    r#"SELECT COALESCE("stored_path", 'none') || ' | ' || COALESCE("summary", 'none') FROM "collected_items" WHERE "chat_id" = {ROOM} AND "message_id" = 6"#
  );
  let row = async || scratch.texts(&sql).await.remove(0);

  assert!(row().await.starts_with("none | not written: "), "{}", row().await);

  // The same file handed over again once it can be written fills the row that was left.
  std::fs::remove_file(&blocker).unwrap();
  let smaller =
    GatheredPatch::kept(vec![file("1", "big.bin", "application/octet-stream", b"fits".to_vec())]);

  standing.receiver.gathered(ROOM, 6, "road-a", &smaller).await.unwrap();

  let stored = data.path().join(format!("collected/{ROOM}/6-big.bin"));

  assert_eq!(row().await, format!("{} | none", stored.to_string_lossy()));
  assert_eq!(std::fs::read(&stored).unwrap(), b"fits");
}

#[tokio::test]
async fn a_voice_note_is_heard_before_its_send_and_kept_with_its_transcript() {
  let (scratch, _data, standing) = stood_holding(ROOM).await;

  standing.hearing.saying("Good morning, the backup finished.", Some(2.5));
  handed_text(&standing, 1, &ROADS.marks.voice, &[voice()]).await;

  assert_eq!(voice_row(&scratch, 1).await, "Good morning, the backup finished.|2.5|heard");
  assert_eq!(standing.hearing.asked().len(), 1);
  assert!(standing.hearing.asked()[0].to_string_lossy().ends_with("voice.oga"));

  let line = voice_line(&standing, 1).await;

  assert_eq!(line, format!("{}[audio:2.5s]{THEN}: Good morning, the backup finished.", voice_head(1)));

  let page = bmo_receiver::receiver::reads::latest(scratch.db(), ROOM, 1).await.unwrap();
  let shown = serde_json::to_value(&page[0]).unwrap();

  assert_eq!(shown["transcript"], "Good morning, the backup finished.");
  assert_eq!(shown["voiceSeconds"], 2.5);
  assert_eq!(shown["voiceState"], "heard");
}

#[tokio::test]
async fn a_voice_note_that_cannot_be_heard_is_one_line_saying_so() {
  let (scratch, _data, standing) = stood_holding(ROOM).await;

  standing.hearing.failing("the node is down");
  handed_text(&standing, 1, &ROADS.marks.voice, &[voice()]).await;

  assert_eq!(voice_row(&scratch, 1).await, "||failed");

  let line = voice_line(&standing, 1).await;

  assert_eq!(line, format!("{}[audio:?s]{THEN}:\n{}", voice_head(1), CHAT_ROUND.shape.voice_failed));
}

#[tokio::test]
async fn a_picture_with_no_caption_carries_its_note_and_path() {
  let (scratch, _data, standing) = stood_holding(ROOM).await;
  let picture = encoded(RgbImage::from_pixel(8, 8, Rgb([10, 200, 30])).into(), ImageFormat::Jpeg);

  scratch
    .run(r#"INSERT INTO "photo_chats" ("chat_id", "look") VALUES ($1, 1)"#, vec![ROOM.into()])
    .await;
  handed_text(&standing, 1, "", &[file("1", "photo.jpg", "image/jpeg", picture)]).await;

  let path = image_path(&scratch, 1).await;
  let line = line(&standing, 1).await;

  assert_eq!(line, format!("{}{THEN}:\nimage: {path}", head(1)));
}

// An album of ten received, one row a picture under its first message, reads as one line: a note for each picture,
// their number and the other messages it went out with (docs/pictures.md, 「Pictures received」).
#[tokio::test]
async fn a_received_album_of_ten_reads_as_one_line_with_every_picture_and_their_number() {
  let (scratch, _data, standing) = stood_holding(ROOM).await;
  let picture = encoded(RgbImage::from_pixel(8, 8, Rgb([10, 200, 30])).into(), ImageFormat::Jpeg);

  scratch
    .run(r#"INSERT INTO "photo_chats" ("chat_id", "look") VALUES ($1, 1)"#, vec![ROOM.into()])
    .await;
  for message_id in 500..510 {
    let mut one = inbound(ROOM, message_id, 55, "");

    one.album = Some(500);
    standing
      .receiver
      .attachment(
        &one,
        &carrying(),
        Room::default(),
        &[file("1", "photo.jpg", "image/jpeg", picture.clone())],
      )
      .await
      .unwrap();
  }

  let mut rows = vec![];
  for message_id in 500..510 {
    rows.push(
      rows::message(standing.receiver.db(), ROOM, message_id, "road-a")
        .await
        .unwrap()
        .unwrap(),
    );
  }
  let lines = Reading {
    receiver: &standing.receiver,
  }
  .lines(&rows)
  .await
  .unwrap();

  assert_eq!(lines.len(), 1, "{lines:?}");
  for message_id in 500..510 {
    assert!(lines[0].contains(&format!("{ROOM}/{message_id}.jpg")), "{}", lines[0]);
  }
  assert!(lines[0].starts_with(&format!("{}{THEN}:\n", head(500))), "{}", lines[0]);
  assert!(lines[0].contains("\nalbum: 10 pictures"), "{}", lines[0]);
}

// The room's message list the message tool reads answers an album of ten an agent sent as a received one: its one
// message holds every picture, and the album's number of pictures stands on it as on every message of the
// received one (docs/api.md, 「Messages」).
#[tokio::test]
async fn the_message_list_answers_an_agents_album_of_ten_and_a_received_one_with_every_picture_and_their_number()
 {
  let scratch = Scratch::new().await;
  let road = Arc::new(StandInChat::new("road-a").holding(&[ROOM]).canning(&[ChatCapability::Album]));
  let front = stood_on(&scratch, 55, vec![road]).await;
  let receiver = front.receiver();
  let root = DataRoot::new(front.data.path());
  let picture = encoded(RgbImage::from_pixel(8, 8, Rgb([10, 200, 30])).into(), ImageFormat::Jpeg);

  for message_id in 500..510 {
    let mut one = inbound(ROOM, message_id, 55, "");

    one.album = Some(500);
    receiver
      .attachment(
        &one,
        &carrying(),
        Room::default(),
        &[file("1", "photo.jpg", "image/jpeg", picture.clone())],
      )
      .await
      .unwrap();
  }

  let folder = root.collected().join(ROOM.to_string());
  std::fs::create_dir_all(&folder).unwrap();
  let pictures: Vec<Picture> = (0..10)
    .map(|place| {
      let path = folder.join(format!("drawing-{place}.jpg"));

      std::fs::write(&path, &picture).unwrap();
      Picture {
        url: path.to_string_lossy().into_owned(),
        label: None,
      }
    })
    .collect();
  let sends = Sends::new(receiver.clone(), None, None);
  photo(&Reach::whole_machine(), &sends, &root, ROOM, &pictures, None, Asking::Round)
    .await
    .unwrap();

  let (status, answer) = get(&front, &format!("/rooms/{ROOM}/messages?limit=50")).await;
  assert_eq!(status, StatusCode::OK, "{answer}");
  let items = answer["items"].as_array().unwrap();
  let received: Vec<&Value> = items.iter().filter(|item| item["album"] == json!(500)).collect();
  let sent = items.iter().find(|item| item["id"] == json!(900)).expect("the agent's album is listed");

  assert_eq!(received.len(), 10, "{answer}");
  for item in &received {
    assert_eq!(item["pictures"].as_array().unwrap().len(), 1, "{item}");
    assert_eq!(item["pictures"][0], item["imagePath"], "{item}");
    assert_eq!(item["albumPictures"], json!(10), "{item}");
  }
  let held: Vec<&str> =
    sent["pictures"].as_array().unwrap().iter().map(|one| one.as_str().unwrap()).collect();
  assert_eq!(held.len(), 10, "{sent}");
  assert_eq!(Some(held[0]), sent["imagePath"].as_str(), "{sent}");
  for (place, path) in held.iter().enumerate().skip(1) {
    assert!(path.ends_with(&format!("{ROOM}/900-{place}.jpg")), "{path}");
  }
  assert_eq!(sent["albumPictures"], json!(10), "the agent's album counts as the received one: {sent}");

  // The answer is the shape the client reads it as.
  let typed: Vec<receiver_client::Message> = serde_json::from_value(answer["items"].clone()).unwrap();
  assert_eq!(typed.iter().find(|message| message.id == 900).unwrap().album_pictures, Some(10));
}

#[tokio::test]
async fn a_picture_that_could_not_be_kept_says_it_was_not_stored() {
  let (scratch, data, standing) = stood_holding(ROOM).await;
  let path = data.path().join(format!("images/{ROOM}/2.jpg"));

  std::fs::create_dir_all(&path).unwrap();

  handed_text(&standing, 2, "", &[file("1", "photo.jpg", "image/jpeg", vec![0xff, 0xd8, 0xff, 0xd9])])
    .await;

  let line = line(&standing, 2).await;

  assert_eq!(image_path_or_none(&scratch, 2).await, String::new());
  assert_eq!(line, format!("{}{THEN}:\nimage: not stored", head(2)));
}

async fn image_path_or_none(scratch: &Scratch, message_id: i64) -> String {
  scratch
    .texts(&format!(
      r#"SELECT COALESCE("image_path", '') FROM "messages" WHERE "chat_id" = {ROOM} AND "message_id" = {message_id}"#
    ))
    .await
    .into_iter()
    .next()
    .unwrap_or_default()
}

#[tokio::test]
async fn a_file_and_a_voice_note_with_no_caption_carry_their_notes() {
  let (_scratch, _data, standing) = stood_holding(ROOM).await;

  handed_text(&standing, 3, "", &[file("1", "notes.txt", "text/plain", b"notes".to_vec())]).await;
  standing.hearing.saying("the backup finished", Some(2.5));
  handed_text(&standing, 4, "", &[voice()]).await;

  let file_line = line(&standing, 3).await;
  let voice_line = line(&standing, 4).await;

  assert!(file_line.starts_with(&format!("{}{THEN}:\nfile: ", head(3))), "{file_line}");
  assert!(file_line.ends_with("3-notes.txt"), "{file_line}");
  assert_eq!(voice_line, format!("{}[audio:2.5s]{THEN}: the backup finished", voice_head(4)));
}

#[tokio::test]
async fn a_text_message_is_unchanged() {
  let (_scratch, _data, standing) = stood_holding(ROOM).await;

  standing
    .receiver
    .message(&inbound(ROOM, 5, 55, "hello there"), &Context::default(), Room::default())
    .await
    .unwrap();

  let line = line(&standing, 5).await;

  assert_eq!(line, format!("{}{THEN}: hello there", head(5)));
}

#[tokio::test]
async fn a_message_that_carried_nothing_stays_empty() {
  let (_scratch, _data, standing) = stood_holding(ROOM).await;

  standing
    .receiver
    .message(&inbound(ROOM, 6, 55, ""), &Context::default(), Room::default())
    .await
    .unwrap();

  let line = line(&standing, 6).await;

  assert_eq!(line, format!("{}{THEN}:", head(6)));
}

#[tokio::test]
async fn a_file_that_could_not_be_written_says_it_was_not_stored() {
  let (_scratch, data, standing) = stood_holding(ROOM).await;

  unwritable(&data);
  handed_text(&standing, 7, "", &[file("1", "big.bin", "application/octet-stream", b"held".to_vec())])
    .await;

  let line = line(&standing, 7).await;

  assert_eq!(line, format!("{}{THEN}:\nfile: big.bin not stored", head(7)));
}

#[tokio::test]
async fn the_room_files_words_name_are_the_message_files_and_pictures_of_that_room_alone() {
  let (scratch, data, standing) = stood_holding(ROOM).await;
  let sheet = file("1", "Quarterly plan é.xlsx", "application/vnd.ms-excel", b"sheet".to_vec());
  let picture = encoded(RgbImage::from_pixel(8, 8, Rgb([9, 9, 9])).into(), ImageFormat::Png);

  handed(&standing, 20, &[sheet]).await;
  handed(&standing, 21, &[file("1", "p.png", "image/png", picture)]).await;
  handed(
    &standing,
    22,
    &[file("1", "unnamed.pptx", "application/vnd.ms-powerpoint", b"deck".to_vec())],
  )
  .await;

  let stored = data
    .path()
    .join(format!("collected/{ROOM}/20-Quarterly plan é.xlsx"))
    .display()
    .to_string();
  let pictured = image_path(&scratch, 21).await;
  let unkept = data.path().join(format!("collected/{ROOM}/gone.xlsx")).display().to_string();
  let words = format!("[attached file saved at {stored}]\n[picture at {pictured}]\n[file at {unkept}]");
  let db = standing.receiver.db();
  let mut expected = vec![stored.clone(), pictured.clone()];

  expected.sort();
  assert_eq!(bmo_receiver::receiver::files::named_in(db, ROOM, &words).await.unwrap(), expected);
  assert!(bmo_receiver::receiver::files::named_in(db, ROOM - 1, &words).await.unwrap().is_empty());
}

//! The sends a message's files go as (docs/receiver.md, 「Words from the console」): one album where the road
//! takes albums and no larger than the number its dialect gives one, each file on its own where it takes
//! none, the caption standing once, and every send carrying the files stood in it, named and weighed, so a
//! refusal says which did not go and how large each one was, each size standing with its own file.

use bmo_chat_client::{AlbumItem, ChatSend, FileBody, FileItem};
use bmo_receiver::roads::providers::{FileSend, Takes, Weighed, file_sends};
use receiver_client::UnsentFile;

fn file(name: &str, mime: &str) -> FileItem {
  FileItem {
    name: name.to_owned(),
    mime: mime.to_owned(),
    bytes: FileBody::Inline(vec![1, 2, 3]),
  }
}

// One file as the carry hands it: measured where the bytes could be read, unmeasured where they could not.
fn weighed(name: &str, mime: &str, bytes: Option<u64>) -> Weighed {
  Weighed {
    item: file(name, mime),
    bytes,
  }
}

fn takes(album: bool, most: Option<u64>, audio: bool, document: bool) -> Takes {
  Takes {
    album,
    album_photos: most,
    audio,
    document,
  }
}

fn names(sent: &FileSend) -> Vec<String> {
  sent.files.iter().map(|one| one.name.clone()).collect()
}

#[test]
fn pictures_and_videos_stand_as_one_album_and_sounds_as_another() {
  let sends = file_sends(
    &[
      weighed("one.png", "image/png", None),
      weighed("clip.mp4", "video/mp4", None),
      weighed("said.mp3", "audio/mpeg", None),
    ],
    "",
    None,
    takes(true, None, true, true),
  );

  assert_eq!(sends.len(), 2, "one album of pictures and videos, one of sounds");
  let ChatSend::Album { items, caption } = &sends[0].send else {
    panic!("the pictures and the video stand as an album: {:?}", sends[0].send);
  };
  assert_eq!(items.len(), 2);
  assert!(caption.is_none());
  let ChatSend::Album { items, .. } = &sends[1].send else {
    panic!("the sound stands as an album of its own: {:?}", sends[1].send);
  };
  assert_eq!(items.len(), 1);
  assert_eq!(names(&sends[0]), vec!["one.png", "clip.mp4"]);
  assert_eq!(names(&sends[1]), vec!["said.mp3"]);
}

#[test]
fn a_document_stands_on_its_own_among_the_albums() {
  let sends = file_sends(
    &[weighed("one.png", "image/png", None), weighed("notes.txt", "text/plain", None)],
    "",
    None,
    takes(true, None, true, true),
  );

  assert_eq!(sends.len(), 2);
  assert!(matches!(sends[0].send, ChatSend::Album { .. }));
  assert!(matches!(sends[1].send, ChatSend::Document { .. }));
  assert_eq!(names(&sends[1]), vec!["notes.txt"]);
}

#[test]
fn an_album_is_divided_at_the_number_the_dialect_gives_one() {
  let many: Vec<Weighed> = (0..11).map(|at| weighed(&format!("p{at}.png"), "image/png", None)).collect();
  let sends = file_sends(&many, "ten and one", None, takes(true, Some(10), true, true));

  assert_eq!(sends.len(), 2, "the eleventh picture opens a second album");
  let ChatSend::Album { items, caption } = &sends[0].send else {
    panic!("the first part is an album: {:?}", sends[0].send);
  };
  assert_eq!(items.len(), 10);
  assert_eq!(caption.as_deref(), Some("ten and one"), "the words stand once, on the first part");
  let ChatSend::Album { items, caption } = &sends[1].send else {
    panic!("the second part is an album: {:?}", sends[1].send);
  };
  assert_eq!(items.len(), 1);
  assert!(caption.is_none(), "the words are not said twice");
}

#[test]
fn an_album_the_dialect_gives_one_file_to_goes_one_at_a_time() {
  let sends = file_sends(
    &[weighed("one.png", "image/png", None), weighed("two.png", "image/png", None)],
    "two looks",
    None,
    takes(true, Some(1), true, true),
  );

  assert_eq!(sends.len(), 2, "one picture per message, in the order they were given");
  let ChatSend::Album { items, caption } = &sends[0].send else {
    panic!("an album of one")
  };
  assert_eq!(items.len(), 1);
  assert_eq!(caption.as_deref(), Some("two looks"), "the words stand once, on the first");
  let ChatSend::Album { items, caption } = &sends[1].send else {
    panic!("an album of one")
  };
  assert_eq!(items.len(), 1);
  assert!(caption.is_none(), "the words are not said twice");
  assert_eq!(names(&sends[1]), vec!["two.png"]);
}

#[test]
fn a_picture_and_a_sound_go_one_after_another_where_the_road_takes_no_album() {
  let sends = file_sends(
    &[
      weighed("one.png", "image/png", None),
      weighed("said.ogg", "audio/ogg", None),
      weighed("notes.txt", "text/plain", None),
    ],
    "",
    None,
    takes(false, None, true, true),
  );

  assert_eq!(sends.len(), 3, "each file goes as a send of its own, and none twice");
  assert!(
    matches!(sends[0].send, ChatSend::Document { .. }),
    "a picture of bytes goes as a document"
  );
  assert!(
    matches!(sends[1].send, ChatSend::Audio { .. }),
    "a sound takes the sound send the road has"
  );
  assert!(matches!(sends[2].send, ChatSend::Document { .. }));
  assert_eq!(names(&sends[0]), vec!["one.png"]);
}

#[test]
fn a_sound_goes_as_a_document_where_the_road_has_no_sound_send() {
  let sends =
    file_sends(&[weighed("said.mp3", "audio/mpeg", None)], "", None, takes(false, None, false, true));

  assert!(matches!(sends[0].send, ChatSend::Document { .. }));
}

#[test]
fn a_file_the_road_has_no_shape_for_is_offered_as_an_album_of_one() {
  let sends =
    file_sends(&[weighed("one.png", "image/png", None)], "", None, takes(false, None, false, false));

  // Nothing is dropped for want of a shape: the road's own refusal, naming the verb it lacks, is what the person
  // is told, and the file is named with it.
  assert!(matches!(sends[0].send, ChatSend::Album { .. }));
  assert_eq!(names(&sends[0]), vec!["one.png"]);
}

#[test]
fn the_caption_stands_on_the_first_send_that_takes_one() {
  let sends =
    file_sends(&[weighed("one.png", "image/png", None)], "a look", None, takes(true, None, true, true));

  assert_eq!(sends.len(), 1);
  let ChatSend::Album { caption, .. } = &sends[0].send else { panic!("an album") };
  assert_eq!(caption.as_deref(), Some("a look"));
}

#[test]
fn words_too_long_for_a_caption_go_ahead_of_the_files_as_words() {
  let sends = file_sends(
    &[weighed("one.png", "image/png", None)],
    &"x".repeat(40),
    Some(20),
    takes(true, None, true, true),
  );

  assert_eq!(sends.len(), 2);
  assert!(matches!(sends[0].send, ChatSend::Text { .. }), "the words go first, as words");
  let ChatSend::Album { caption, .. } = &sends[1].send else { panic!("an album") };
  assert!(caption.is_none());
}

#[test]
fn words_stand_ahead_where_the_files_go_one_by_one_and_none_takes_a_caption() {
  let sends = file_sends(
    &[weighed("notes.txt", "text/plain", None), weighed("said.mp3", "audio/mpeg", None)],
    "two files",
    None,
    takes(false, None, true, true),
  );

  assert_eq!(sends.len(), 3, "the words go ahead as their own send");
  assert!(matches!(sends[0].send, ChatSend::Text { .. }));
  assert!(matches!(sends[1].send, ChatSend::Document { .. }));
  assert!(matches!(sends[2].send, ChatSend::Audio { .. }));
}

#[test]
fn two_files_of_one_name_carry_their_own_sizes() {
  let sends = file_sends(
    &[weighed("look.png", "image/png", Some(7)), weighed("look.png", "image/png", Some(11))],
    "",
    None,
    takes(true, None, false, false),
  );

  assert_eq!(sends.len(), 1, "the two pictures of one name stand in one album");
  assert_eq!(
    sends[0].files,
    vec![
      UnsentFile {
        name: "look.png".to_owned(),
        bytes: Some(7),
      },
      UnsentFile {
        name: "look.png".to_owned(),
        bytes: Some(11),
      },
    ],
    "each file keeps the size it was weighed at, not the last one's stood under the name they share"
  );
}

#[test]
fn an_album_of_one_picture_keeps_the_picture_as_a_file_item() {
  let sends =
    file_sends(&[weighed("one.png", "image/png", None)], "", None, takes(true, Some(10), true, true));
  let ChatSend::Album { items, .. } = &sends[0].send else { panic!("an album") };

  let first = items.first().expect("the album holds the picture");

  assert!(matches!(first, AlbumItem::File(FileItem { name, .. }) if name == "one.png"));
}

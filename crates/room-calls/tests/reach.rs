//! How far a caller reaches on this machine, and what its paths are answered with
//! (docs/room-files.md, 「Tools that take a path」).

use std::path::PathBuf;

use bmo_chat_client::FileBody;
use room_calls::reach::Reach;

struct Scratch(PathBuf);

impl Scratch {
  fn new(name: &str) -> Self {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("reach-{name}"));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(path.join("own")).unwrap();

    Self(path)
  }

  fn own(&self) -> PathBuf {
    self.0.join("own")
  }

  fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
    let path = self.0.join(name);

    std::fs::write(&path, bytes).unwrap();

    path
  }
}

impl Drop for Scratch {
  fn drop(&mut self) {
    let _ = std::fs::remove_dir_all(&self.0);
  }
}

fn text(path: &std::path::Path) -> String {
  path.to_string_lossy().into_owned()
}

#[test]
fn a_path_beyond_the_ground_is_refused_without_saying_whether_it_stands() {
  let scratch = Scratch::new("outside");
  let held = scratch.write("held.txt", b"the owner's file");
  let ground = Reach::own(vec![scratch.own()]);

  let missing = ground.read(&text(&scratch.0.join("absent.txt"))).expect_err("nothing outside reads");
  let present = ground.read(&text(&held)).expect_err("so is no standing file");

  assert_eq!(missing.kind(), std::io::ErrorKind::PermissionDenied);
  assert_eq!(present.kind(), missing.kind(), "the two are told apart by nothing");
}

#[test]
fn nothing_leads_out_of_the_ground() {
  let scratch = Scratch::new("ways");
  let held = scratch.write("held.txt", b"the owner's file");
  let link = scratch.own().join("looks-inside.txt");
  std::os::unix::fs::symlink(&held, &link).unwrap();
  let ground = Reach::own(vec![scratch.own()]);

  for way in [link, scratch.own().join("..").join("held.txt"), held.clone()] {
    let why = ground.read(&text(&way)).expect_err("no way out reads");

    assert_eq!(why.kind(), std::io::ErrorKind::PermissionDenied, "{}", way.display());
  }

  assert_eq!(std::fs::read(&held).unwrap(), b"the owner's file", "nothing was read through the link");
}

#[test]
fn a_file_of_the_callers_own_folder_is_read_and_carried() {
  let scratch = Scratch::new("own");
  let kept = scratch.write("own/kept.txt", b"twelve bytes!!");
  let ground = Reach::own(vec![scratch.own()]);

  assert_eq!(ground.read(&text(&kept)).unwrap(), b"twelve bytes!!");

  let FileBody::Inline(bytes) = ground.carried(&text(&kept)).unwrap() else {
    panic!("a caller reaching only its folders carries the bytes it opened");
  };

  assert_eq!(bytes, b"twelve bytes!!");
}

#[test]
fn a_caller_keeping_the_machine_whole_reaches_every_path_and_streams_from_the_disk() {
  let scratch = Scratch::new("machine");
  let held = scratch.write("held.txt", b"the owner's file");
  let ground = Reach::whole_machine();

  assert!(ground.keeps_machine());
  assert_eq!(ground.read(&text(&held)).unwrap(), b"the owner's file");
  assert!(
    matches!(ground.carried(&text(&held)).unwrap(), FileBody::Stored(file) if file.path() == held),
    "a send that may reach the machine carries the file from its disk, not from memory"
  );
}

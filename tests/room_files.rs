//! What a room keeps stays in that room (docs/room-files.md).

use std::fs::Permissions;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use bmo_chat_client::{FileBody, MessageFile};
use tempfile::tempdir;

use bmo_receiver::data_root::DataRoot;
use bmo_receiver::receiver::files::Handed;
use bmo_receiver::receiver::incoming::Arriving;
use bmo_receiver::verbs::room_files::{Asking, room_file_refusal};

#[test]
fn a_rooms_file_leaves_its_room_on_the_owners_word_alone_and_never_out_of_a_job() {
  let data = tempdir().unwrap();
  let stores = vec![data.path().join("collected")];
  let kept = data.path().join("collected").join("-100").join("7-report.pdf");

  std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
  std::fs::write(&kept, b"pdf").unwrap();

  let path = kept.to_string_lossy().into_owned();

  assert_eq!(room_file_refusal(&path, -100, &stores, Asking::Round), None);
  assert!(
    room_file_refusal(&path, 42, &stores, Asking::Round)
      .unwrap()
      .contains("is kept for room -100")
  );
  assert!(
    room_file_refusal(&path, -100, &stores, Asking::Job)
      .unwrap()
      .contains("room -100 keeps, and a job sends none")
  );
  assert_eq!(room_file_refusal(&path, 42, &stores, Asking::Owner), None);
  assert_eq!(room_file_refusal("/tmp/elsewhere.png", 42, &stores, Asking::Job), None);
}

// A kept file as merged storage leaves it: no write bit, and one more name for the same inode.
fn merged(folder: &Path) -> (PathBuf, PathBuf) {
  let (path, other) = (folder.join("kept"), folder.join("other"));

  std::fs::write(&path, b"old").unwrap();
  std::fs::set_permissions(&path, Permissions::from_mode(0o444)).unwrap();
  std::fs::hard_link(&path, &other).unwrap();

  (path, other)
}

fn replaced(folder: &Path, path: &Path, other: &Path) {
  assert_eq!(std::fs::read(path).unwrap(), b"new");
  assert_eq!(std::fs::read(other).unwrap(), b"old");
  assert_eq!(std::fs::read_dir(folder).unwrap().count(), 2);
}

fn mode(path: &Path) -> u32 {
  std::fs::metadata(path).unwrap().permissions().mode()
}

#[tokio::test]
async fn a_file_filed_over_a_merged_one_leaves_its_other_name_as_it_was() {
  let data = tempdir().unwrap();
  let spool = data.path().join("spool");
  let held = spool.join("arrived");
  let senders = data.path().join("senders");

  std::fs::create_dir(&spool).unwrap();
  std::fs::write(&held, b"new").unwrap();
  std::fs::write(&senders, b"new").unwrap();

  let usual = mode(&held);
  let spooled = std::fs::metadata(&held).unwrap().ino();

  std::fs::set_permissions(&senders, Permissions::from_mode(0o400)).unwrap();

  let arrived = |bytes: FileBody| MessageFile {
    id: "1".into(),
    name: "kept".into(),
    mime: "application/pdf".into(),
    bytes,
    kind: None,
  };
  let cases = [
    ("bytes", arrived(b"new".to_vec().into())),
    ("linked", arrived(FileBody::stored(held))),
    ("copied", arrived(FileBody::stored(senders))),
  ];

  for (case, file) in cases {
    let folder = data.path().join(case);

    std::fs::create_dir(&folder).unwrap();

    let (path, other) = merged(&folder);

    file.filed_at(&path, &spool).await.unwrap();

    replaced(&folder, &path, &other);
    assert_eq!(mode(&path), usual, "{case}");
    assert_eq!(std::fs::metadata(&path).unwrap().ino() == spooled, case == "linked", "{case}");

    // Again, as a spool file already stands there under its own inode.
    file.filed_at(&path, &spool).await.unwrap();

    replaced(&folder, &path, &other);
  }
}

#[tokio::test]
async fn a_forms_file_filed_over_a_merged_one_leaves_its_other_name_as_it_was() {
  let data = tempdir().unwrap();
  let root = DataRoot::new(data.path());
  let folder = data.path().join("filed");

  std::fs::create_dir(&folder).unwrap();

  let (path, other) = merged(&folder);
  let mut arriving = Arriving::begun(&root).await.unwrap();

  arriving.taken(b"new").await.unwrap();

  let file = arriving.done("kept".into(), "application/pdf".into()).await.unwrap();

  file.filed_at(&path, &root.spool()).await.unwrap();
  replaced(&folder, &path, &other);
  // Under `incoming/` and where it is filed.
  assert_eq!(std::fs::metadata(&path).unwrap().nlink(), 2);

  file.filed_at(&path, &root.spool()).await.unwrap();
  replaced(&folder, &path, &other);
}

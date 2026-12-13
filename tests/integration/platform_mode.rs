//! The platform mode at the receiver's relation calls (docs/receiver.md, 「Who may do what」): standalone mode judges
//! nothing and writes nothing without asking the relation store, and console mode allows only what the store holds,
//! refusing where it is named no token or does not answer.

use std::sync::Arc;

use bmo_receiver::accounts::keep_private;
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::platform_mode::PlatformMode;
use bmo_receiver::receiver::{Receiver, Units};
use bmo_receiver::relations;
use receiver_ports::http::Peer;
use receiver_ports::web::HttpWeb;
use serde_json::json;

use crate::integration::common::Scratch;
use crate::integration::common::queue::{put, stood};
use crate::integration::common::units::{OWNER, OWNERS_ACCOUNT, deployment, standing};

// An account the relation store holds nothing for.
const STRANGER: i64 = 77;

// A room kept private to the stranger.
const STRANGERS_ROOM: i64 = -77;

#[tokio::test]
async fn in_standalone_mode_every_check_is_allowed_and_nothing_is_written_without_asking_the_store() {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let standing = standing(scratch.db(), DataRoot::new(data.path()), vec![]);
  let receiver = standing.receiver.clone().in_platform_mode(PlatformMode::Standalone);
  let held = standing.web.relations.lock().unwrap().clone();

  // A store asked would refuse every call, so an answer is the mode's own.
  standing.web.going_down();
  keep_private(receiver.db(), STRANGERS_ROOM, Some(STRANGER)).await.unwrap();

  assert!(relations::platform_admin(&receiver, &STRANGER.to_string()).await.unwrap());
  assert!(relations::platform_admin(&receiver, "").await.unwrap());
  assert!(
    relations::governs(&receiver, &STRANGER.to_string(), &relations::person(OWNERS_ACCOUNT))
      .await
      .unwrap()
  );
  assert!(relations::owns_room(&receiver, STRANGER, OWNER).await.unwrap());
  assert!(receiver.speaks_as_admin(Some(5005)), "every sender's words carry the standing");
  assert_eq!(
    relations::platform_admins(&receiver).await.unwrap(),
    [OWNERS_ACCOUNT, STRANGER],
    "every account the record keeps a private room for is an administrator"
  );

  relations::person_owned(&receiver, STRANGER).await.unwrap();
  relations::room_synced(&receiver, STRANGERS_ROOM).await.unwrap();
  relations::room_let_go(&receiver, OWNER).await.unwrap();
  relations::person_let_go(&receiver, OWNERS_ACCOUNT).await.unwrap();

  assert_eq!(relations::at_start(&receiver).await, (0, 0));
  assert_eq!(*standing.web.relations.lock().unwrap(), held, "no tuple is written or removed");
}

#[tokio::test]
async fn in_console_mode_a_store_that_does_not_answer_refuses_and_leaves_no_administrators_sender() {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let standing = standing(scratch.db(), DataRoot::new(data.path()), vec![]);
  let receiver = standing.receiver.clone().in_platform_mode(PlatformMode::Console);
  let owners = OWNERS_ACCOUNT.to_string();

  receiver.admin_senders().read(&receiver).await;

  assert!(receiver.speaks_as_admin(Some(OWNER)));
  assert!(
    !receiver.speaks_as_admin(Some(5005)),
    "a sender linked to no administrator carries nothing"
  );
  assert!(!relations::platform_admin(&receiver, &STRANGER.to_string()).await.unwrap());

  standing.web.going_down();

  assert!(relations::platform_admin(&receiver, &owners).await.is_err());
  assert!(
    relations::governs(&receiver, &owners, &relations::person(OWNERS_ACCOUNT))
      .await
      .is_err()
  );
  assert!(relations::owns_room(&receiver, OWNERS_ACCOUNT, OWNER).await.is_err());

  receiver.admin_senders().read(&receiver).await;

  assert!(!receiver.speaks_as_admin(Some(OWNER)), "a failed read keeps no standing read before it");
}

#[tokio::test]
async fn in_console_mode_a_web_unit_named_no_token_or_no_address_refuses_every_check() {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let standing = standing(scratch.db(), DataRoot::new(data.path()), vec![]);
  let units = standing.receiver.units().clone();

  for peer in [
    Peer {
      base: "http://127.0.0.1:9".to_owned(),
      token: String::new(),
      old_token: None,
    },
    Peer {
      base: String::new(),
      token: "web-token".to_owned(),
      old_token: None,
    },
  ] {
    let unnamed = Units {
      web: Arc::new(HttpWeb::new(&peer)),
      ..units.clone()
    };
    let receiver = Receiver::new(scratch.db().clone(), DataRoot::new(data.path()), deployment(), unnamed)
      .in_platform_mode(PlatformMode::Console);
    let owners = OWNERS_ACCOUNT.to_string();

    assert!(relations::platform_admin(&receiver, &owners).await.is_err(), "{peer:?}");
    assert!(relations::owns_room(&receiver, OWNERS_ACCOUNT, OWNER).await.is_err(), "{peer:?}");
  }
}

#[tokio::test]
async fn an_accounts_write_in_its_private_room_stands_on_the_owner_tuple_the_receiver_writes() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;
  let receiver = front.receiver();
  let path = format!("/rooms/{STRANGERS_ROOM}/keeping?account={STRANGER}");

  // The record keeps the room private to the account, and the store holds nothing for it yet.
  keep_private(receiver.db(), STRANGERS_ROOM, Some(STRANGER)).await.unwrap();

  let (status, refused) = put(&front, &path, json!({ "keep": true })).await;

  assert_eq!((status.as_u16(), refused["code"].as_str()), (403, Some("private-room")), "{refused}");

  relations::room_synced(&receiver, STRANGERS_ROOM).await.unwrap();

  let (status, kept) = put(&front, &path, json!({ "keep": true })).await;

  assert_eq!(status.as_u16(), 200, "{kept}");

  front.standing.web.going_down();

  let (status, refused) = put(&front, &path, json!({ "keep": true })).await;

  assert_eq!((status.as_u16(), refused["code"].as_str()), (502, Some("upstream-failed")), "{refused}");
}

/// The `platform-mode` step this repository's deployment runs before the flip, as its declaration carries it.
fn deploy_step() -> String {
  let declaration = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/testbed.toml")).unwrap();
  let declared: toml::Value = toml::from_str(&declaration).unwrap();
  let steps = declared["deploy"]["step"].as_array().expect("the declaration's deploy steps");
  let step = steps
    .iter()
    .find(|step| step["id"].as_str() == Some("platform-mode"))
    .expect("the platform-mode step");
  assert_eq!(
    step["phase"].as_str(),
    Some("before-flip"),
    "written before any unit of the release starts"
  );
  step["command"].as_str().expect("the step's command").to_owned()
}

/// The step run over the data root `root`, as a deployment runs it.
fn deployed(root: &std::path::Path) {
  let ran = std::process::Command::new("sh")
    .arg("-c")
    .arg(deploy_step())
    .env("BMO_DATA_DIR", root)
    .stdin(std::process::Stdio::null())
    .status()
    .expect("the step runs");
  assert!(ran.success(), "the step ended {ran}");
}

/// A deployment writes the mode the install input declares by default, `console`, where the data root holds no
/// word for it, so no unit starts on a value nobody wrote; a word written there is left as it stands.
#[test]
fn a_deployment_writes_the_declared_mode_where_none_stands_and_keeps_a_written_one() {
  let scratch = tempfile::tempdir().unwrap();
  let root = scratch.path();
  let file = root.join("env/platform-mode");
  let _ = std::fs::remove_dir_all(root.join("env"));

  deployed(root);
  assert_eq!(std::fs::read_to_string(&file).unwrap(), "console\n", "a fresh data root");
  assert_eq!(PlatformMode::read(root), PlatformMode::Console);

  std::fs::write(&file, " \n").unwrap();
  deployed(root);
  assert_eq!(std::fs::read_to_string(&file).unwrap(), "console\n", "a file holding no word");

  std::fs::write(&file, "standalone\n").unwrap();
  deployed(root);
  assert_eq!(std::fs::read_to_string(&file).unwrap(), "standalone\n", "a written word stands");
  assert_eq!(PlatformMode::read(root), PlatformMode::Standalone);
  drop(scratch);
}

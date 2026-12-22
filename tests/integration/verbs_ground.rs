//! The ground a send's path is judged against (docs/room-files.md, 「Tools that take a path」): the folders kept
//! for the account the sender's supervisor acts as, the machine whole for the account that keeps it, and the one
//! sentence for a path beyond that ground, standing or not. The refusal of a file another room keeps stays as it
//! was, naming the room it is kept for.

use std::io::Cursor;
use std::sync::Arc;

use axum::http::StatusCode;
use bmo_chat_client::ChatCapability;
use serde_json::json;
use tempfile::tempdir;

use receiver_ports::agency::Agent;

use bmo_receiver::chat::conversation::HeardMessage;
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::verbs::VerbError;
use bmo_receiver::verbs::messages::{Picture, SendFile, file, photo};
use bmo_receiver::verbs::room_files::Asking;
use bmo_receiver::verbs::sends::Sends;
use room_calls::reach::{OUTSIDE, Reach};
use room_calls::sends::{Act, Asked, Asker, FileInput, FileToSend};

use crate::integration::common::Scratch;
use crate::integration::common::queue::{Front, post, stood_on};
use crate::integration::common::units::{AGENT, OWNER, OWNERS_ACCOUNT, StandInChat, standing};

const ROOM: i64 = -410;
const OTHER: i64 = -411;
const ACCOUNT: i64 = 88;
const OUTSIDER: &str = "agent-z";

// A receiver over a scratch database and a data root of the test's own, on a road that performs the sends named.
async fn stood(
  verbs: &[ChatCapability],
) -> (Scratch, Arc<StandInChat>, DataRoot, tempfile::TempDir, Sends) {
  let scratch = Scratch::new().await;
  let data = tempdir().unwrap();
  let root = DataRoot::new(data.path());
  let road = Arc::new(StandInChat::new("road-a").holding(&[ROOM, OTHER]).canning(verbs));
  let standing = standing(scratch.db(), root.clone(), [road.clone()].to_vec());
  let sends = Sends::new(standing.receiver.clone(), None, None);

  (scratch, road, root, data, sends)
}

// The ground of an account standing in `ROOM` alone: a home of the test's own and the room's three folders.
fn ground(root: &DataRoot, home: &std::path::Path) -> Reach {
  Reach::own(vec![
    home.to_path_buf(),
    root.collected().join(ROOM.to_string()),
    root.images().join(ROOM.to_string()),
    root.outbox(ROOM),
  ])
}

// One file asked for a send.
fn one(path: &std::path::Path) -> Vec<SendFile> {
  [SendFile {
    path: path.to_string_lossy().into_owned(),
    name: None,
  }]
  .to_vec()
}

fn wrote(path: &std::path::Path, bytes: &[u8]) -> std::path::PathBuf {
  std::fs::create_dir_all(path.parent().unwrap()).unwrap();
  std::fs::write(path, bytes).unwrap();

  path.to_path_buf()
}

fn png() -> Vec<u8> {
  let mut out = Cursor::new(Vec::new());

  image::RgbImage::from_pixel(8, 8, image::Rgb([10, 200, 30]))
    .write_to(&mut out, image::ImageFormat::Png)
    .unwrap();
  out.into_inner()
}

// The refusal a path beyond the caller's ground is answered, whether it stands, does not stand, or runs out
// through a link.
fn outside() -> String {
  format!("path-outside: {OUTSIDE}")
}

#[tokio::test]
async fn a_caller_keeping_the_machine_whole_sends_a_file_from_anywhere_on_it() {
  let (_scratch, road, root, data, sends) = stood(&[ChatCapability::Document]).await;
  let held = wrote(&data.path().join("owner/notes.pdf"), b"pdf");

  let lines = file(&Reach::whole_machine(), &sends, &root, ROOM, &one(&held), None, Asking::Round).await;

  assert_eq!(lines.unwrap(), [format!("sent notes.pdf to chat {ROOM}")]);
  assert_eq!(
    road.streamed(),
    [held],
    "a send that may reach the machine carries the file from its disk, not through memory"
  );
}

// A file kept in the sender's own room goes, and the same name kept for another room is refused by the room
// rule, which says the room it is kept for and is judged before the ground.
#[tokio::test]
async fn an_accounts_own_room_file_goes_and_another_rooms_is_named_by_its_room() {
  let (_scratch, road, root, _data, sends) = stood(&[ChatCapability::Document]).await;
  let home = tempdir().unwrap();
  let reach = ground(&root, home.path());
  let own = wrote(&root.collected().join(ROOM.to_string()).join("report.pdf"), b"mine");
  let foreign = wrote(&root.collected().join(OTHER.to_string()).join("report.pdf"), b"theirs");

  let lines = file(&reach, &sends, &root, ROOM, &one(&own), None, Asking::Round).await;

  assert_eq!(lines.unwrap(), [format!("sent report.pdf to chat {ROOM}")]);
  assert!(
    road.streamed().is_empty(),
    "a caller reaching its own folders carries the bytes it opened"
  );

  let Err(VerbError::Refused(why)) =
    file(&reach, &sends, &root, ROOM, &one(&foreign), None, Asking::Round).await
  else {
    panic!("the file stands in another room's folder");
  };

  assert!(why.contains(&format!("is kept for room {OTHER}")), "{why}");
}

// A file of the caller's own home goes; a file of the owner's is refused in the one sentence whether it stands
// or not, and so is a link laid inside the ground that leads to it.
#[tokio::test]
async fn an_accounts_own_home_goes_and_the_owners_file_is_refused_alike_whether_it_stands() {
  let (_scratch, _road, root, data, sends) = stood(&[ChatCapability::Document]).await;
  let home = tempdir().unwrap();
  let reach = ground(&root, home.path());
  let own = wrote(&home.path().join("draft.pdf"), b"mine");
  let owner = wrote(&data.path().join("owner/private.pdf"), b"the owner's");
  let absent = data.path().join("owner/absent.pdf");
  let link = home.path().join("looks-mine.pdf");

  std::os::unix::fs::symlink(&owner, &link).unwrap();

  assert_eq!(
    file(&reach, &sends, &root, ROOM, &one(&own), None, Asking::Round).await.unwrap(),
    [format!("sent draft.pdf to chat {ROOM}")]
  );

  for named in [owner, absent, link] {
    let Err(VerbError::Refused(why)) =
      file(&reach, &sends, &root, ROOM, &one(&named), None, Asking::Round).await
    else {
      panic!("{} is beyond the caller's ground", named.display());
    };

    assert_eq!(why, outside(), "{why}");
  }
}

// A picture laid in the room's own outbox, where a tool lays what it just made, goes, and a picture standing
// elsewhere under the same data root is refused: the deployment's folders are no caller's ground.
#[tokio::test]
async fn a_picture_of_the_rooms_own_outbox_goes_and_the_deployments_folder_does_not() {
  let (_scratch, _road, root, _data, sends) = stood(&[ChatCapability::Album]).await;
  let home = tempdir().unwrap();
  let reach = ground(&root, home.path());
  let drawn = wrote(&root.outbox(ROOM).join("paint.png"), &png());
  let kept = wrote(&root.incoming().join("form.png"), &png());

  assert_eq!(picture(&reach, &sends, &root, &drawn).await.unwrap(), ["sent".to_owned()].to_vec());

  let Err(VerbError::Refused(why)) = picture(&reach, &sends, &root, &kept).await else {
    panic!("the folder a console form stands in is none of the caller's");
  };
  assert_eq!(why, outside());
}

// One picture of this machine asked for a send.
async fn picture(
  reach: &Reach,
  sends: &Sends,
  root: &DataRoot,
  path: &std::path::Path,
) -> Result<Vec<String>, VerbError> {
  let pictures = [Picture {
    url: path.to_string_lossy().into_owned(),
    label: None,
  }]
  .to_vec();

  photo(reach, sends, root, ROOM, &pictures, None, Asking::Round).await
}

// The reach of a send is judged by the account the supervisor it names acts as, as the acting-account route
// answers it: the folders of that account for a call naming one, and nowhere at all for a name the agency does
// not register.
#[tokio::test]
async fn a_send_is_judged_by_the_account_the_supervisor_it_names_acts_as() {
  let scratch = Scratch::new().await;
  let home = tempdir().unwrap();
  let elsewhere = tempdir().unwrap();
  let road = Arc::new(StandInChat::new("road-a").holding(&[ROOM]).canning(&[ChatCapability::Document]));
  let front = stood_on(&scratch, OWNER, [road.clone()].to_vec()).await;

  front.standing.agency.registering([owned(AGENT, ACCOUNT)].to_vec());
  front.standing.agency.grounding(ACCOUNT, &[home.path()]);
  front.standing.web.admin("1".to_owned());
  front.standing.web.admin("1".to_owned());

  let mine = wrote(&home.path().join("notes.txt"), b"mine");
  let owner = wrote(&elsewhere.path().join("private.txt"), b"the owner's");

  let (status, answer) = sent(&front, AGENT, &mine).await;

  assert_eq!(status, StatusCode::OK, "{answer}");
  assert_eq!(
    answer["lines"],
    json!([format!("sent notes.txt to chat {ROOM}")]),
    "a file of the account's own ground goes as the send of its supervisor"
  );
  assert_eq!(road.sent().len(), 1);

  for (named, who) in [(owner, AGENT), (mine, OUTSIDER)] {
    let (_, answer) = sent(&front, who, &named).await;
    let refused = answer["refusal"].as_str().unwrap_or_default();

    assert!(
      if who == AGENT {
        refused == outside()
      } else {
        refused.contains("registers no supervisor")
      },
      "{answer}"
    );
  }

  assert_eq!(road.sent().len(), 1, "nothing beyond the file of its own ground went");
}

// The supervisor registered under the owner account given.
fn owned(name: &str, account: i64) -> Agent {
  let mut row = serde_json::Map::new();

  row.insert("ownerAccount".to_owned(), json!(account));

  Agent {
    name: name.to_owned(),
    label: None,
    awake: true,
    brain_folder: None,
    row,
  }
}

// A file send asked of the running route as the tools ask it, in a round of `who` in the room, answering what
// the route said.
async fn sent(front: &Front, who: &str, path: &std::path::Path) -> (StatusCode, serde_json::Value) {
  let asked = Asked {
    asker: Asker {
      room: Some(ROOM),
      via: Some("road-a".to_owned()),
      agent_name: Some(who.to_owned()),
      by: Some(format!("chat:{ROOM}")),
      ..Asker::default()
    },
    act: Act::File(FileInput {
      chat: None,
      via: None,
      files: [FileToSend {
        path: path.to_string_lossy().into_owned(),
        name: None,
      }]
      .to_vec(),
      caption: None,
      reply_to: None,
      owner_message: None,
    }),
  };

  post(front, "/sends", json!(asked)).await
}

const MEMBER: i64 = 77;
const OWNERS_MESSAGE: i64 = 10;
const MEMBERS_MESSAGE: i64 = 11;

// A send of `tool` asked of the running route by the agent's own round working in `round`, into `ROOM`.
async fn asked_in(
  front: &Front,
  round: i64,
  tool: &str,
  input: serde_json::Value,
  job: bool,
) -> serde_json::Value {
  let asked = json!({
    "asker": {
      "room": ROOM,
      "via": "road-a",
      "agentName": AGENT,
      "by": format!("chat:{round}"),
      "job": job,
    },
    "tool": tool,
    "input": input,
  });
  let (status, answer) = post(front, "/sends", asked).await;

  assert_eq!(status, StatusCode::OK, "{answer}");

  answer
}

// What a photo or file send of another room's file is asked as, naming the message and saying a caption where
// given.
fn named(tool: &str, path: &std::path::Path, message: Option<i64>, caption: bool) -> serde_json::Value {
  let path = path.to_string_lossy();
  let mut input = if tool == "photo" {
    json!({ "pictures": [{ "url": path }] })
  } else {
    json!({ "files": [{ "path": path }] })
  };

  if let Some(message) = message {
    input["ownerMessage"] = json!(message.to_string());
  }

  if caption {
    input["caption"] = json!("as asked");
  }

  input
}

#[tokio::test]
async fn another_rooms_file_goes_on_the_owner_s_named_message_alone() {
  let scratch = Scratch::new().await;
  let road = Arc::new(
    StandInChat::new("road-a")
      .holding(&[ROOM, OTHER])
      .canning(&[ChatCapability::Document, ChatCapability::Album]),
  );
  let front = stood_on(&scratch, OWNER, [road.clone()].to_vec()).await;
  let taken = front.standing.taken.clone();
  let root = front.receiver().data_root().clone();

  front.standing.agency.registering([owned(AGENT, OWNERS_ACCOUNT)].to_vec());
  front.standing.agency.grounding(OWNERS_ACCOUNT, &[front.data.path()]);

  let file = wrote(&root.collected().join(OTHER.to_string()).join("theirs.pdf"), b"theirs");
  let picture = wrote(&root.images().join(OTHER.to_string()).join("theirs.png"), &png());
  let heard = |room, message_id, sender| HeardMessage {
    room,
    message_id,
    sender,
  };

  taken.hearing(ROOM, vec![heard(ROOM, OWNERS_MESSAGE, OWNER), heard(ROOM, MEMBERS_MESSAGE, MEMBER)]);

  for (tool, path) in [("file", &file), ("photo", &picture)] {
    for caption in [false, true] {
      let answer =
        asked_in(&front, ROOM, tool, named(tool, path, Some(MEMBERS_MESSAGE), caption), false).await;
      let refusal = answer["refusal"].as_str().unwrap_or_default();

      assert!(refusal.contains(&format!("is kept for room {OTHER}")), "{answer}");
    }
  }

  for message in [None, Some(12)] {
    let answer = asked_in(&front, ROOM, "file", named("file", &file, message, false), false).await;

    assert!(answer["refusal"].as_str().unwrap_or_default().contains("ownerMessage"), "{answer}");
  }

  // A job's send is handed to the room's supervisor, so nothing of it goes out on the call.
  let job = asked_in(&front, ROOM, "file", named("file", &file, Some(OWNERS_MESSAGE), false), true).await;

  assert!(job["handed"].is_i64(), "{job}");
  assert!(road.sent().is_empty());
  assert!(taken.says().is_empty());

  for (tool, path) in [("file", &file), ("photo", &picture)] {
    for caption in [false, true] {
      let answer =
        asked_in(&front, ROOM, tool, named(tool, path, Some(OWNERS_MESSAGE), caption), false).await;

      assert!(answer.get("refusal").is_none(), "{answer}");
    }
  }

  assert_eq!(road.sent().len(), 2, "each send with no caption went out on the road");
  assert_eq!(taken.says().len(), 2, "each captioned send went out as the round's own words");

  // The owner asks from his private chat for the file to go into the group.
  taken.hearing(OWNER, vec![heard(OWNER, OWNERS_MESSAGE, OWNER)]);

  let answer =
    asked_in(&front, OWNER, "file", named("file", &file, Some(OWNERS_MESSAGE), false), false).await;

  assert_eq!(answer["lines"], json!([format!("sent theirs.pdf to chat {ROOM}")]), "{answer}");
  assert_eq!(road.sent().len(), 3);
}

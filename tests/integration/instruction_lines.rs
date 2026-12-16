//! The line a quiet instruction's row is read as (docs/messages.md, 「The line grammar」): its publisher, else the
//! first word of its kind, as the tag; the room only where it is not the agent's own private one; `[whisper]` for a
//! whisper row and for an agent-only one; `[again]` once a restart cut a round that carried it; its own time.

use std::sync::Arc;

use bmo_receiver::chat::instructions::{Queued, notices, queue, returned, shown};
use bmo_receiver::chat::shape::time_field;
use bmo_receiver::data_root::DataRoot;

use crate::integration::common::Scratch;
use crate::integration::common::units::{AGENT, OWNER, StandInChat, default_registration, standing};

const ELSEWHERE: i64 = -77;

async fn read(scratch: &Scratch, ids: &[i64], texts: &[&str]) -> Vec<String> {
  let data = tempfile::tempdir().unwrap();
  let chat = Arc::new(StandInChat::new("road-a").owners(OWNER).holding(&[OWNER, ELSEWHERE]));
  let standing = standing(scratch.db(), DataRoot::new(data.path()), vec![chat]);

  standing.agency.registering(vec![default_registration()]);

  let texts: Vec<String> = texts.iter().map(|text| (*text).to_owned()).collect();

  shown(&notices(&standing.receiver, ids, &texts).await)
}

async fn created(scratch: &Scratch, id: i64) -> i64 {
  scratch
    .texts(&format!(r#"SELECT "created_at"::text FROM "instructions" WHERE "id" = {id}"#))
    .await[0]
    .parse()
    .unwrap()
}

#[tokio::test]
async fn a_row_is_a_line_tagged_by_its_publisher_or_the_first_word_of_its_kind() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let named = Queued {
    publisher: Some("job"),
    kind: Some("ended:7"),
    ..Queued::default()
  };
  let by_kind = Queued {
    kind: Some("research-restore:flash-next"),
    ..Queued::default()
  };
  let nameless = Queued::default();
  let one = queue(db, AGENT, OWNER, "#7 done", &named).await.unwrap();
  let two = queue(db, AGENT, OWNER, "a card is due", &by_kind).await.unwrap();
  let three = queue(db, AGENT, OWNER, "something happened", &nameless).await.unwrap();
  let lines = read(&scratch, &[one, two, three], &["#7 done", "a card is due", "something happened"]).await;

  assert_eq!(
    lines,
    [
      format!("[job]{}: #7 done", time_field(created(&scratch, one).await)),
      format!("[research]{}: a card is due", time_field(created(&scratch, two).await)),
      format!("[system]{}: something happened", time_field(created(&scratch, three).await)),
    ]
  );
}

#[tokio::test]
async fn the_room_is_named_only_where_it_is_not_the_agents_own_private_one() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let queued = Queued {
    publisher: Some("job"),
    ..Queued::default()
  };
  let own = queue(db, AGENT, OWNER, "#7 done", &queued).await.unwrap();
  let other = queue(db, AGENT, ELSEWHERE, "#8 stopped", &queued).await.unwrap();
  let lines = read(&scratch, &[own, other], &["#7 done", "#8 stopped"]).await;

  assert_eq!(lines[0], format!("[job]{}: #7 done", time_field(created(&scratch, own).await)));
  assert_eq!(
    lines[1],
    format!("[job][room:{ELSEWHERE}]{}: #8 stopped", time_field(created(&scratch, other).await))
  );
}

#[tokio::test]
async fn a_whisper_row_and_an_agent_only_row_are_both_whispers() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let whisper = Queued {
    publisher: Some("queue"),
    whisper: true,
    ..Queued::default()
  };
  let only = Queued {
    publisher: Some("tools"),
    agent_only: true,
    ..Queued::default()
  };
  let told = queue(db, AGENT, OWNER, "asks for #9", &whisper).await.unwrap();
  let quiet = queue(db, AGENT, OWNER, "launch updated", &only).await.unwrap();
  let lines = read(&scratch, &[told, quiet], &["asks for #9", "launch updated"]).await;

  assert_eq!(
    lines[0],
    format!("[queue][whisper]{}: asks for #9", time_field(created(&scratch, told).await))
  );
  assert_eq!(
    lines[1],
    format!("[tools][whisper]{}: launch updated", time_field(created(&scratch, quiet).await))
  );
}

#[tokio::test]
async fn a_row_a_round_that_took_it_never_ended_on_is_again_and_otherwise_the_same() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let queued = Queued {
    publisher: Some("job"),
    ..Queued::default()
  };
  let id = queue(db, AGENT, OWNER, "#7 started", &queued).await.unwrap();

  scratch
    .run(
      r#"UPDATE "instructions" SET "handed_at" = 1, "session" = 's', "attempts" = 1 WHERE "id" = $1"#,
      vec![id.into()],
    )
    .await;
  returned(db, &[id]).await.unwrap();

  let lines = read(&scratch, &[id], &["#7 started"]).await;

  assert_eq!(lines, [format!("[job][again]{}: #7 started", time_field(created(&scratch, id).await))]);
}

fn message(id: i64, sent_at: i64, text: &str) -> bmo_receiver::receiver::Inbound {
  bmo_receiver::receiver::Inbound {
    chat_id: OWNER,
    message_id: id,
    sender_id: Some(OWNER),
    sender_name: "tester".into(),
    sent_at,
    text: text.into(),
    image_path: None,
    image_state: None,
    transcript: None,
    voice_seconds: None,
    voice_state: None,
    reply_to_message_id: None,
    quoted_passage: None,
    via: "road-a".into(),
    mode: None,
    via_reader: None,
    agents_own: None,
    reader_account: None,
    album: None,
  }
}

// What a push carries into a working turn is the lines a round's own turn carries, in the order they arrived: no
// marker, count or scope line stands about them.
#[tokio::test]
async fn words_pushed_into_a_working_turn_are_plain_lines_in_the_order_they_arrived() {
  use bmo_receiver::chat::mid_round::{Push, paragraph};

  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let chat = Arc::new(StandInChat::new("road-a").owners(OWNER).holding(&[OWNER]));
  let standing = standing(scratch.db(), DataRoot::new(data.path()), vec![chat]);

  standing.agency.registering(vec![default_registration()]);

  let queued = Queued {
    publisher: Some("job"),
    ..Queued::default()
  };
  let row = queue(scratch.db(), AGENT, OWNER, "#7 done", &queued).await.unwrap();
  let at = created(&scratch, row).await;
  let messages = [message(1, at - 60_000, "before the row"), message(2, at + 60_000, "after the row")];
  let instructions = ["#7 done".to_owned()];
  let made = paragraph(&Push {
    receiver: &standing.receiver,
    messages: &messages,
    instructions: &instructions,
    instruction_ids: &[row],
  })
  .await
  .unwrap();
  let head = |id: i64| format!("[chat:{OWNER}][user:{OWNER}][message:{id}]");

  assert_eq!(
    made.text,
    [
      format!("{}{}: before the row", head(1), time_field(at - 60_000)),
      format!("[job]{}: #7 done", time_field(at)),
      format!("{}{}: after the row", head(2), time_field(at + 60_000)),
    ]
    .join("\n")
  );
}

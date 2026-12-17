//! The order a broken chat round raises (docs/voiced-notices.md, 「What each path says」): for the default answerer, in
//! the room the round broke in where it answers that room, else in the administrator's private room naming the agent and the
//! room, under a kind of that room's own, and never with the room's words.

use std::sync::Arc;

use bmo_chat_client::ChatVoice;
use tempfile::tempdir;

use bmo_receiver::chat::health::raise_order;
use bmo_receiver::data_root::DataRoot;

use crate::integration::common::Scratch;
use crate::integration::common::units::{
  AGENT, OWNER, OWNERS_ACCOUNT, StandInChat, deployment, owned_by, registration, unrun,
};

// A person's room their own supervisor answers, which the default answerer does not.
const PERSONS_ROOM: i64 = -9_000_000_000_124;
const PERSONS_AGENT: &str = "agent-b";
// A room nobody names, which the default answerer answers.
const OPEN_ROOM: i64 = 7;

// The failure orders standing: each its room, kind, agent, text and summary.
async fn orders(scratch: &Scratch) -> Vec<String> {
  scratch
    .texts(
      r#"SELECT "chat_id"::text || ' | ' || "kind" || ' | ' || "agent" || ' | ' || "text" || ' | ' || COALESCE("summary", '')
         FROM "instructions" WHERE "kind" LIKE 'failure-order%' ORDER BY "id""#,
    )
    .await
}

#[tokio::test]
async fn a_round_broken_in_a_room_the_default_answerer_does_not_answer_is_ordered_in_the_owners_room() {
  let scratch = Scratch::new().await;
  let data = tempdir().unwrap();
  let standing = unrun(scratch.db(), DataRoot::new(data.path()), vec![], deployment());
  let receiver = standing.receiver.clone();

  standing.agency.registering(vec![
    registration(AGENT, "Agent A", vec!["a"], None),
    owned_by(registration(PERSONS_AGENT, PERSONS_AGENT, vec![PERSONS_AGENT], None), OWNERS_ACCOUNT),
  ]);
  scratch
    .run(
      r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES ($1, 'a person''s room')"#,
      vec![PERSONS_ROOM.into()],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2)"#,
      vec![PERSONS_ROOM.into(), PERSONS_AGENT.into()],
    )
    .await;

  raise_order(&receiver, AGENT, PERSONS_AGENT, PERSONS_ROOM, Some("no supply is left for this run"))
    .await
    .unwrap();
  raise_order(&receiver, AGENT, AGENT, OPEN_ROOM, Some("the engine failed"))
    .await
    .unwrap();

  assert_eq!(
    orders(&scratch).await,
    [
      format!(
        "{OWNER} | failure-order:{PERSONS_ROOM} | {AGENT} | a chat round of {PERSONS_AGENT} in a person's room broke | no \
         supply is left for this run"
      ),
      format!(
        "{OPEN_ROOM} | failure-order | {AGENT} | a chat round of your own in {OPEN_ROOM} broke | the engine failed"
      ),
    ],
    "the person's room holds no order the default answerer is never handed; its owner account's private room names it instead",
  );

  // A second such room's order stands beside the first in the administrator's private room rather than replacing it.
  scratch
    .run(
      r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2)"#,
      vec![(PERSONS_ROOM - 1).into(), PERSONS_AGENT.into()],
    )
    .await;
  raise_order(&receiver, AGENT, PERSONS_AGENT, PERSONS_ROOM - 1, None).await.unwrap();
  assert_eq!(
    orders(&scratch)
      .await
      .iter()
      .filter(|order| order.starts_with(&format!("{OWNER} |")))
      .count(),
    2
  );
}

// A room a chat service reads and answers in the person's own account alone.
const READ_ALONE: i64 = -9_000_000_000_125;

#[tokio::test]
async fn a_round_broken_in_a_room_no_service_speaks_in_with_its_own_voice_is_ordered_in_the_owners_room() {
  let scratch = Scratch::new().await;
  let data = tempdir().unwrap();
  let roads = vec![Arc::new(
    StandInChat::new("road-a")
      .holding(&[OWNER, READ_ALONE])
      .room_moding(OWNER, &[ChatVoice::BotAccount])
      .room_moding(READ_ALONE, &[ChatVoice::HumanAvatar, ChatVoice::HumanReader]),
  )];
  let standing = unrun(scratch.db(), DataRoot::new(data.path()), roads, deployment());
  let receiver = standing.receiver.clone();

  standing.agency.registering(vec![registration(AGENT, "Agent A", vec!["a"], None)]);
  crate::integration::common::kept_private_to(&receiver, OWNER, OWNERS_ACCOUNT).await;

  raise_order(&receiver, AGENT, AGENT, READ_ALONE, Some("the send was refused"))
    .await
    .unwrap();

  assert_eq!(
    orders(&scratch).await,
    [format!(
      "{OWNER} | failure-order:{READ_ALONE} | {AGENT} | a chat round of your own in {READ_ALONE} broke | the send was \
       refused"
    )],
    "the order goes to the administrator's private room, never back into the room its round could not be said in",
  );

  // Where that room is the administrator's private room itself, no order is raised at all, so none comes back for ever.
  scratch.run(r#"DELETE FROM "private_rooms""#, vec![]).await;
  crate::integration::common::kept_private_to(&receiver, READ_ALONE, OWNERS_ACCOUNT).await;
  raise_order(&receiver, AGENT, AGENT, READ_ALONE, Some("the send was refused"))
    .await
    .unwrap();

  assert_eq!(
    orders(&scratch).await.len(),
    1,
    "no order stands in the room the order would fail in again"
  );
}

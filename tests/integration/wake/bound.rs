//! A supervisor of one room (docs/wake.md, 「A supervisor of one room」): it is woken in that room alone, is
//! nobody's own supervisor elsewhere, and where it answers, one agent alone takes each message.

use bmo_receiver::receiver::Context;
use bmo_receiver::receiver::wake::agents;
use receiver_ports::agency::Agent;
use serde_json::json;

use super::{AGENT_NUMBER, opened, replying, room, stood};
use crate::integration::common::Scratch;
use crate::integration::common::helpers::{inbound, unnamed_owners_room};
use crate::integration::common::units::{AGENT, OWNER, OWNERS_ACCOUNT, Standing, owned_by, registration};

const SHARED: i64 = -160;
const BOUND: &str = "agent-b";
// Far enough ahead to stand open, the second opened after the first.
const EARLIER: i64 = 4_102_444_800_000;
const LATER: i64 = EARLIER + 60_000;

fn bound_to(mut agent: Agent, room: i64) -> Agent {
  agent.row.insert("boundRoom".to_owned(), json!(room));
  agent
}

fn bound() -> Agent {
  let agent = registration(BOUND, "Agent B", vec!["bee"], None);

  bound_to(owned_by(agent, OWNERS_ACCOUNT), SHARED)
}

async fn names(scratch: &Scratch, room: i64, agent: &str) {
  scratch
    .run(
      r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2) ON CONFLICT DO NOTHING"#,
      vec![room.into(), agent.into()],
    )
    .await;
}

// The shared room holding the deployment's agent and the room's own supervisor.
async fn both() -> (Scratch, tempfile::TempDir, Standing) {
  let (scratch, data, standing) = stood(&[SHARED]).await;

  standing
    .agency
    .registering(vec![registration(AGENT, "Agent A", vec!["agent"], None), bound()]);
  names(&scratch, SHARED, AGENT).await;
  names(&scratch, SHARED, BOUND).await;

  (scratch, data, standing)
}

async fn windows(scratch: &Scratch, agent: i64, bound: i64) {
  scratch.run(r#"DELETE FROM "room_windows""#, vec![]).await;
  opened(scratch, SHARED, AGENT, agent).await;
  opened(scratch, SHARED, BOUND, bound).await;
}

// Who was handed the message.
fn takers(standing: &Standing, message_id: i64) -> Vec<String> {
  standing
    .taken
    .handed()
    .into_iter()
    .filter(|handed| handed.message_id == message_id)
    .map(|handed| handed.agent)
    .collect()
}

#[tokio::test]
async fn one_supervisor_alone_takes_each_message_where_a_supervisor_of_the_room_answers() {
  let (scratch, _data, standing) = both().await;
  let cases = [
    (1, "and then?", BOUND),
    (2, "Agent A, look", AGENT),
    (3, "bee and Agent A, look", BOUND),
    // Both are called at the same place, and the longer name says whom.
    (4, "Agent B, look", BOUND),
  ];

  for (id, words, expected) in cases {
    windows(&scratch, EARLIER, LATER).await;
    standing
      .receiver
      .message(&inbound(SHARED, id, OWNER, words), &Context::default(), room())
      .await
      .unwrap();

    assert_eq!(takers(&standing, id), [expected], "{words}");
  }
}

// A line `writer` filed in the shared room, woken on as the record keeps it.
async fn filed(scratch: &Scratch, standing: &Standing, id: i64, writer: &str, words: &str) {
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via", "agent_name")
         VALUES ($1, $2, $3, 'tester', 1760000000, $4, 'road-a', $5)"#,
      vec![SHARED.into(), id.into(), AGENT_NUMBER.into(), words.into(), writer.into()],
    )
    .await;
  standing.receiver.filed(SHARED, id, "road-a", room()).await.unwrap();
}

#[tokio::test]
async fn an_agents_line_is_weighed_with_its_writer_and_wakes_at_most_one_other() {
  let (scratch, _data, standing) = both().await;

  windows(&scratch, LATER, EARLIER).await;
  filed(&scratch, &standing, 1, AGENT, "done").await;
  assert!(takers(&standing, 1).is_empty(), "the writer's window opened last, so nobody answers it");

  windows(&scratch, LATER, EARLIER).await;
  filed(&scratch, &standing, 2, AGENT, "Agent A has it; bee, yours").await;
  assert_eq!(takers(&standing, 2), [BOUND], "the writer's own name in its line calls nobody");

  windows(&scratch, LATER, EARLIER).await;
  standing
    .receiver
    .message(&replying_here(3, 2), &Context::default(), room())
    .await
    .unwrap();
  assert_eq!(
    takers(&standing, 3),
    [AGENT],
    "a reply goes to the one replied to, whatever window is newer"
  );
}

fn replying_here(id: i64, to: i64) -> bmo_receiver::receiver::Inbound {
  bmo_receiver::receiver::Inbound {
    chat_id: SHARED,
    ..replying(id, to, "go on")
  }
}

#[tokio::test]
async fn a_supervisor_of_one_room_is_nobodys_own_and_answers_no_other_room() {
  const OTHER: i64 = -161;
  let (scratch, _data, standing) = stood(&[SHARED, OTHER]).await;
  let ordinary = owned_by(registration("agent-z", "Agent Z", vec!["zed"], None), OWNERS_ACCOUNT);
  let mut first = bound();
  // The deployment's agent stands for no account here, so the ordinary supervisor is the owner's own.
  let mut default = registration(AGENT, "Agent A", vec![], None);

  default.row.remove("ownerAccount");

  first.name = "agent-0".to_owned();
  standing.agency.registering(vec![default, first, ordinary]);
  // A row left naming it in another room seats it nowhere there.
  names(&scratch, OTHER, "agent-0").await;

  standing
    .receiver
    .message(&inbound(OWNER, 1, OWNER, "hello"), &Context::default(), unnamed_owners_room())
    .await
    .unwrap();
  assert_eq!(takers(&standing, 1), ["agent-z"], "the owner's own chat is the ordinary supervisor's");

  let awake = agents::awake(&standing.receiver).await.unwrap();
  let there = agents::named_among(scratch.db(), OTHER, &awake).await.unwrap();

  assert!(there.is_empty(), "{there:?}");
}

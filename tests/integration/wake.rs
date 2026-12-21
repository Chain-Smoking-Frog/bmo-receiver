//! The wake (docs/wake.md, 「Who reaches the session」): whom a message wakes, what stops it before anybody is
//! woken, and the round each woken agent's conversations are handed. The tests stand on the receiver's shared
//! schema in rooms of their own, reaching the agency's registrations, bmo-job's questions and the web unit's
//! account model through their stand-ins.

mod question;
mod sent_lines;

use std::sync::Arc;

use bmo_chat_client::MessageFile;
use bmo_receiver::answer_watches::{self, Opening};
use bmo_receiver::chat::health;
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::receiver::rows;
use bmo_receiver::receiver::wake::agents;
use bmo_receiver::receiver::{Context, Inbound, Room};
use receiver_policy::commands::COMMANDS;
use receiver_ports::agency::{Rest, RestKind};
use receiver_ports::job::{Chosen, Moved, OpenQuestion, Talked};
use receiver_ports::web::UserNode;
use serde_json::json;

use crate::integration::common::Scratch;

// The reading every test below asks a room's answerers for: what a message weighs.
const WAKE: bmo_receiver::listings::Asked = bmo_receiver::listings::Asked::Wake;
use crate::integration::common::units::{
  ADDRESS, AGENT, Handed, OWNER, OWNERS_ACCOUNT, StandInChat, Standing, owned_by, registration, standing,
  woken,
};

/// The agent's number in the rooms of these tests.
const AGENT_NUMBER: i64 = 7;
/// A person of a group room who is not the owner.
const MEMBER: i64 = 4242;

fn room() -> Room {
  Room {
    identity: Some(AGENT_NUMBER),
    private_to: None,
    sealed: false,
  }
}

fn owners_room() -> Room {
  Room {
    identity: Some(AGENT_NUMBER),
    private_to: Some(OWNER),
    sealed: false,
  }
}

fn inbound(chat_id: i64, message_id: i64, sender_id: i64, text: &str) -> Inbound {
  Inbound {
    chat_id,
    message_id,
    sender_id: Some(sender_id),
    sender_name: "tester".into(),
    sent_at: 1_760_000_000,
    text: text.into(),
    image_path: None,
    image_state: None,
    transcript: None,
    voice_seconds: None,
    voice_state: None,
    reply_to_message_id: None,
    quoted_passage: None,
    via: "road-a".into(),
    mode: Some("bot-account".into()),
    via_reader: None,
    agents_own: None,
    reader_account: None,
    album: None,
  }
}

// A receiver over a scratch database and data root of its own, reaching one chat service that holds the rooms, each
// on the listen list so the receiver listens to it (docs/wake.md, 「Who reaches the session」).
async fn stood(rooms: &[i64]) -> (Scratch, tempfile::TempDir, Standing) {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let chat = Arc::new(StandInChat::new("road-a").holding(rooms));

  // The owner's account answers its rooms, so a supervisor with no account of its own there answers in it.
  chat.moding(bmo_chat_client::ChatVoice::HumanAvatar, bmo_chat_client::ChatModeStanding::Active);

  let stood = woken(standing(scratch.db(), DataRoot::new(data.path()), vec![chat]));

  // A supervisor answering in the owner's account there takes each room's avatar switch on.
  for room in rooms {
    rows::allow_chat(scratch.db(), *room).await.unwrap();
    bmo_receiver::roads::avatar::set(scratch.db(), *room, true, 0).await.unwrap();
  }

  (scratch, data, stood)
}

// The rooms given name the agent: a chat service's group room naming nobody is answered by nobody (docs/wake.md,
// 「Who reaches the session」).
async fn named(scratch: &Scratch, rooms: &[i64]) {
  for room in rooms {
    scratch
      .run(
        r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2) ON CONFLICT DO NOTHING"#,
        vec![(*room).into(), AGENT.into()],
      )
      .await;
  }
}

// The rooms given name the agent and another beside it, so none answers alone and each waits for its call, as a
// group room's answerers do.
async fn shared(scratch: &Scratch, rooms: &[i64]) {
  named(scratch, rooms).await;

  for room in rooms {
    scratch
      .run(
        r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, 'agent-b') ON CONFLICT DO NOTHING"#,
        vec![(*room).into()],
      )
      .await;
  }
}

async fn everyone_heard(scratch: &Scratch) {
  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value") VALUES ('mode', 'everyone') ON CONFLICT ("key") DO UPDATE SET "value" = excluded."value""#,
      vec![],
    )
    .await;
}

// The window a room holds open for an agent, so a later word of no one's calls it.
async fn opened(scratch: &Scratch, chat_id: i64, agent: &str, until: i64) {
  scratch
    .run(
      r#"INSERT INTO "room_windows" ("chat_id", "agent", "open_until") VALUES ($1, $2, $3)"#,
      vec![chat_id.into(), agent.into(), until.into()],
    )
    .await;
}

// A file handed over with the message it came on, under the caption typed with it where there is one.
async fn sent_file(
  standing: &Standing,
  message: Inbound,
  room: Room,
  caption: Option<&str>,
  file: MessageFile,
) {
  let context = Context {
    spoken_text: caption.map(str::to_owned),
    carries_file: true,
    ..Context::default()
  };

  standing.receiver.attachment(&message, &context, room, &[file]).await.unwrap();
}

fn picture() -> MessageFile {
  MessageFile {
    id: "1".into(),
    name: "screen.jpg".into(),
    mime: "image/jpeg".into(),
    bytes: vec![0xff, 0xd8].into(),
    kind: None,
  }
}

fn document() -> MessageFile {
  MessageFile {
    id: "1".into(),
    name: "a.pdf".into(),
    mime: "application/pdf".into(),
    bytes: b"pdf".to_vec().into(),
    kind: None,
  }
}

fn asked(id: i64, talks: bool) -> OpenQuestion {
  OpenQuestion {
    id,
    options: ["moved to rust", "left on bun", "both stood"].map(str::to_owned).to_vec(),
    talks,
  }
}

// The owner's words naming the second option, with the suffix the policy allows after a number.
fn choosing() -> String {
  format!("2{}", COMMANDS.option_suffixes[0])
}

// The number of the agent's message in the owner's chat that a talk replies to.
const AGENTS_WORDS: i64 = 100;

// A message the agent wrote in a room, kept as its send.
async fn agent_wrote(scratch: &Scratch, chat_id: i64, message_id: i64) {
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via", "agent_name")
         VALUES ($1, $2, $3, 'Agent A', 1, 'which one should it be?', 'road-a', $4)"#,
      vec![chat_id.into(), message_id.into(), AGENT_NUMBER.into(), AGENT.into()],
    )
    .await;
}

// The owner's words sent as a reply to the message the number names.
fn replying(message_id: i64, to: i64, text: &str) -> Inbound {
  Inbound {
    reply_to_message_id: Some(to),
    quoted_passage: None,
    ..inbound(OWNER, message_id, OWNER, text)
  }
}

#[tokio::test]
async fn the_owner_answering_a_jobs_question_in_his_chat_settles_it_or_talks_over_it_and_wakes_nobody() {
  let (scratch, _data, standing) = stood(&[OWNER]).await;

  agent_wrote(&scratch, OWNER, AGENTS_WORDS).await;
  standing.job.asking(OWNER, asked(1, false));
  standing
    .receiver
    .message(&inbound(OWNER, 1, OWNER, &choosing()), &Context::default(), owners_room())
    .await
    .unwrap();

  // Settling is not answering the agent: nothing is woken, and the queue's standing is told as moved.
  assert_eq!(standing.job.settled(), [Chosen { id: 1, chosen: 1 }]);
  assert!(standing.waking.woken().is_empty());
  assert_eq!(standing.job.moved(), [Moved { detail: None }]);

  standing.job.asking(OWNER, asked(2, true));
  standing
    .receiver
    .message(&replying(2, AGENTS_WORDS, "wait, why that one?"), &Context::default(), owners_room())
    .await
    .unwrap();

  // The talk is written over the question and its clock stopped, and the question stays unsettled.
  assert_eq!(
    standing.job.talked(),
    [Talked {
      id: 2,
      say: "wait, why that one?".into()
    }]
  );
  assert_eq!(standing.job.settled().len(), 1);
  assert!(standing.waking.woken().is_empty());
  assert_eq!(standing.job.moved().len(), 2);
}

#[tokio::test]
async fn talk_the_question_itself_refuses_is_taken_as_an_ordinary_message() {
  for (id, code) in ["question_absent", "question_takes_no_talk", "question_talk_settled"]
    .into_iter()
    .enumerate()
  {
    let (scratch, _data, standing) = stood(&[OWNER]).await;
    let id = i64::try_from(id).unwrap() + 1;

    agent_wrote(&scratch, OWNER, AGENTS_WORDS).await;
    standing
      .agency
      .registering([registration(AGENT, "Agent A", vec![ADDRESS], None)].to_vec());
    standing.job.asking(OWNER, asked(id, true));
    standing.job.refusing_talk(code);
    standing
      .receiver
      .message(&replying(id, AGENTS_WORDS, "wait, why that one?"), &Context::default(), owners_room())
      .await
      .unwrap_or_else(|why| panic!("a talk refused {code} failed the message: {why}"));

    // Nothing was written over the question, and the words went on to be answered as any words are.
    assert!(standing.job.talked().is_empty());
    assert!(standing.job.moved().is_empty());
    let woken = standing.taken.handed();

    assert_eq!(woken.len(), 1, "a talk refused {code} was not handed on");
    assert_eq!(woken[0].message_id, id);
  }
}

#[tokio::test]
async fn the_owners_words_replying_to_no_agents_words_are_no_talk_and_are_answered_as_any_words() {
  let (scratch, _data, standing) = stood(&[OWNER]).await;

  standing
    .agency
    .registering([registration(AGENT, "Agent A", vec![ADDRESS], None)].to_vec());
  agent_wrote(&scratch, OWNER, AGENTS_WORDS).await;
  standing.job.asking(OWNER, asked(1, true));

  // A line about something else, and a reply to his own earlier line, while the question waits.
  for owners in [
    inbound(OWNER, 1, OWNER, "the deploy command is typed"),
    replying(2, 1, "and it went live"),
  ] {
    standing.receiver.message(&owners, &Context::default(), owners_room()).await.unwrap();
  }

  // Neither was written onto the question, so its clock runs on, and both went on to be answered.
  assert!(standing.job.talked().is_empty());
  assert!(standing.job.moved().is_empty());
  let handed: Vec<i64> = standing.taken.handed().iter().map(|round| round.message_id).collect();

  assert_eq!(handed, [1, 2]);
}

#[tokio::test]
async fn an_agent_called_where_no_account_its_words_could_go_in_is_taken_is_woken_nowhere_there() {
  let (scratch, _data, standing) = stood(&[-122]).await;

  // Agent C holds no account of its own and names no owner; agent D is owned, so its words go in its owner's.
  standing.agency.registering(
    [
      registration(AGENT, "Agent A", vec![ADDRESS], None),
      registration("agent-c", "Agent C", vec!["see"], None),
      owned_by(registration("agent-d", "Agent D", vec!["dee"], None), OWNERS_ACCOUNT),
    ]
    .to_vec(),
  );
  scratch
    .run(
      r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES (-122, 'agent-c'), (-122, 'agent-d')"#,
      vec![],
    )
    .await;

  for (id, words) in [(1, "see that"), (2, "dee, see this")] {
    standing
      .receiver
      .message(&inbound(-122, id, OWNER, words), &Context::default(), room())
      .await
      .unwrap();
  }

  let handed: Vec<(String, i64)> = standing
    .taken
    .handed()
    .into_iter()
    .map(|round| (round.agent, round.message_id))
    .collect();

  assert!(
    handed.iter().all(|(agent, _)| agent != "agent-c"),
    "the voiceless agent is handed no round: {handed:?}"
  );
  assert!(handed.contains(&("agent-d".to_owned(), 2)), "the owned agent is: {handed:?}");
}

#[tokio::test]
async fn an_owned_agent_is_woken_nowhere_where_the_service_does_not_take_its_owners_account() {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  // The service's avatar voice stands inactive, so no words go in a person's account there.
  let chat = Arc::new(StandInChat::new("road-a").holding(&[-123]));

  chat.moding(bmo_chat_client::ChatVoice::HumanAvatar, bmo_chat_client::ChatModeStanding::Inactive);

  let standing = woken(standing(scratch.db(), DataRoot::new(data.path()), vec![chat]));

  rows::allow_chat(scratch.db(), -123).await.unwrap();
  standing.agency.registering(
    [
      registration(AGENT, "Agent A", vec![ADDRESS], None),
      owned_by(registration("agent-d", "Agent D", vec!["dee"], None), OWNERS_ACCOUNT),
    ]
    .to_vec(),
  );
  scratch
    .run(
      r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES (-123, 'agent-d')"#,
      vec![],
    )
    .await;
  standing
    .receiver
    .message(&inbound(-123, 1, OWNER, "dee, look"), &Context::default(), room())
    .await
    .unwrap();

  assert!(
    standing.taken.handed().iter().all(|round| round.agent != "agent-d"),
    "{:?}",
    standing.taken.handed()
  );
}

#[tokio::test]
async fn another_agent_called_is_taken_by_its_own_conversations_and_its_own_words_wake_only_others() {
  let (scratch, _data, standing) = stood(&[-121]).await;

  standing.agency.registering(
    [
      registration(AGENT, "Agent A", vec![ADDRESS], None),
      owned_by(registration("agent-c", "Agent C", vec!["see"], Some(60)), OWNERS_ACCOUNT),
    ]
    .to_vec(),
  );
  scratch
    .run(
      r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES (-121, 'agent-a'), (-121, 'agent-c')"#,
      vec![],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "provider_users" ("provider", "user_id", "sender_id") VALUES ('road-a', 'agent-c', 77) ON CONFLICT DO NOTHING"#,
      vec![],
    )
    .await;

  standing
    .receiver
    .message(&inbound(-121, 1, OWNER, "see that"), &Context::default(), room())
    .await
    .unwrap();

  // Her round is her own conversations' in the one runner, never the default answerer's. Being called opens her
  // window in the room, so what the caller adds meanwhile is let in.
  assert_eq!(
    standing.taken.handed(),
    [Handed {
      agent: "agent-c".into(),
      chat_id: -121,
      message_id: 1,
      files: vec![],
      opens_window: true,
      read_through: Some(false),
    }]
  );
  assert_eq!(
    scratch
      .count(
        r#"SELECT COUNT(*) FROM "room_windows" WHERE "chat_id" = -121 AND "agent" = 'agent-c' AND "open_until" > 0"#,
        vec![]
      )
      .await,
    1,
    "a call opens the agent's window"
  );

  // Her answer, filed under her own number, calls the default answerer: it wakes him, and her own words do not
  // wake her.
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via", "agent_name")
         VALUES (-121, 2, 77, 'Agent C', 1760000001, 'agent-a, look at this', 'road-a', 'agent-c')"#,
      vec![],
    )
    .await;
  standing.receiver.filed(-121, 2, "road-a", room()).await.unwrap();

  let woken = standing.taken.handed();

  assert_eq!(woken.len(), 2);
  assert_eq!(
    woken[1],
    Handed {
      agent: AGENT.into(),
      chat_id: -121,
      message_id: 2,
      files: vec![],
      opens_window: true,
      read_through: Some(false),
    }
  );
}

#[tokio::test]
async fn another_users_private_room_wakes_the_chat_agent_on_every_word_and_a_group_room_still_wants_a_call()
{
  let (scratch, _data, standing) = stood(&[-131, -132, -133]).await;
  let person = 9306;
  let stranger = 9307;
  let one_to_one = |with: i64| Room {
    private_to: Some(with),
    ..room()
  };

  standing
    .agency
    .registering([registration(AGENT, "Agent A", vec![ADDRESS], None)].to_vec());
  everyone_heard(&scratch).await;
  standing.web.linking(person, "user-9".into());
  // The person's own private room stands on the console's room list as any other listened room does.
  rows::allow_chat(scratch.db(), person).await.unwrap();

  standing
    .receiver
    .message(
      &inbound(person, 1, person, "what is for supper"),
      &Context::default(),
      one_to_one(person),
    )
    .await
    .unwrap();
  standing
    .receiver
    .message(&inbound(-132, 1, person, "what is for supper"), &Context::default(), room())
    .await
    .unwrap();
  standing
    .receiver
    .message(
      &inbound(stranger, 1, stranger, "what is for supper"),
      &Context::default(),
      one_to_one(stranger),
    )
    .await
    .unwrap();

  let woken = standing.taken.handed();

  assert_eq!(
    woken,
    [Handed {
      agent: AGENT.into(),
      chat_id: person,
      message_id: 1,
      files: vec![],
      opens_window: false,
      read_through: Some(false),
    }]
  );
}

#[tokio::test]
async fn a_private_room_is_answered_by_the_supervisor_its_person_owns() {
  let (_scratch, _data, standing) = stood(&[-141]).await;
  let person = 9406;

  standing.web.linking(person, "77".to_owned());

  let mut owner = registration("agent-b", "Agent B", vec!["agent-b"], None);
  owner.row.insert("ownerAccount".to_owned(), json!(77));
  standing
    .agency
    .registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None), owner]);

  let room = Room {
    private_to: Some(person),
    ..room()
  };
  let (answerers, alone) = agents::room_designated(&standing.receiver, -141, room, WAKE).await.unwrap();

  assert_eq!(answerers.len(), 1);
  assert_eq!(answerers[0].name, "agent-b");
  assert!(!answerers[0].default_answerer);
  assert!(alone);
}

#[tokio::test]
async fn a_supervisor_answers_through_a_chat_service_only_where_the_chain_lets_its_account_use_it() {
  let (scratch, _data, standing) = stood(&[-142]).await;
  let person = 9407;

  standing.web.linking(person, "78".to_owned());

  let mut owner = registration("agent-b", "Agent B", vec!["agent-b"], None);
  owner.row.insert("ownerAccount".to_owned(), json!(78));
  standing
    .agency
    .registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None), owner]);
  everyone_heard(&scratch).await;

  let room = Room {
    private_to: Some(person),
    ..room()
  };
  let say = |message_id: i64| inbound(-142, message_id, person, "what is on today");

  // Nothing narrows the account's chat services yet, so its supervisor answers its one-to-one.
  standing.receiver.message(&say(1), &Context::default(), room).await.unwrap();
  assert_eq!(standing.taken.handed().len(), 1);

  // A link that leaves the account another service keeps its supervisor from words the road carried.
  standing.web.narrowing(78, Some(&["road-b"]));
  standing.receiver.message(&say(2), &Context::default(), room).await.unwrap();
  assert_eq!(standing.taken.handed().len(), 1, "a service the chain does not leave the account");

  // A chain that cannot be read keeps it out as a narrowing would.
  standing.web.narrowing(78, None);
  standing.receiver.message(&say(3), &Context::default(), room).await.unwrap();
  assert_eq!(standing.taken.handed().len(), 1, "an unread chain");

  standing.web.narrowing(78, Some(&["road-a", "road-b"]));
  standing.receiver.message(&say(4), &Context::default(), room).await.unwrap();

  let handed = standing.taken.handed();

  assert_eq!(handed.len(), 2);
  assert_eq!(handed[1].message_id, 4);
}

#[tokio::test]
async fn a_member_calls_no_supervisor_through_a_chat_service_the_chain_does_not_let_its_account_use() {
  let (scratch, _data, standing) = stood(&[-162]).await;
  let member = 9412;

  standing.web.linking(member, "87".to_owned());
  standing.web.narrowing(87, Some(&["road-b"]));

  let mut own = registration("agent-c", "Agent C", vec!["agent-c"], None);
  own.row.insert("ownerAccount".to_owned(), json!(87));
  standing
    .agency
    .registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None), own]);
  everyone_heard(&scratch).await;

  standing
    .receiver
    .message(&inbound(-162, 1, member, "agent-c, sum this up"), &Context::default(), room())
    .await
    .unwrap();

  assert!(standing.taken.handed().is_empty());
}

#[tokio::test]
async fn a_private_room_whose_person_owns_no_supervisor_falls_back_to_the_default_answerer() {
  let (_scratch, _data, standing) = stood(&[-142]).await;
  let person = 9407;

  standing.web.linking(person, "78".to_owned());

  let mut another = registration("agent-b", "Agent B", vec![], None);
  another.row.insert("ownerAccount".to_owned(), json!(79));
  standing
    .agency
    .registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None), another]);

  let room = Room {
    private_to: Some(person),
    ..room()
  };
  let (answerers, alone) = agents::room_designated(&standing.receiver, -142, room, WAKE).await.unwrap();

  assert_eq!(answerers.len(), 1);
  assert_eq!(answerers[0].name, AGENT);
  assert!(answerers[0].default_answerer);
  assert!(alone);
}

#[tokio::test]
async fn the_owners_one_to_one_on_a_road_wakes_on_his_words_and_a_room_of_his_account_alone_wants_a_call() {
  let (scratch, _data, standing) = stood(&[-161, -162]).await;
  let his_one_to_one = Room {
    private_to: Some(OWNER),
    ..room()
  };

  standing
    .agency
    .registering([registration(AGENT, "Agent A", vec![ADDRESS], None)].to_vec());
  everyone_heard(&scratch).await;
  standing.web.linking(OWNER, "user-1".into());

  standing
    .receiver
    .message(&inbound(-161, 1, OWNER, "what is for supper"), &Context::default(), his_one_to_one)
    .await
    .unwrap();
  standing
    .receiver
    .message(&inbound(-162, 1, OWNER, "what is for supper"), &Context::default(), room())
    .await
    .unwrap();

  assert_eq!(
    standing.taken.handed(),
    [Handed {
      agent: AGENT.into(),
      chat_id: -161,
      message_id: 1,
      files: vec![],
      opens_window: false,
      read_through: Some(false),
    }]
  );
}

#[tokio::test]
async fn a_group_room_is_answered_by_the_supervisor_its_leader_names() {
  let (scratch, _data, standing) = stood(&[-151]).await;

  let mut leader = registration("agent-b", "Agent B", vec!["agent-b"], None);
  leader.row.insert("ownerAccount".to_owned(), json!(77));
  standing
    .agency
    .registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None), leader]);
  scratch
    .run(
      r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES (-151, 'agent-b')"#,
      vec![],
    )
    .await;

  let (answerers, alone) = agents::room_designated(&standing.receiver, -151, room(), WAKE).await.unwrap();

  assert_eq!(answerers.iter().map(|one| one.name.as_str()).collect::<Vec<_>>(), ["agent-b"]);
  assert!(!alone, "a chat service's group room is never answered alone, whoever it names");
}

#[tokio::test]
async fn a_chat_service_group_room_naming_one_supervisor_wakes_it_on_a_call_and_not_on_every_word() {
  let (scratch, _data, standing) = stood(&[-153]).await;

  standing.agency.registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None)]);
  named(&scratch, &[-153]).await;

  standing
    .receiver
    .message(&inbound(-153, 1, MEMBER, "what a day it was"), &Context::default(), room())
    .await
    .unwrap();

  assert!(standing.taken.handed().is_empty(), "{:?}", standing.taken.handed());

  standing
    .receiver
    .message(
      &inbound(-153, 2, MEMBER, &format!("{ADDRESS}, sum this up")),
      &Context::default(),
      room(),
    )
    .await
    .unwrap();

  let woken = standing.taken.handed();

  assert_eq!(woken.len(), 1, "{woken:?}");
  assert_eq!(woken[0].agent, AGENT);
}

#[tokio::test]
async fn a_room_on_the_record_alone_naming_one_supervisor_is_answered_by_it_alone() {
  let (scratch, _data, standing) = stood(&[]).await;

  standing.agency.registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None)]);
  rows::allow_chat(scratch.db(), -154).await.unwrap();
  named(&scratch, &[-154]).await;

  let (answerers, alone) = agents::room_designated(&standing.receiver, -154, room(), WAKE).await.unwrap();

  assert_eq!(answerers.iter().map(|one| one.name.as_str()).collect::<Vec<_>>(), [AGENT]);
  assert!(alone, "a room on the record alone naming one supervisor is answered by it alone");
}

#[test]
fn a_send_goes_out_in_the_account_of_the_leader_it_speaks_as_or_of_the_one_leader() {
  let named = |name: &str, account: Option<i64>| agents::Designated {
    name_tag: agents::default_name_tag(name),
    accounts: vec![],
    name: name.to_owned(),
    call_names: vec![],
    window_seconds: None,
    owner_account: account,
    owner_unit: None,
    default_answerer: false,
  };
  let two = [named("agent-a", Some(77)), named("agent-b", Some(79)), named("agent-c", None)];
  let one = [named("agent-a", Some(77)), named("agent-d", Some(77)), named("agent-c", None)];

  assert_eq!(agents::sending_account(&two, Some("agent-b")), Some(79));
  assert_eq!(agents::sending_account(&two, Some("agent-c")), None);
  assert_eq!(agents::sending_account(&two, None), None);
  assert_eq!(agents::sending_account(&one, Some("agent-c")), Some(77));
  assert_eq!(agents::sending_account(&one, None), Some(77));
  assert_eq!(agents::sending_account(&[], Some("agent-a")), None);
  assert_eq!(agents::leaders_of(&two), [77, 79]);
}

#[test]
fn a_call_name_calls_its_supervisor_only_where_it_stands_as_a_word() {
  let said: toml::Table = std::fs::read_to_string("tests/fixtures/call-names-korean.toml")
    .expect("tests/fixtures/call-names-korean.toml is committed")
    .parse()
    .unwrap();
  let words = |key: &str| -> Vec<String> {
    said[key]
      .as_array()
      .unwrap()
      .iter()
      .map(|word| word.as_str().unwrap().to_owned())
      .collect()
  };
  let mut agent = registration("agent-a", "agent-a", vec![], None);

  agent.row.insert("aliases".to_owned(), json!(said["aliases"].as_str().unwrap()));

  let designated = agents::Designated::of(&agent, "");

  for text in words("calls") {
    assert!(designated.called_by(&text), "{text} calls it");
  }
  for text in words("calls_not") {
    assert!(!designated.called_by(&text), "{text} calls nobody");
  }
}

#[tokio::test]
async fn a_chat_service_group_room_naming_no_supervisor_is_answered_by_nobody() {
  let (_scratch, _data, standing) = stood(&[-152]).await;

  standing.agency.registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None)]);

  let (answerers, alone) = agents::room_designated(&standing.receiver, -152, room(), WAKE).await.unwrap();

  assert!(
    answerers.is_empty(),
    "a chat service's group room naming nobody and holding no account is answered by nobody"
  );
  assert!(!alone);
}

#[tokio::test]
async fn the_chat_agents_own_words_filed_in_a_room_wake_nobody_and_a_later_word_in_its_open_window_does() {
  let (scratch, _data, standing) = stood(&[-134]).await;

  named(&scratch, &[-134]).await;

  standing
    .agency
    .registering([registration(AGENT, "Agent A", vec![ADDRESS], None)].to_vec());
  everyone_heard(&scratch).await;
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via")
         VALUES (-134, 1, 7, 'Agent A', 1760000001, 'an answer of my own', 'road-a')"#,
      vec![],
    )
    .await;

  standing.receiver.filed(-134, 1, "road-a", room()).await.unwrap();
  assert!(standing.taken.handed().is_empty());

  // A person's word later, with the window still open, reaches him without a call.
  opened(&scratch, -134, AGENT, 4_102_444_800_000).await;
  standing
    .receiver
    .message(&inbound(-134, 2, 55, "still worth a word"), &Context::default(), room())
    .await
    .unwrap();

  let woken = standing.taken.handed();

  assert_eq!(woken.len(), 1);
  assert_eq!(woken[0].message_id, 2);
}

#[tokio::test]
async fn an_answer_watch_wakes_its_agent_on_the_watched_senders_lines_alone_until_it_is_closed() {
  let (scratch, _data, standing) = stood(&[-135]).await;
  let watching = |person: &str| Opening {
    agent: AGENT.into(),
    chat_id: -135,
    person: person.into(),
    asked: "which day".into(),
    awaited: "a day".into(),
    why: "to book".into(),
    then: "book it".into(),
  };

  named(&scratch, &[-135]).await;
  standing
    .agency
    .registering([registration(AGENT, "Agent A", vec![ADDRESS], None)].to_vec());
  everyone_heard(&scratch).await;

  let member = answer_watches::open(scratch.db(), &watching(&MEMBER.to_string())).await.unwrap();
  let other_agent = answer_watches::open(scratch.db(), &watching("88")).await.unwrap();
  let message = |id, sender| inbound(-135, id, sender, "friday, I think");

  standing.receiver.message(&message(1, 55), &Context::default(), room()).await.unwrap();
  assert!(standing.taken.handed().is_empty(), "{:?}", standing.taken.handed());

  standing
    .receiver
    .message(&message(2, MEMBER), &Context::default(), room())
    .await
    .unwrap();

  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via", "agent_name")
         VALUES (-135, 3, 88, 'Agent B', 1760000001, 'saturday', 'road-a', 'agent-b')"#,
      vec![],
    )
    .await;
  standing.receiver.filed(-135, 3, "road-a", room()).await.unwrap();

  let woken = standing.taken.handed();

  assert_eq!(woken.iter().map(|one| one.message_id).collect::<Vec<_>>(), [2, 3]);
  assert!(woken.iter().all(|one| one.agent == AGENT && !one.opens_window), "{woken:?}");

  for id in [member, other_agent] {
    assert!(answer_watches::close(scratch.db(), AGENT, id).await.unwrap());
  }
  standing
    .receiver
    .message(&message(4, MEMBER), &Context::default(), room())
    .await
    .unwrap();

  assert_eq!(standing.taken.handed().len(), 2);
}

#[tokio::test]
async fn a_persons_file_rides_the_request_that_follows_it_and_a_muted_person_wakes_nobody() {
  let (scratch, _data, standing) = stood(&[-122]).await;

  named(&scratch, &[-122]).await;

  standing
    .agency
    .registering([registration(AGENT, "Agent A", vec![ADDRESS], None)].to_vec());
  everyone_heard(&scratch).await;
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via")
         VALUES (-122, 1, 55, 'tester', 1760000000, '[file a.pdf]', 'road-a'), (-122, 2, 56, 'other', 1760000010, '[file b.pdf]', 'road-a')"#,
      vec![],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "collected_items" ("chat_id", "message_id", "sender_name", "kind", "source", "stored_path", "collected_at")
         VALUES (-122, 1, 'tester', 'document', 'a.pdf', '/kept/a.pdf', 1), (-122, 2, 'other', 'document', 'b.pdf', '/kept/b.pdf', 1)"#,
      vec![],
    )
    .await;
  scratch
    .run(r#"INSERT INTO "muted_members" ("chat_id", "user_id") VALUES (-122, 56)"#, vec![])
    .await;

  let request = Inbound {
    sent_at: 1_760_000_060,
    ..inbound(-122, 3, 55, "agent-a look at this")
  };

  standing.receiver.message(&request, &Context::default(), room()).await.unwrap();
  standing
    .receiver
    .message(&inbound(-122, 4, 56, "agent-a me too"), &Context::default(), room())
    .await
    .unwrap();

  // The file goes in ahead of the request it rides; the muted person's words wake nobody.
  let woken = standing.taken.handed();

  assert_eq!(woken.len(), 1);
  assert_eq!(woken[0].message_id, 3);
  assert_eq!(woken[0].files, [1]);
}

#[tokio::test]
async fn a_rule_subjects_file_wakes_only_on_the_grounds_words_do_and_rides_the_call_after_it() {
  let (scratch, _data, standing) = stood(&[-140]).await;

  shared(&scratch, &[-140]).await;

  standing.agency.registering(vec![
    registration(AGENT, "Agent A", vec![ADDRESS], None),
    registration("agent-b", "Agent B", vec!["agent-b"], None),
  ]);

  // The rule names the sender, which is heard in owner-only mode but is no ground: with no caption and the
  // window closed, neither the picture nor the document wakes anybody.
  sent_file(&standing, inbound(-140, 1, 55, "[picture]"), room(), None, picture()).await;
  sent_file(&standing, inbound(-140, 2, 55, "[file a.pdf]"), room(), None, document()).await;
  assert!(standing.taken.handed().is_empty());

  // The same picture under a caption that calls the agent wakes it, the document riding ahead of it.
  sent_file(
    &standing,
    inbound(-140, 3, 55, "[picture] agent-a what is this"),
    room(),
    Some("agent-a what is this"),
    picture(),
  )
  .await;

  let woken = standing.taken.handed();

  assert_eq!(woken.len(), 1);
  assert_eq!(woken[0].message_id, 3);
  assert_eq!(woken[0].files, [2]);
}

#[tokio::test]
async fn a_picture_wakes_the_agent_inside_the_rooms_open_window_and_in_the_owners_own_chat() {
  let (scratch, _data, standing) = stood(&[-141, OWNER]).await;

  shared(&scratch, &[-141]).await;

  standing.agency.registering(vec![
    registration(AGENT, "Agent A", vec![ADDRESS], None),
    registration("agent-b", "Agent B", vec!["agent-b"], None),
  ]);
  everyone_heard(&scratch).await;

  // A member's picture with no caption, the window closed, wakes nobody; inside the open window it does.
  sent_file(&standing, inbound(-141, 1, 56, "[picture]"), room(), None, picture()).await;
  assert!(standing.taken.handed().is_empty());
  opened(&scratch, -141, AGENT, 4_102_444_800_000).await;
  sent_file(&standing, inbound(-141, 2, 56, "[picture]"), room(), None, picture()).await;
  // The owner's picture in the owner's own chat needs no caption.
  sent_file(&standing, inbound(OWNER, 1, OWNER, "[picture]"), owners_room(), None, picture()).await;

  let woken = standing
    .taken
    .handed()
    .into_iter()
    .map(|one| (one.chat_id, one.message_id))
    .collect::<Vec<(i64, i64)>>();

  assert_eq!(woken, [(-141, 2), (OWNER, 1)]);
}

#[tokio::test]
async fn a_room_the_rest_closes_hands_its_round_over_marked_so_and_the_owners_chat_waits_alike() {
  let (scratch, _data, standing) = stood(&[-125, OWNER]).await;

  named(&scratch, &[-125]).await;

  standing
    .agency
    .registering([registration(AGENT, "Agent A", vec![ADDRESS], None)].to_vec());
  standing.agency.at_rest(Rest {
    resting: true,
    until: Some(4_102_444_800),
    kind: Some(RestKind::Outage),
  });

  standing
    .receiver
    .message(&inbound(-125, 1, OWNER, "are you there"), &Context::default(), room())
    .await
    .unwrap();
  standing
    .receiver
    .message(&inbound(OWNER, 1, OWNER, "are you there"), &Context::default(), owners_room())
    .await
    .unwrap();

  // With the agent's road closed by the rest, neither the closed room's round nor the owner's chat's is taken: the
  // owner's words wait for the rest to lift.
  assert!(standing.taken.handed().is_empty());

  // The agent's road answering through the rest takes the rounds again.
  standing.agency.answering_on_their_roads(vec![AGENT.to_owned()]);
  standing
    .receiver
    .message(&inbound(-125, 2, OWNER, "agent-a, still there"), &Context::default(), room())
    .await
    .unwrap();
  standing
    .receiver
    .message(&inbound(OWNER, 2, OWNER, "still there?"), &Context::default(), owners_room())
    .await
    .unwrap();

  assert_eq!(standing.taken.handed().len(), 2);
}

#[tokio::test]
async fn the_rest_silences_a_room_only_for_an_agent_whose_own_road_it_closes() {
  let (_scratch, _data, standing) = stood(&[-126, OWNER]).await;

  standing.agency.at_rest(Rest {
    resting: true,
    until: Some(4_102_444_800),
    kind: Some(RestKind::Outage),
  });
  standing.agency.answering_on_their_roads(vec!["agent-b".to_owned()]);

  // The default answerer's road is closed and another supervisor's answers through the rest: the room is silent
  // for the first and open for the second, and the owner's chat is silent for the first alike.
  assert!(health::silenced(&standing.receiver, AGENT, -126).await);
  assert!(!health::silenced(&standing.receiver, "agent-b", -126).await);
  assert!(health::silenced(&standing.receiver, AGENT, OWNER).await);
}

#[tokio::test]
async fn a_chat_service_member_with_an_account_calls_their_own_supervisor_into_a_group_room_by_name() {
  let (scratch, _data, standing) = stood(&[-161]).await;
  let member = 9411;

  standing.web.linking(member, "81".to_owned());

  let mut own = registration("agent-c", "Agent C", vec!["agent-c"], None);
  own.row.insert("ownerAccount".to_owned(), json!(81));
  standing
    .agency
    .registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None), own]);
  everyone_heard(&scratch).await;

  // Words the chat service carrying the room handed over are a member's: the call reaches the member's own
  // supervisor with no grant, though the room names the default answerer alone.
  standing
    .receiver
    .message(&inbound(-161, 1, member, "agent-c, sum this up"), &Context::default(), room())
    .await
    .unwrap();

  let woken = standing.taken.handed();

  assert_eq!(woken.len(), 1, "{woken:?}");
  assert_eq!(woken[0].message_id, 1);

  // A word that does not name it wakes it not.
  standing
    .receiver
    .message(&inbound(-161, 2, member, "thanks all"), &Context::default(), room())
    .await
    .unwrap();
  assert_eq!(standing.taken.handed().len(), 1);
}

#[tokio::test]
async fn one_who_is_no_member_of_the_room_calls_no_supervisor_into_it() {
  let (scratch, _data, standing) = stood(&[-163]).await;
  let outsider = 9413;
  let on_the_record = |message_id: i64| Inbound {
    via: bmo_receiver::roads::Road::Record.key().into(),
    ..inbound(-163, message_id, outsider, "agent-c, sum this up")
  };

  standing.web.linking(outsider, "83".to_owned());

  let mut own = registration("agent-c", "Agent C", vec!["agent-c"], None);
  own.row.insert("ownerAccount".to_owned(), json!(83));
  standing
    .agency
    .registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None), own]);
  everyone_heard(&scratch).await;

  // Words on the record of an account the room does not hold among its members wake nobody, called by name or
  // not: membership is the call right, and no grant stands in for it.
  standing.receiver.message(&on_the_record(1), &Context::default(), room()).await.unwrap();
  standing.receiver.message(&on_the_record(2), &Context::default(), room()).await.unwrap();
  assert!(standing.taken.handed().is_empty(), "{:?}", standing.taken.handed());
}

#[tokio::test]
async fn a_room_keeps_membership_as_the_call_right_though_it_names_supervisors() {
  let (scratch, _data, standing) = stood(&[-166]).await;
  let member = 9416;

  standing.web.linking(member, "86".to_owned());

  let mut own = registration("agent-c", "Agent C", vec!["agent-c"], None);
  own.row.insert("ownerAccount".to_owned(), json!(86));
  standing.agency.registering(vec![
    registration(AGENT, "Agent A", vec![ADDRESS], None),
    registration("agent-b", "Agent B", vec!["agent-b"], None),
    own,
  ]);
  everyone_heard(&scratch).await;

  scratch
    .run(
      r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES (-166, 'agent-b')"#,
      vec![],
    )
    .await;

  // The room names agent-b: membership stays the call right in every room, so the member's own off-list
  // supervisor is woken by the call, and agent-b, which the words do not call, is not.
  standing
    .receiver
    .message(&inbound(-166, 1, member, "agent-c, sum this up"), &Context::default(), room())
    .await
    .unwrap();

  let woken = standing.taken.handed();

  assert_eq!(woken.len(), 1, "{woken:?}");
  assert_eq!(woken[0].agent, "agent-c");
}

// A supervisor with no account of its own in a room answers only in the owner's account, so where the room's
// service does not take that account it is called by nobody, and the default answerer, whose account the
// service's is, is woken as ever.
#[tokio::test]
async fn a_supervisor_that_could_only_answer_in_an_owners_account_the_room_does_not_take_is_woken_nowhere()
{
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let chat = Arc::new(StandInChat::new("road-a").holding(&[-167]));

  chat.moding(bmo_chat_client::ChatVoice::HumanAvatar, bmo_chat_client::ChatModeStanding::Inactive);

  let standing = woken(standing(scratch.db(), DataRoot::new(data.path()), vec![chat]));

  rows::allow_chat(scratch.db(), -167).await.unwrap();
  standing.agency.registering(vec![
    registration(AGENT, "Agent A", vec![ADDRESS], None),
    registration("agent-b", "Agent B", vec!["agent-b"], None),
  ]);
  shared(&scratch, &[-167]).await;

  standing
    .receiver
    .message(&inbound(-167, 1, OWNER, "agent-b, sum this up"), &Context::default(), room())
    .await
    .unwrap();

  assert!(standing.taken.handed().is_empty(), "{:?}", standing.taken.handed());

  standing
    .receiver
    .message(
      &inbound(-167, 2, OWNER, &format!("{ADDRESS}, sum this up")),
      &Context::default(),
      room(),
    )
    .await
    .unwrap();

  let woken = standing.taken.handed();

  assert_eq!(woken.len(), 1, "{woken:?}");
  assert_eq!(woken[0].agent, AGENT);
}

// Every supervisor's session stands on this machine, so the machine its account is bound to decides nothing: the
// supervisor is woken while that machine is not attached, the administrator's and any other account's alike, and only
// an account that has left is woken nowhere (docs/wake.md, 「Who reaches the session」).
#[tokio::test]
async fn a_supervisor_is_woken_whatever_its_account_s_machine_and_nowhere_once_the_account_left() {
  let (scratch, _data, standing) = stood(&[-162]).await;
  let member = 9412;

  standing.web.linking(member, "82".to_owned());

  let mut own = registration("agent-c", "Agent C", vec!["agent-c"], None);
  own.row.insert("ownerAccount".to_owned(), json!(82));
  standing
    .agency
    .registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None), own]);
  everyone_heard(&scratch).await;

  // Bound to a machine the hub does not have attached, the account's supervisor is woken all the same.
  standing.web.binding("82", false);
  standing
    .receiver
    .message(&inbound(-162, 1, member, "agent-c, sum this up"), &Context::default(), room())
    .await
    .unwrap();

  let woken = standing.taken.handed();

  assert_eq!(woken.len(), 1, "{woken:?}");
  assert_eq!((woken[0].agent.as_str(), woken[0].message_id), ("agent-c", 1));

  // The administrator's account, its machine not attached, is woken the same way.
  standing.web.admin("82".to_owned());
  standing
    .receiver
    .message(&inbound(-162, 2, member, "agent-c, sum this up"), &Context::default(), room())
    .await
    .unwrap();
  assert_eq!(standing.taken.handed().len(), 2);

  // Left, the account's supervisor is woken nowhere again, attached or not.
  standing.web.nodes.lock().unwrap().insert(
    "82".to_owned(),
    UserNode {
      agent: Some("u82".to_owned()),
      attached: true,
      left: true,
    },
  );
  standing
    .receiver
    .message(&inbound(-162, 3, member, "agent-c, sum this up"), &Context::default(), room())
    .await
    .unwrap();
  assert_eq!(standing.taken.handed().len(), 2);
}

#[test]
fn a_supervisor_stands_in_a_room_where_one_of_its_accounts_on_that_service_is_a_member() {
  let agent = agents::Designated {
    name: "agent-b".to_owned(),
    call_names: vec![],
    window_seconds: None,
    owner_account: Some(77),
    owner_unit: None,
    default_answerer: false,
    name_tag: agents::default_name_tag("agent-b"),
    accounts: vec![("telegram".to_owned(), "1234567".to_owned()), ("discord".to_owned(), "99".to_owned())],
  };

  assert!(agent.stands_among("telegram", &[5, 1_234_567]));
  assert!(
    !agent.stands_among("telegram", &[5, 99]),
    "an account of another service is no member here"
  );
  assert!(agent.stands_among("discord", &[99]));
  assert!(!agent.stands_among("kakao", &[1_234_567]));
}

// "A supervisor whose account stands in a chat service's room answers it, named or not": inviting its account calls
// it in, and as a group room's default answerer did, it waits for its name rather than taking the room as its own.
#[tokio::test]
async fn a_supervisor_whose_account_stands_in_a_group_room_answers_it_when_called_and_never_alone() {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let room_id = -160;
  let chat = Arc::new(
    StandInChat::new("road-a")
      .holding(&[room_id])
      .canning(&[bmo_chat_client::ChatCapability::MemberList])
      .membering(
        room_id,
        vec![bmo_chat_client::ChatMember {
          person: Some(4_242),
          name: "Agent A's bot".to_owned(),
          status_message: None,
        }],
      ),
  );
  let standing = woken(standing(scratch.db(), DataRoot::new(data.path()), vec![chat]));
  let mut agent = registration(AGENT, "Agent A", vec![ADDRESS], None);

  agent.row.insert(
    "accounts".to_owned(),
    serde_json::json!([{ "service": "road-a", "number": "4242", "secret": "a-bot" }]),
  );
  standing.agency.registering(vec![agent]);
  rows::allow_chat(scratch.db(), room_id).await.unwrap();

  let (answerers, alone) =
    agents::room_designated(&standing.receiver, room_id, room(), WAKE).await.unwrap();

  assert_eq!(answerers.iter().map(|one| one.name.as_str()).collect::<Vec<_>>(), [AGENT]);
  assert!(!alone, "a supervisor its account called in waits for its name");
}

// "A supervisor standing in a room may be turned off there": it stays and answers nothing, and a room whose every
// supervisor is off is answered by nobody rather than by the default answerer.
#[tokio::test]
async fn a_supervisor_turned_off_in_a_room_answers_nothing_there_until_it_is_on_again() {
  let (scratch, _data, standing) = stood(&[-170]).await;

  shared(&scratch, &[-170]).await;
  standing.agency.registering(vec![
    registration(AGENT, "Agent A", vec![ADDRESS], None),
    registration("agent-b", "Agent B", vec!["agent-b"], None),
  ]);

  agents::turn(scratch.db(), -170, "agent-b", false).await.unwrap();

  let (answerers, alone) = agents::room_designated(&standing.receiver, -170, room(), WAKE).await.unwrap();

  assert_eq!(answerers.iter().map(|one| one.name.as_str()).collect::<Vec<_>>(), [AGENT]);
  assert!(
    !alone,
    "a chat service's group room is never answered alone, its one supervisor on included"
  );

  agents::turn(scratch.db(), -170, AGENT, false).await.unwrap();

  let (answerers, _) = agents::room_designated(&standing.receiver, -170, room(), WAKE).await.unwrap();

  assert!(answerers.is_empty(), "a room whose every supervisor is off is answered by nobody");

  agents::turn(scratch.db(), -170, "agent-b", true).await.unwrap();

  let (answerers, _) = agents::room_designated(&standing.receiver, -170, room(), WAKE).await.unwrap();

  assert_eq!(answerers.iter().map(|one| one.name.as_str()).collect::<Vec<_>>(), ["agent-b"]);
}

// "In a one-to-one, a supervisor's own account is the room's alone": a person's private chat with a supervisor's
// own bot is that supervisor's to answer alone, while the default answerer's account, the service's own, calls
// nobody into a one-to-one.
#[tokio::test]
async fn a_supervisors_own_account_answers_its_one_to_one_alone_and_the_default_answerers_calls_nobody_in()
{
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let (own, services) = (-8_100_000_000_000, 4_343);
  let member = |person: i64| bmo_chat_client::ChatMember {
    person: Some(person),
    name: String::new(),
    status_message: None,
  };
  let chat = Arc::new(
    StandInChat::new("road-a")
      .holding(&[own, services])
      .canning(&[bmo_chat_client::ChatCapability::MemberList])
      .privating(own, 4_343)
      .privating(services, 4_343)
      .membering(own, vec![member(4_343), member(7_070)])
      .membering(services, vec![member(4_343), member(6_060)]),
  );
  let standing = woken(standing(scratch.db(), DataRoot::new(data.path()), vec![chat]));
  let mut default = registration(AGENT, "Agent A", vec![ADDRESS], None);
  let mut other = registration("agent-b", "Agent B", vec!["agent-b"], None);

  default.row.insert(
    "accounts".to_owned(),
    serde_json::json!([{ "service": "road-a", "number": "6060", "secret": "a" }]),
  );
  other.row.insert(
    "accounts".to_owned(),
    serde_json::json!([{ "service": "road-a", "number": "7070", "secret": "b" }]),
  );
  standing.agency.registering(vec![default, other]);

  let facts = standing.receiver.roads().room_facts(own).await.unwrap();
  let (answerers, alone) = agents::room_designated(&standing.receiver, own, facts, WAKE).await.unwrap();

  assert_eq!(answerers.iter().map(|one| one.name.as_str()).collect::<Vec<_>>(), ["agent-b"]);
  assert!(alone, "a supervisor's own one-to-one is its alone");

  let facts = standing.receiver.roads().room_facts(services).await.unwrap();
  let (answerers, _) = agents::room_designated(&standing.receiver, services, facts, WAKE).await.unwrap();

  assert!(answerers.iter().all(|one| one.name != "agent-b"), "{answerers:?}");

  // A person's words in the supervisor's own one-to-one wake it though no list holds the room.
  let facts = standing.receiver.roads().room_facts(own).await.unwrap();

  standing
    .receiver
    .message(&inbound(own, 1, 4_343, "hello there"), &Context::default(), facts)
    .await
    .unwrap();

  assert_eq!(standing.taken.handed().iter().map(|handed| handed.chat_id).collect::<Vec<_>>(), [own]);
  assert_eq!(answerers.len(), 1, "the default answerer answers the service's own one-to-one as ever");
}

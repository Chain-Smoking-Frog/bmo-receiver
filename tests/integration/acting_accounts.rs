//! The two reads the agent verbs stand on (docs/verbs.md, 「Who may act」): the account a supervisor's verbs act as,
//! the account the agency registers as its own owner and never another's, the platform administrator's alone for a
//! call naming none; and the web unit's entry check relayed for a room, as the console asks it before letting a
//! person in or taking one out. Beside the account, a call naming a supervisor is answered with `personalRound`,
//! whether the round it carries now answers that account's own words and nobody else's, read off the record
//! `tests/integration/answering_rounds.rs` follows.

use axum::http::StatusCode;
use serde_json::{Value, json};

use receiver_ports::agency::{Agent, TypedLine};
use receiver_ports::web::{EntryAct, EntryCheck};

use bmo_receiver::chat::conversation::{Answering, HeardMessage};

use crate::integration::common::Scratch;
use crate::integration::common::queue::{Front, get, stood};
use crate::integration::common::units::{AGENT, OWNER};

const OWNED: &str = "agent-e";

// The account `OWNED` acts as, and the people's words the round it carries may hold: senders the web unit links to
// that account, one it links to another, and one it links to nothing.
const ACCOUNT: i64 = 88;
const HIS: i64 = 300;
const HIS_OTHER: i64 = 301;
const THEIRS: i64 = 302;
const UNLINKED: i64 = 303;

// A group room, a room kept as the account's own private one, and one the record keeps nothing of.
const GROUP: i64 = -910;
const PRIVATE: i64 = -911;
const UNKEPT: i64 = -912;

// The supervisor standing with its owner account, the web unit naming the administrator.
fn supervisor(front: &Front) {
  front.standing.agency.registering(vec![agent(AGENT, None), agent(OWNED, Some(ACCOUNT))]);
  front.standing.web.admin("1".to_owned());
  front.standing.web.admin("1".to_owned());
}

// The account `OWNED` acts as, asked of the route with the round it carries recorded as `carrying`.
async fn asked(front: &Front, carrying: Option<Answering>) -> Value {
  front.standing.taken.carrying(carrying);

  let (status, answer) = get(front, &format!("/acting-account?supervisor={OWNED}")).await;

  assert_eq!(status, StatusCode::OK, "{answer}");

  answer
}

// The room kept as an account's own private one.
async fn private_to(front: &Front, room: i64, account: i64) {
  crate::integration::common::kept_private_to(&front.standing.receiver, room, account).await;
}

fn agent(name: &str, owner: Option<i64>) -> Agent {
  let mut row = serde_json::Map::new();

  if let Some(account) = owner {
    row.insert("ownerAccount".to_owned(), json!(account));
  }

  Agent {
    name: name.to_owned(),
    label: None,
    awake: true,
    brain_folder: None,
    row,
  }
}

#[tokio::test]
async fn a_named_supervisor_acts_as_its_own_owner_account_alone() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  front.standing.agency.registering(vec![agent(AGENT, None), agent(OWNED, Some(88))]);
  front.standing.web.admin("1".to_owned());
  front.standing.web.admin("1".to_owned());

  let (status, owned) = get(&front, &format!("/acting-account?supervisor={OWNED}")).await;

  assert_eq!(status, StatusCode::OK, "{owned}");
  // Carrying no round, the supervisor answers nobody's own.
  assert_eq!(
    owned,
    json!({
      "supervisor": OWNED,
      "account": 88,
      "administrator": false,
      "personalRound": false,
      // An account that is not the administrator's is answered its own ground: the home the agency names for
      // it, and the work folder of the one agent it owns. It stands in no room yet, so no room folder is in it.
      "folders": ["/isolation/88/home", "/workspaces/agent-e/scratch"],
    })
  );
}

/// The room an account is a member of in the console, kept as its row.
async fn member_of(scratch: &Scratch, room: i64, account: i64) {
  scratch
    .run(
      r#"INSERT INTO "room_accounts" ("chat_id", "account", "added_by", "added_at") VALUES ($1, $2, 1, 1)"#,
      vec![room.into(), account.into()],
    )
    .await;
}

#[tokio::test]
async fn an_account_standing_in_rooms_is_answered_their_folders_beside_its_own() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  supervisor(&front);
  member_of(&scratch, GROUP, ACCOUNT).await;
  member_of(&scratch, -913, 99).await;
  private_to(&front, PRIVATE, ACCOUNT).await;

  let answer = asked(&front, None).await;
  let root = front.data.path();

  assert_eq!(
    answer["folders"],
    json!([
      "/isolation/88/home",
      "/workspaces/agent-e/scratch",
      root.join("collected").join(PRIVATE.to_string()),
      root.join("images").join(PRIVATE.to_string()),
      root.join("outbox").join(PRIVATE.to_string()),
      root.join("collected").join(GROUP.to_string()),
      root.join("images").join(GROUP.to_string()),
      root.join("outbox").join(GROUP.to_string()),
    ]),
    "the agency's answer first, then every room it stands in, the private one among them, each with its three \
     folders, and nothing of a room it does not stand in"
  );
  assert!(
    !answer["folders"]
      .as_array()
      .unwrap()
      .iter()
      .any(|folder| folder.as_str().unwrap().contains("-913")),
    "another account's room holds no folder in this answer"
  );
}

#[tokio::test]
async fn the_administrator_s_own_supervisor_is_answered_its_own_ground() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  front.standing.agency.registering(vec![agent("agent-admin", Some(1))]);
  front.standing.web.admin("1".to_owned());
  front.standing.web.admin("1".to_owned());

  let (status, answer) = get(&front, "/acting-account?supervisor=agent-admin").await;

  assert_eq!(status, StatusCode::OK, "{answer}");
  assert_eq!(answer["administrator"], json!(true));
  assert!(
    answer["folders"].as_array().is_some_and(|folders| !folders.is_empty()),
    "a platform administrator's account is answered its own folders as any other's: {answer}"
  );
}

#[tokio::test]
async fn a_room_s_rounds_are_answered_with_every_speaker_and_a_named_message_with_its_own() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  supervisor(&front);
  front.standing.web.linking(HIS, ACCOUNT.to_string());
  front.standing.web.linking(THEIRS, "99".to_owned());

  let speaking = async |rounds: Vec<Answering>, query: &str| {
    front.standing.taken.carrying_each(rounds);

    let (status, answer) = get(&front, &format!("/rooms/{GROUP}/speaking{query}")).await;

    assert_eq!(status, StatusCode::OK, "{answer}");

    answer
  };
  let said =
    |accounts: &[i64], unknown: bool| json!({ "accounts": accounts, "unknown": unknown, "carried": true });
  let group = || Answering::of(GROUP).holding([HIS]);
  let bystander = || Answering::of(GROUP).holding([THEIRS]);
  let elsewhere = Answering::of(PRIVATE).holding([UNLINKED]);

  assert_eq!(speaking(vec![], "").await["carried"], json!(false));
  assert_eq!(speaking(vec![Answering::of(GROUP)], "").await, said(&[], false), "no person's words");
  assert_eq!(speaking(vec![group(), bystander(), elsewhere], "").await, said(&[ACCOUNT, 99], false));
  assert_eq!(speaking(vec![group().holding([UNLINKED])], "").await, said(&[ACCOUNT], true));
  assert_eq!(speaking(vec![group().brought_in()], "").await, said(&[ACCOUNT], true));
  assert_eq!(speaking(vec![group().unattributed()], "").await, said(&[ACCOUNT], true));

  let line = |message_id, sender| HeardMessage {
    room: GROUP,
    message_id,
    sender,
  };

  front
    .standing
    .taken
    .hearing(GROUP, vec![line(5, HIS), line(6, THEIRS), line(7, UNLINKED)]);

  let round = || vec![group().holding([THEIRS, UNLINKED])];

  assert_eq!(speaking(round(), "?message=5").await, said(&[ACCOUNT], false), "a bystander beside it");
  assert_eq!(speaking(round(), "?message=7").await, said(&[], true));
  assert_eq!(speaking(round(), "?message=8").await, said(&[], true), "a message no round holds");
}

#[tokio::test]
async fn a_round_whose_every_speaker_is_of_the_account_is_that_account_s_own() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  supervisor(&front);
  front.standing.web.linking(HIS, ACCOUNT.to_string());
  front.standing.web.linking(HIS_OTHER, ACCOUNT.to_string());

  let answer = asked(&front, Some(Answering::of(GROUP).holding([HIS, HIS_OTHER]))).await;

  assert_eq!(
    answer["personalRound"],
    json!(true),
    "a group room is judged the same as a private one: {answer}"
  );
}

#[tokio::test]
async fn a_round_holding_another_person_s_words_is_nobody_s_own() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  supervisor(&front);
  front.standing.web.linking(HIS, ACCOUNT.to_string());
  front.standing.web.linking(HIS_OTHER, ACCOUNT.to_string());
  front.standing.web.linking(THEIRS, "99".to_owned());

  // One speaker of another account among them, in the owner's own private room, leaves the round nobody's own.
  let private = asked(&front, Some(Answering::of(PRIVATE).holding([HIS, THEIRS]))).await;

  assert_eq!(private["personalRound"], json!(false), "{private}");

  let group = asked(&front, Some(Answering::of(GROUP).holding([HIS, HIS_OTHER, THEIRS]))).await;

  assert_eq!(group["personalRound"], json!(false), "{group}");
}

#[tokio::test]
async fn one_other_person_s_round_beside_his_own_leaves_a_call_that_names_neither_closed() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  supervisor(&front);
  front.standing.web.linking(HIS, ACCOUNT.to_string());
  front.standing.web.linking(THEIRS, "99".to_owned());

  for (other, personal) in [(HIS, true), (THEIRS, false)] {
    front
      .standing
      .taken
      .carrying_each(vec![Answering::of(PRIVATE).holding([HIS]), Answering::of(GROUP).holding([other])]);

    let (_, answer) = get(&front, &format!("/acting-account?supervisor={OWNED}")).await;

    assert_eq!(answer["personalRound"], json!(personal), "{answer}");
  }
}

#[tokio::test]
async fn a_call_naming_its_room_is_judged_by_that_room_s_rounds_alone() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  supervisor(&front);
  front.standing.web.linking(HIS, ACCOUNT.to_string());
  front.standing.web.linking(THEIRS, "99".to_owned());

  let his = || Answering::of(PRIVATE).holding([HIS]);
  let cases = [
    (vec![his(), Answering::of(GROUP).holding([THEIRS])], Some(PRIVATE), true),
    (vec![his(), Answering::of(GROUP).holding([THEIRS])], Some(GROUP), false),
    (vec![his(), Answering::of(GROUP).holding([THEIRS])], None, false),
    (vec![his()], Some(GROUP), false),
    (vec![his(), Answering::of(PRIVATE).holding([THEIRS])], Some(PRIVATE), false),
  ];

  for (rounds, room, personal) in cases {
    front.standing.taken.carrying_each(rounds);

    let named = room.map(|room| format!("&room={room}")).unwrap_or_default();
    let (status, answer) = get(&front, &format!("/acting-account?supervisor={OWNED}{named}")).await;

    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["personalRound"], json!(personal), "room {room:?}: {answer}");
  }
}

#[tokio::test]
async fn a_speaker_the_web_unit_links_to_no_account_is_somebody_else() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  supervisor(&front);
  front.standing.web.linking(HIS, ACCOUNT.to_string());

  let answer = asked(&front, Some(Answering::of(GROUP).holding([HIS, UNLINKED]))).await;

  assert_eq!(answer["personalRound"], json!(false), "{answer}");
}

#[tokio::test]
async fn a_round_of_no_peoples_words_is_a_person_s_own_only_in_his_own_private_room() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  supervisor(&front);
  private_to(&front, PRIVATE, ACCOUNT).await;

  // A notice, a quiet instruction or an agent's line answers the person whose room it is his alone.
  let own = asked(&front, Some(Answering::of(PRIVATE))).await;

  assert_eq!(own["personalRound"], json!(true), "{own}");

  let shared = asked(&front, Some(Answering::of(GROUP))).await;

  assert_eq!(shared["personalRound"], json!(false), "{shared}");

  // A room the record keeps no privacy of is nobody's own private room.
  let sealed = asked(&front, Some(Answering::of(UNKEPT))).await;

  assert_eq!(sealed["personalRound"], json!(false), "{sealed}");
}

#[tokio::test]
async fn a_round_holding_a_word_brought_in_from_elsewhere_is_nobody_s_own_in_any_room() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  supervisor(&front);
  private_to(&front, PRIVATE, ACCOUNT).await;
  front.standing.web.linking(HIS, ACCOUNT.to_string());

  // The room is the account's own and the only speaker his: the word carried in from another room settles it.
  let relayed = asked(&front, Some(Answering::of(PRIVATE).brought_in())).await;

  assert_eq!(relayed["personalRound"], json!(false), "{relayed}");

  let among = asked(&front, Some(Answering::of(PRIVATE).holding([HIS]).brought_in())).await;

  assert_eq!(among["personalRound"], json!(false), "{among}");
}

#[tokio::test]
async fn a_round_holding_a_word_no_sender_names_is_nobody_s_own_in_any_room() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  supervisor(&front);
  private_to(&front, PRIVATE, ACCOUNT).await;
  front.standing.web.linking(HIS, ACCOUNT.to_string());

  // The one speaker is his and the room is his own private one: a word the record gives no sender to answers for
  // nobody, so the round is nobody's own.
  let answer = asked(&front, Some(Answering::of(PRIVATE).holding([HIS]).unattributed())).await;

  assert_eq!(answer["personalRound"], json!(false), "{answer}");
}

#[tokio::test]
async fn a_web_unit_answering_nothing_links_no_speaker() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  supervisor(&front);
  front.standing.web.linking(HIS, ACCOUNT.to_string());
  // The link is what cannot be read; the route's own reads stand, so the call is answered rather than refused.
  front.standing.web.linking_nothing();

  let answer = asked(&front, Some(Answering::of(GROUP).holding([HIS]))).await;

  assert_eq!(answer["account"], json!(ACCOUNT), "{answer}");
  assert_eq!(
    answer["personalRound"],
    json!(false),
    "a link that cannot be read leaves the round nobody's own: {answer}"
  );
}

// The typed line the agency reads the supervisor's program on, typed by `typed_by`.
fn typed(typed_by: Option<i64>) -> Option<TypedLine> {
  Some(TypedLine {
    started_at: 10,
    typed_by,
  })
}

#[tokio::test]
async fn a_line_its_owner_typed_into_the_program_is_his_own_round_and_no_one_else_s() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  supervisor(&front);

  front.standing.agency.typing(typed(Some(ACCOUNT)));
  let own = asked(&front, None).await;
  assert_eq!(own["personalRound"], json!(true), "the owner's own typed line opens his round: {own}");

  front.standing.agency.typing(typed(Some(ACCOUNT + 1)));
  let other = asked(&front, None).await;
  assert_eq!(
    other["personalRound"],
    json!(false),
    "another account's typed line opens nothing: {other}"
  );

  front.standing.agency.typing(typed(None));
  let unknown = asked(&front, None).await;
  assert_eq!(
    unknown["personalRound"],
    json!(false),
    "a typist no account names opens nothing: {unknown}"
  );

  // Once the agency reads no typed line, the round is judged by its own record alone: none carried opens nothing.
  front.standing.agency.typing(None);
  let ended = asked(&front, None).await;
  assert_eq!(ended["personalRound"], json!(false), "{ended}");
}

#[tokio::test]
async fn a_typed_line_opens_nothing_while_a_room_s_own_program_or_another_s_round_answers_beside_it() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  supervisor(&front);
  front.standing.web.linking(HIS, ACCOUNT.to_string());
  front.standing.web.linking(THEIRS, (ACCOUNT + 1).to_string());
  front.standing.agency.typing(typed(Some(ACCOUNT)));

  front.standing.taken.room_lane_carrying(true);
  let room = asked(&front, None).await;
  assert_eq!(room["personalRound"], json!(false), "a room's program may be the one calling: {room}");
  front.standing.taken.room_lane_carrying(false);

  let theirs = asked(&front, Some(Answering::of(GROUP).holding([THEIRS]))).await;
  assert_eq!(
    theirs["personalRound"],
    json!(false),
    "another person's round in the same program: {theirs}"
  );

  let his = asked(&front, Some(Answering::of(GROUP).holding([HIS]))).await;
  assert_eq!(his["personalRound"], json!(true), "a round of his own beside his typed line: {his}");
}

#[tokio::test]
async fn the_refusals_of_the_route_stay_first_whatever_round_is_carried() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  supervisor(&front);
  front.standing.taken.carrying(Some(Answering::of(PRIVATE).holding([HIS])));
  front.standing.web.linking(HIS, ACCOUNT.to_string());

  let (status, unknown) = get(&front, "/acting-account?supervisor=agent-z").await;

  assert_eq!(status, StatusCode::NOT_FOUND, "{unknown}");
  assert_eq!(unknown["code"], "unknown-supervisor");
  assert_eq!(unknown.get("personalRound"), None, "a refusal answers no field");

  // A supervisor with no owner account is still refused, and never handed the administrator to act as.
  front.standing.agency.registering(vec![agent(AGENT, None), agent(OWNED, None)]);
  front.standing.receiver.forget_agents();
  front.standing.web.admin("1".to_owned());

  let (status, ownerless) = get(&front, &format!("/acting-account?supervisor={OWNED}")).await;

  assert_eq!(status, StatusCode::CONFLICT, "{ownerless}");
  assert_eq!(ownerless["code"], "no-owner-account");
  assert!(ownerless["error"].as_str().is_some_and(|why| why.contains(OWNED)), "{ownerless}");
}

#[tokio::test]
async fn a_call_naming_no_agent_is_refused() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  front.standing.agency.registering(vec![agent(AGENT, None)]);

  // A call naming no agent acts as no account, whoever administers the platform.
  front.standing.web.admin("1".to_owned());

  let (status, none) = get(&front, "/acting-account").await;

  assert_eq!(status, StatusCode::CONFLICT, "{none}");
  assert_eq!(none["code"], "no-agent");
}

#[tokio::test]
async fn the_entry_check_is_relayed_as_the_web_unit_answers_it() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;
  let room = -153;

  scratch.message(room, 1, OWNER).await;
  front.standing.web.letting(EntryCheck {
    room,
    actor: "7".to_owned(),
    user: "9".to_owned(),
    act: EntryAct::LetIn,
  });

  let (status, allowed) = get(&front, &format!("/rooms/{room}/accounts/9/entry?by=7&act=let-in")).await;

  assert_eq!(status, StatusCode::OK, "{allowed}");
  assert_eq!(
    allowed,
    json!({ "room": room, "account": 9, "by": 7, "act": "let-in", "allowed": true })
  );

  let (_, refused) = get(&front, &format!("/rooms/{room}/accounts/9/entry?by=7&act=take-out")).await;

  assert_eq!(refused["allowed"], false);

  let (status, unheld) = get(&front, "/rooms/-154/accounts/9/entry?by=7&act=let-in").await;

  assert_eq!(status, StatusCode::NOT_FOUND, "{unheld}");

  let (status, wrong) = get(&front, &format!("/rooms/{room}/accounts/9/entry?by=7&act=own")).await;

  assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");
}

#[tokio::test]
async fn a_supervisor_filed_under_a_unit_acts_as_no_account() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;
  let mut filed = agent(OWNED, None);

  filed.row.insert("ownerUnit".to_owned(), json!(12));
  front.standing.agency.registering(vec![agent(AGENT, None), filed]);
  front.standing.web.admin("1".to_owned());

  let (status, answer) = get(&front, &format!("/acting-account?supervisor={OWNED}")).await;

  assert_eq!(status, StatusCode::CONFLICT, "{answer}");
  assert_eq!(answer["code"], "units-supervisor");
}

// The ground the named agent stands on, asked of the route that answers whose ground it is.
async fn ground_of(front: &Front, agent: &str) -> (StatusCode, Value) {
  get(front, &format!("/acting-ground?supervisor={agent}")).await
}

#[tokio::test]
async fn a_supervisor_stands_on_its_owner_account_s_ground_as_that_account_s_user() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  supervisor(&front);
  member_of(&scratch, GROUP, ACCOUNT).await;

  let (status, answer) = ground_of(&front, OWNED).await;
  let root = front.data.path();

  assert_eq!(status, StatusCode::OK, "{answer}");
  assert_eq!(answer["subject"], "user:88");
  assert_eq!(answer["account"], json!(ACCOUNT));
  assert_eq!(answer["unit"], Value::Null);
  assert_eq!(
    answer["folders"],
    json!([
      "/isolation/88/home",
      "/workspaces/agent-e/scratch",
      root.join("collected").join(GROUP.to_string()),
      root.join("images").join(GROUP.to_string()),
      root.join("outbox").join(GROUP.to_string()),
    ])
  );
}

#[tokio::test]
async fn a_unit_s_agent_stands_on_its_unit_s_ground_and_the_rooms_that_name_it() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;
  let mut filed = agent(OWNED, None);

  filed.row.insert("ownerUnit".to_owned(), json!(12));
  front.standing.agency.registering(vec![agent(AGENT, Some(ACCOUNT)), filed]);
  member_of(&scratch, -913, ACCOUNT).await;
  scratch
    .run(
      r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2)"#,
      vec![GROUP.into(), OWNED.into()],
    )
    .await;

  let (status, answer) = ground_of(&front, OWNED).await;
  let root = front.data.path();

  assert_eq!(status, StatusCode::OK, "{answer}");
  assert_eq!(answer["subject"], "unit:12");
  assert_eq!(answer["unit"], json!(12));
  assert_eq!(answer["account"], Value::Null, "a unit's agent acts for no account");
  assert_eq!(
    answer["folders"],
    json!([
      "/workspaces/agent-e/scratch",
      root.join("collected").join(GROUP.to_string()),
      root.join("images").join(GROUP.to_string()),
      root.join("outbox").join(GROUP.to_string()),
    ]),
    "the unit's agents' work folders, then the rooms that name its agent, and no account's room"
  );
}

#[tokio::test]
async fn a_worker_running_a_job_stands_on_the_ground_of_the_account_its_run_acts_as() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  supervisor(&front);
  member_of(&scratch, GROUP, ACCOUNT).await;
  front.standing.agency.running(
    "worker-w2",
    ACCOUNT,
    &["/isolation/88/home", "/workspaces/worker-w2/scratch", "/workbench/worker-w2"],
  );

  let (status, answer) = ground_of(&front, "worker-w2").await;
  let root = front.data.path();

  assert_eq!(status, StatusCode::OK, "{answer}");
  assert_eq!(answer["subject"], "user:88");
  assert_eq!(answer["account"], json!(ACCOUNT));
  assert_eq!(
    answer["folders"],
    json!([
      "/isolation/88/home",
      "/workspaces/worker-w2/scratch",
      "/workbench/worker-w2",
      "/workspaces/agent-e/scratch",
      root.join("collected").join(GROUP.to_string()),
      root.join("images").join(GROUP.to_string()),
      root.join("outbox").join(GROUP.to_string()),
    ]),
    "the run's own folders first, then the rest of its account's ground, each once"
  );

  // A worker no job runs on now stands on nothing.
  let (status, idle) = ground_of(&front, "worker-w3").await;

  assert_eq!(status, StatusCode::NOT_FOUND, "{idle}");
  assert_eq!(idle["code"], "unknown-supervisor");

  let (status, none) = get(&front, "/acting-ground").await;

  assert_eq!(status, StatusCode::CONFLICT, "{none}");
  assert_eq!(none["code"], "no-agent");
}

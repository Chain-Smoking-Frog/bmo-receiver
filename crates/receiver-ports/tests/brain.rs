//! The brain's port against a stand-in of the brain's published routes (the brain's `docs/boundary-api.md`).

use receiver_ports::brain::{BrainUnit, HttpBrain, Joined, Signal, SignalSubject};
use receiver_ports::{Peer, PortFailure};
use serde_json::json;

use crate::stand_in::{StandIn, call};

fn one_brain(unit: &StandIn, id: i64) {
  unit.answer(
    "GET /brains",
    200,
    json!({ "items": [{ "id": id, "agentKey": "agent-a" }], "more": false }),
  );
}

#[tokio::test]
async fn a_fold_goes_out_as_the_brain_publishes_it_behind_its_token() {
  let unit = StandIn::start().await;
  let brain = HttpBrain::new(&unit.peer("t"));

  one_brain(&unit, 9);
  unit.answer("POST /brains/9/folds", 200, json!({ "clearedCount": 4 }));

  assert_eq!(brain.fold("agent-a", "session-1").await.unwrap(), Some(4));

  assert_eq!(
    unit.took(),
    [
      call("GET /brains", "agentKey=agent-a&limit=2", None),
      call("POST /brains/9/folds", "", Some(json!({ "sessionKey": "session-1" }))),
    ],
    "the agent's brain is looked up once and kept"
  );
  assert!(unit.calls().iter().all(|call| call.authorization.as_deref() == Some("Bearer t")));
}

#[tokio::test]
async fn a_kept_brain_the_brain_answers_404_for_is_let_go_and_looked_up_again() {
  let unit = StandIn::start().await;
  let brain = HttpBrain::new(&unit.peer("t"));

  one_brain(&unit, 9);
  unit.answer("POST /brains/9/folds", 404, json!({ "code": "not-found", "message": "No such brain." }));

  assert_eq!(brain.fold("agent-a", "session-1").await.unwrap(), None, "a brain gone is no brain");

  one_brain(&unit, 10);
  unit.answer("POST /brains/10/folds", 200, json!({ "clearedCount": 4 }));

  assert_eq!(brain.fold("agent-a", "session-1").await.unwrap(), Some(4));

  let routes: Vec<String> = unit.took().into_iter().map(|(route, _, _)| route).collect();

  assert_eq!(routes, ["GET /brains", "POST /brains/9/folds", "GET /brains", "POST /brains/10/folds"]);
}

#[tokio::test]
async fn an_agent_with_no_brain_or_more_than_one_has_none_and_nothing_is_kept() {
  let unit = StandIn::start().await;
  let brain = HttpBrain::new(&unit.peer("t"));

  unit.answer("GET /brains", 200, json!({ "items": [], "more": false }));
  assert_eq!(brain.fold("agent-a", "session-1").await.unwrap(), None);

  unit.answer("GET /brains", 200, json!({ "items": [{ "id": 9 }, { "id": 10 }], "more": false }));
  assert_eq!(brain.fold("agent-a", "session-1").await.unwrap(), None);

  let routes: Vec<String> = unit.took().into_iter().map(|(route, _, _)| route).collect();

  assert_eq!(routes, ["GET /brains", "GET /brains"], "no call is made on a brain not found");
}

#[tokio::test]
async fn a_brain_that_does_not_listen_ends_the_call_at_once() {
  let listener = std::net::TcpListener::bind("[::1]:0").unwrap();
  let address = listener.local_addr().unwrap();

  drop(listener);

  let brain = HttpBrain::new(&Peer {
    base: format!("http://{address}"),
    token: "t".to_owned(),
    old_token: None,
  });
  let failure = brain.fold("agent-a", "session-1").await.unwrap_err();

  assert!(matches!(failure, PortFailure::Unreachable { .. }), "{failure:?}");
}

#[tokio::test]
async fn a_persons_keys_are_joined_in_every_brain_with_no_brain_looked_up() {
  let unit = StandIn::start().await;
  let brain = HttpBrain::new(&unit.peer("t"));

  unit.answer(
    "POST /person-joins",
    200,
    json!({ "joined": { "subjects": 1, "subjectLinks": 2, "keys": 1 } }),
  );

  let keys = ["100".to_owned(), "200".to_owned()];

  assert_eq!(
    brain.join_person(&keys).await.unwrap(),
    Joined {
      subjects: 1,
      subject_links: 2,
      keys: 1
    },
  );
  assert_eq!(unit.took(), [call("POST /person-joins", "", Some(json!({ "keys": ["100", "200"] })))],);
}

#[tokio::test]
async fn a_signal_goes_out_as_the_brain_takes_it_with_no_agent_where_nobody_did_it() {
  let unit = StandIn::start().await;
  let brain = HttpBrain::new(&unit.peer("t"));

  unit.answer("POST /signals", 200, json!({ "new": true }));

  let signal = Signal {
    id: "spoken:7:1:1000".to_owned(),
    event: "spoken".to_owned(),
    subjects: vec![SignalSubject {
      kind: "room",
      key: "7".to_owned(),
    }],
    at: 1_000,
    agent: None,
  };

  brain.signal(&signal).await.unwrap();

  let body = json!({
    "id": "spoken:7:1:1000", "event": "spoken", "subjects": [{ "type": "room", "key": "7" }], "at": 1000,
  });

  assert_eq!(unit.took(), [call("POST /signals", "", Some(body))]);
}

#[tokio::test]
async fn a_voice_print_is_linked_once_and_its_live_link_is_invalidated() {
  let unit = StandIn::start().await;
  let brain = HttpBrain::new(&unit.peer("t"));

  one_brain(&unit, 9);
  unit.answer("POST /brains/9/memories", 201, json!({ "id": 4 }));
  brain.link_voice("agent-a", "-92", "sender:-92", "Mina's voice.").await.unwrap();
  brain.name_person("agent-a", "-92", "sender:-92", "Mina").await.unwrap();
  // A live memory already under the key is left as it is.
  unit.answer("POST /brains/9/memories", 409, json!({ "code": "conflict", "message": "held" }));
  brain.link_voice("agent-a", "-92", "sender:-92", "Mina's voice.").await.unwrap();

  let written = |kind: &str, key: &str, text: &str| {
    call(
      "POST /brains/9/memories",
      "",
      Some(json!({
        "type": kind,
        "text": text,
        "actorName": "agent-a",
        "key": key,
        "subjects": [{ "type": "person", "key": "-92" }],
      })),
    )
  };

  assert_eq!(
    unit.took()[1..],
    [
      written("fact", "voiceprint:sender:-92", "Mina's voice."),
      written("name", "voiceprint-name:sender:-92", "Mina"),
      written("fact", "voiceprint:sender:-92", "Mina's voice."),
    ]
  );

  unit.answer("GET /brains/9/memories", 200, json!({ "items": [{ "id": 4 }], "more": false }));
  unit.answer("PATCH /brains/9/memories/4", 200, json!({ "id": 4 }));
  brain.unlink_voice("agent-a", "3").await.unwrap();

  assert_eq!(
    unit.took()[4..],
    [
      call("GET /brains/9/memories", "key=voiceprint%3A3&status=active&record=false", None),
      call(
        "PATCH /brains/9/memories/4",
        "",
        Some(json!({ "status": "invalidated", "actorName": "agent-a" }))
      ),
    ]
  );
}

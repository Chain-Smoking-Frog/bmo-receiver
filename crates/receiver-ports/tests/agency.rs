//! The agency port against a stand-in of the agency's routes (the agency's `docs/api.md`).

use futures_util::StreamExt;

use receiver_ports::agency::{
  Agency, Delivery, Event, FieldRefusal, Forgotten, HttpAgency, LiveAsk, LiveEvent, Load, NewSupervisor,
  Output, Removal, RestKind, Run, Said, Scope, SendAsk, SendRoom, Switches, TypedLine,
};
use serde_json::json;

use crate::stand_in::{StandIn, call};

#[tokio::test]
async fn every_agency_call_goes_out_as_its_document_states_and_its_answer_reads() {
  let unit = StandIn::start().await;
  let agency = HttpAgency::new(&unit.peer("t"));
  let session = json!({
    "id": "agent-a@-7",
    "agentName": "agent-a",
    "scope": "room",
    "roomId": -7,
    "provider": "claude-code",
    "model": "m",
    "place": null,
    "generation": 2,
    "handoffLost": true,
    "handoffSkipped": true,
    "context": { "carried": 90_000, "window": 1_000_000 },
    "foldRatio": 0.15,
    "supervisor": "agent-a",
    "role": null,
  });

  unit.answer(
    "GET /supervisors",
    200,
    json!({
      "items": [{ "name": "agent-a", "awake": false, "brainFolder": "", "repository": "repo-a" }],
      "more": false,
    }),
  );
  unit.answer(
    "GET /roles",
    200,
    json!({
      "roles": [{ "name": "video", "label": "Video", "description": null, "bundles": [
        { "name": "room.send", "code": "room-send", "label": "Send" },
      ] }],
      "bundles": [],
      "lines": [],
    }),
  );
  unit.answer(
    "GET /repositories",
    200,
    json!({ "items": [{ "name": "repo-a", "label": "Repo A", "checkouts": [] }], "more": false }),
  );
  unit.answer(
    "GET /supervisors/agent-a/road",
    200,
    json!({
      "supervisor": "agent-a",
      "provider": "deepseek",
      "model": "deepseek-chat",
      "effort": null,
      "thinking": null,
      "answers": true,
      "reason": null,
    }),
  );
  unit.answer("POST /sessions", 201, session.clone());
  unit.answer("POST /sessions/agent-a@-7/messages", 201, json!({ "delivery": "blocked" }));
  unit.answer("GET /sessions/agent-a@-7", 200, session.clone());
  unit.answer("POST /sessions/agent-a@-7/folds", 201, json!({ "sessionId": "agent-a@-7", "at": 5 }));
  unit.answer("GET /sessions", 200, json!({ "items": [session], "more": false }));
  unit.answer_empty("DELETE /room-holdings/-7", 204);
  unit.answer_empty("PUT /hooks/room-title", 200);
  unit.answer(
    "GET /log-lines",
    200,
    json!({ "items": [{ "id": 4, "text": "a line" }], "more": false }),
  );
  unit.answer("GET /runs/7", 200, json!({ "id": 7, "startedAt": 1_700_000 }));
  unit.answer(
    "GET /runs",
    200,
    json!({ "items": [{ "id": 9, "round": "round:-7:1:1" }, { "id": 8, "round": "round:-7:1:1" }], "more": false }),
  );
  unit.answer("PATCH /runs/9", 200, json!({ "id": 9, "messageId": 12 }));

  let agents = agency.supervisors().await.unwrap();

  assert_eq!(agents.agents[0].name, "agent-a");
  assert!(!agents.agents[0].awake);
  assert_eq!(agents.agents[0].brain_folder.as_deref(), Some(""));
  assert_eq!(agents.agents[0].row["repository"], "repo-a", "the rest of the row is kept as it came");

  let roles = agency.roles().await.unwrap();

  assert_eq!((roles[0].name.as_str(), roles[0].label.as_deref()), ("video", Some("Video")));
  assert!(roles[0].gives("room.send") && !roles[0].gives("graph.read"));
  assert_eq!(agency.repositories().await.unwrap()[0].name, "repo-a");
  assert!(agency.road_answers("agent-a").await.unwrap());

  let started = agency.start("agent-a", Scope::Room { room: -7 }).await.unwrap();

  assert_eq!(started.scope, Scope::Room { room: -7 });

  let send = SendAsk {
    session: started.id.clone(),
    prompt: "words".to_owned(),
    room: Some(SendRoom { chat_id: -7 }),
    via: None,
    answers: vec![11],
    began: Some(1_000),
    round: Some("round:-7:1:1".to_owned()),
    key: Some("round:-7:1:1:-7:1000".to_owned()),
    files: vec!["/data/collected/-7/plan.xlsx".to_owned()],
    handoff: false,
  };

  assert_eq!(agency.send(&send).await.unwrap(), Delivery::Blocked);
  let closing = SendAsk {
    handoff: true,
    ..send.clone()
  };

  assert_eq!(agency.send(&closing).await.unwrap(), Delivery::Blocked);
  let state = agency.state("agent-a@-7").await.unwrap();

  assert_eq!(state.provider.as_deref(), Some("claude-code"));
  assert!(state.handoff_lost && state.handoff_skipped);
  assert_eq!((state.supervisor.as_deref(), state.role.as_deref()), (Some("agent-a"), None));
  assert_eq!(
    (state.context["carried"].as_i64(), state.context["window"].as_i64(), state.fold_ratio),
    (Some(90_000), Some(1_000_000), Some(0.15)),
    "what the session carries comes through, so its fold is judged from it"
  );
  agency.fold("agent-a@-7").await.unwrap();
  assert_eq!(agency.sessions().await.unwrap(), [started]);
  assert_eq!(
    agency.forget_room(-7, false).await.unwrap(),
    Forgotten::default(),
    "a removal answers nothing"
  );
  unit.answer(
    "DELETE /room-holdings/-7",
    200,
    json!({ "gone": { "room_sessions": 1 }, "stayed": [{ "table": "agent_log", "rows": 3, "why": "the job's" }] }),
  );
  assert_eq!(agency.forget_room(-7, true).await.unwrap().stayed[0].rows, 3);
  agency
    .register_hook("room-title", "http://receiver/agency/hooks/room-title", "t")
    .await
    .unwrap();
  assert_eq!(agency.run_log("run-1", Some(3)).await.unwrap()[0]["id"], 4);
  assert_eq!(
    agency.run(7).await.unwrap(),
    Some(Run {
      started_at: 1_700_000
    })
  );
  assert_eq!(
    agency.round_runs("round:-7:1:1").await.unwrap(),
    [9, 8],
    "newest first, as the agency answers"
  );
  agency.attach_message(9, 12).await.unwrap();

  assert_eq!(
    unit.took(),
    [
      call("GET /supervisors", "", None),
      call("GET /roles", "", None),
      call("GET /repositories", "", None),
      call("GET /supervisors/agent-a/road", "", None),
      call(
        "POST /sessions",
        "",
        Some(json!({ "agentName": "agent-a", "scope": "room", "roomId": -7 }))
      ),
      call(
        "POST /sessions/agent-a@-7/messages",
        "",
        Some(json!({
          "prompt": "words",
          "room": { "chatId": -7 },
          "answers": [11],
          "began": 1000,
          "round": "round:-7:1:1",
          "key": "round:-7:1:1:-7:1000",
          "files": ["/data/collected/-7/plan.xlsx"],
        }))
      ),
      call(
        "POST /sessions/agent-a@-7/messages",
        "",
        Some(json!({
          "prompt": "words",
          "room": { "chatId": -7 },
          "answers": [11],
          "began": 1000,
          "round": "round:-7:1:1",
          "key": "round:-7:1:1:-7:1000",
          "files": ["/data/collected/-7/plan.xlsx"],
          "handoff": true,
        }))
      ),
      call("GET /sessions/agent-a@-7", "", None),
      call("POST /sessions/agent-a@-7/folds", "", Some(json!({}))),
      call("GET /sessions", "", None),
      call("DELETE /room-holdings/-7", "", None),
      call("DELETE /room-holdings/-7", "dryRun=true", None),
      call(
        "PUT /hooks/room-title",
        "",
        Some(json!({ "url": "http://receiver/agency/hooks/room-title", "token": "t" }))
      ),
      call("GET /log-lines", "run=run-1&after=3", None),
      call("GET /runs/7", "", None),
      call("GET /runs", "round=round%3A-7%3A1%3A1", None),
      call("PATCH /runs/9", "", Some(json!({ "messageId": 12 }))),
    ]
  );
}

#[tokio::test]
async fn a_session_fault_comes_back_with_its_outcome_code() {
  let unit = StandIn::start().await;

  unit.answer(
    "DELETE /sessions/agent-a@-7",
    409,
    json!({ "code": "session-busy", "error": "The session is in a run." }),
  );

  let failure = HttpAgency::new(&unit.peer("t")).end("agent-a@-7").await.unwrap_err();

  assert_eq!(failure.code(), Some("session-busy"));
}

#[tokio::test]
async fn the_event_stream_reads_each_event_by_its_kind_and_ends_with_the_stream() {
  let unit = StandIn::start().await;

  unit.answer_events(
    "GET /events",
    concat!(
      "event: session.changed\ndata: {\"id\":1,\"kind\":\"session.changed\",\"at\":7,\"data\":{\"session\":\"s\",\"run\":\"r\",\"at\":5}}\n\n",
      ": a comment\n\n",
      "event: session.changed\ndata: {\"id\":2,\"kind\":\"session.changed\",\"at\":9,\"data\":{\"session\":\"s\",\"run\":\"r\",\"at\":8,\"end\":{\"delivery\":\"taken\",\"run\":\"r\",\"outcome\":\"answered\",\"answer\":\"hi\"}}}\n\n",
    ),
  );

  let agency = HttpAgency::new(&unit.peer("t"));
  let events: Vec<Event> = agency
    .events(&["session.changed"])
    .await
    .unwrap()
    .map(|event| event.unwrap())
    .collect()
    .await;

  assert_eq!(
    events,
    [
      Event {
        kind: "session.changed".to_owned(),
        data: json!({ "session": "s", "run": "r", "at": 5 }),
        id: Some(1),
        at: Some(7),
      },
      Event {
        kind: "session.changed".to_owned(),
        data: json!({ "session": "s", "run": "r", "at": 8, "end": { "delivery": "taken", "run": "r", "outcome": "answered", "answer": "hi" } }),
        id: Some(2),
        at: Some(9),
      },
    ]
  );
  assert_eq!(unit.took(), [call("GET /events", "kinds=session.changed", None)]);
}

#[tokio::test]
async fn a_supervisor_is_added_removed_and_reset_on_the_routes_the_agency_serves_and_a_refused_field_comes_back()
 {
  let unit = StandIn::start().await;
  let agency = HttpAgency::new(&unit.peer("t"));
  let row = NewSupervisor {
    name: "agent-d".to_owned(),
    label: "Agent D".to_owned(),
    provider: Some("provider-a".to_owned()),
    model: Some("model-a".to_owned()),
    repository: Some("repository-a".to_owned()),
    effort: Some("high".to_owned()),
    thinking: Some("on".to_owned()),
    answer_tokens: Some(8000),
    owner_account: None,
    owner_unit: Some(12),
  };
  let removal = Removal {
    rooms: vec![-5, 7],
    forget_brain: true,
    force: false,
  };
  let answer = json!({ "supervisor": { "name": "agent-d" }, "brain": "made" });
  unit.answer("POST /supervisors", 201, answer.clone());
  unit.answer_empty("DELETE /supervisors/agent-d", 204);
  unit.answer("POST /supervisors/agent-d/resets", 200, json!({ "agent": "agent-d" }));

  assert_eq!(agency.add_supervisor(&row).await.unwrap(), Ok(answer));
  agency.remove_supervisor("agent-d", &removal).await.unwrap();
  assert_eq!(
    agency.reset_supervisor("agent-d", &json!({ "conversation": true })).await.unwrap(),
    json!({ "agent": "agent-d" })
  );

  unit.answer(
    "POST /supervisors",
    400,
    json!({ "code": "bad-request", "field": "model", "error": "The model has no address." }),
  );
  unit.answer(
    "DELETE /supervisors/agent-d",
    409,
    json!({ "code": "running", "error": "Agent D is working now." }),
  );

  let refused = FieldRefusal {
    field: "model".to_owned(),
    error: "The model has no address.".to_owned(),
  };

  assert_eq!(agency.add_supervisor(&row).await.unwrap(), Err(refused));
  assert_eq!(agency.remove_supervisor("agent-d", &removal).await.unwrap_err().code(), Some("running"));

  unit.answer("POST /supervisors", 409, json!({ "code": "name-taken", "error": "agent-d is taken." }));

  let failure = agency.add_supervisor(&row).await.unwrap_err();

  assert_eq!(
    (failure.status(), failure.code()),
    (Some(409), Some("name-taken")),
    "a name the agency holds is the call's failure under its code"
  );

  let added = json!({
    "name": "agent-d",
    "label": "Agent D",
    "provider": "provider-a",
    "model": "model-a",
    "repository": "repository-a",
    "effort": "high",
    "thinking": "on",
    "answerTokens": 8000,
    "ownerUnit": 12,
  });
  let removed = "rooms=-5%2C7&forgetBrain=true&force=false";

  assert_eq!(
    unit.took(),
    [
      call("POST /supervisors", "", Some(added.clone())),
      call("DELETE /supervisors/agent-d", removed, None),
      call("POST /supervisors/agent-d/resets", "", Some(json!({ "conversation": true }))),
      call("POST /supervisors", "", Some(added.clone())),
      call("DELETE /supervisors/agent-d", removed, None),
      call("POST /supervisors", "", Some(added)),
    ]
  );
}

#[tokio::test]
async fn words_pushed_into_a_working_send_read_each_answer_the_agency_gives() {
  let unit = StandIn::start().await;
  let agency = HttpAgency::new(&unit.peer("t"));
  let files = ["/data/collected/-7/plan.xlsx".to_owned()];

  for (said, read) in
    [("delivered", Said::Delivered), ("waiting", Said::Waiting), ("refused", Said::Refused)]
  {
    unit.answer("POST /sessions/agent-a@-7/words", 201, json!({ "words": "more words", "said": said }));

    assert_eq!(agency.push("agent-a@-7", "more words", &files, &[41, 43]).await.unwrap(), read);
  }

  unit.answer(
    "POST /sessions/agent-a@-7/words",
    404,
    json!({ "code": "unknown-session", "error": "No such session." }),
  );

  assert_eq!(
    agency.push("agent-a@-7", "more words", &[], &[]).await.unwrap_err().code(),
    Some("unknown-session")
  );
  assert_eq!(
    unit.took()[0],
    call(
      "POST /sessions/agent-a@-7/words",
      "",
      Some(
        json!({ "words": "more words", "files": ["/data/collected/-7/plan.xlsx"], "answers": [41, 43] })
      )
    )
  );
}

#[tokio::test]
async fn a_passed_rest_reads_its_empty_answer_and_a_road_for_no_supervisor_is_refused() {
  let unit = StandIn::start().await;
  let agency = HttpAgency::new(&unit.peer("t"));

  let cleared = json!({ "clearPassed": true });

  unit.answer(
    "PATCH /rest",
    200,
    json!({ "resting": false, "until": null, "kind": "limit", "accountId": null }),
  );

  assert_eq!(agency.passed_rest().await.unwrap().kind, Some(RestKind::Limit));

  unit.answer(
    "PATCH /rest",
    200,
    json!({ "resting": false, "until": null, "kind": null, "accountId": null }),
  );

  assert_eq!(agency.passed_rest().await.unwrap().kind, None);

  unit.answer(
    "GET /supervisors/no-agent/road",
    404,
    json!({ "code": "not-found", "error": "No supervisor is named no-agent." }),
  );

  assert_eq!(agency.road_answers("no-agent").await.unwrap_err().status(), Some(404));
  assert_eq!(
    unit.took(),
    [
      call("PATCH /rest", "", Some(cleared.clone())),
      call("PATCH /rest", "", Some(cleared)),
      call("GET /supervisors/no-agent/road", "", None),
    ]
  );
}

#[tokio::test]
async fn a_run_reads_the_moment_it_began_and_one_the_agency_holds_none_of_reads_as_none() {
  let unit = StandIn::start().await;
  let agency = HttpAgency::new(&unit.peer("t"));

  unit.answer("GET /runs/7", 200, json!({ "id": 7, "agentName": "agent-a", "startedAt": 1_700_000 }));
  unit.answer("GET /runs/8", 404, json!({ "error": "No run is numbered 8." }));

  assert_eq!(
    agency.run(7).await.unwrap(),
    Some(Run {
      started_at: 1_700_000
    })
  );
  assert_eq!(agency.run(8).await.unwrap(), None);
  assert_eq!(unit.took(), [call("GET /runs/7", "", None), call("GET /runs/8", "", None)]);
}

#[tokio::test]
async fn a_sessions_loads_are_read_kept_whole_and_forgotten_by_its_id() {
  let unit = StandIn::start().await;
  let agency = HttpAgency::new(&unit.peer("t"));
  let load = |path: &str, version: &str| Load {
    path: path.to_owned(),
    version: version.to_owned(),
  };
  let documents =
    json!([{ "path": "docs/a.md", "version": "v1" }, { "path": "room-context/-7", "version": "f" }]);

  unit.answer("GET /session-loads/s-1", 200, json!({ "sessionId": "s-1", "documents": documents }));
  unit.answer("PUT /session-loads/s-1", 200, json!({ "sessionId": "s-1", "documents": documents }));
  unit.answer_empty("DELETE /session-loads/s-1", 204);

  let loads = agency.loads("s-1").await.unwrap();

  assert_eq!(loads, [load("docs/a.md", "v1"), load("room-context/-7", "f")]);

  agency.keep_loads("s-1", &loads).await.unwrap();
  agency.forget_loads("s-1").await.unwrap();

  assert_eq!(
    unit.took(),
    [
      call("GET /session-loads/s-1", "", None),
      call("PUT /session-loads/s-1", "", Some(json!({ "documents": documents }))),
      call("DELETE /session-loads/s-1", "", None),
    ]
  );
}

#[tokio::test]
async fn the_runs_open_and_the_jobs_running_are_read_off_the_live_lists_newest_first() {
  use receiver_ports::agency::{OpenRun, RunningJob};

  let unit = StandIn::start().await;
  let agency = HttpAgency::new(&unit.peer("t"));

  unit.answer(
    "GET /runs",
    200,
    json!({ "items": [
      { "id": 12, "name": "agent-a:chat:-7:2", "startedAt": 2_000, "jobId": null, "round": "round-9", "roomId": -7, "state": "open" },
      { "id": 11, "name": "unit-a:research-1", "startedAt": 1_000, "state": "open" },
    ], "more": false }),
  );
  unit.answer(
    "GET /jobs",
    200,
    json!({ "items": [
      { "id": 906_425, "roleName": "worker", "repositoryName": "repo-a", "workerName": "repo-a-w2", "itemId": 2283, "startedAt": 3_000, "state": "running" },
      { "id": 906_426, "roleName": "builder", "repositoryName": null, "workerName": "gone-w1", "itemId": null, "startedAt": 3_100, "state": "starting" },
    ], "more": false }),
  );

  assert_eq!(
    agency.open_runs().await.unwrap(),
    [
      OpenRun {
        id: 12,
        name: "agent-a:chat:-7:2".to_owned(),
        started_at: 2_000,
        job_id: None,
        round: Some("round-9".to_owned()),
        room_id: Some(-7),
      },
      OpenRun {
        id: 11,
        name: "unit-a:research-1".to_owned(),
        started_at: 1_000,
        job_id: None,
        round: None,
        room_id: None,
      },
    ]
  );
  assert_eq!(
    agency.running_jobs().await.unwrap(),
    [
      RunningJob {
        id: 906_425,
        role_name: Some("worker".to_owned()),
        repository_name: Some("repo-a".to_owned()),
        worker_name: Some("repo-a-w2".to_owned()),
        item_id: Some(2283),
        started_at: Some(3_000)
      },
      RunningJob {
        id: 906_426,
        role_name: Some("builder".to_owned()),
        repository_name: None,
        worker_name: Some("gone-w1".to_owned()),
        item_id: None,
        started_at: Some(3_100)
      }
    ],
    "each job names its repository beside its checkout, none for a checkout no repository holds"
  );
  assert_eq!(
    unit.took(),
    [
      call("GET /runs", "live=true&limit=500", None),
      call("GET /jobs", "running=true&limit=500", None)
    ]
  );
}

#[tokio::test]
async fn the_kept_events_are_read_after_a_number_and_a_sessions_output_is_read() {
  let unit = StandIn::start().await;

  unit.answer(
    "GET /events",
    200,
    json!({
      "items": [{ "id": 5, "kind": "rest.changed", "at": 500, "data": { "resting": false } }],
      "more": false,
    }),
  );
  unit.answer(
    "GET /sessions/agent-a@agent/output",
    200,
    json!({ "run": "run-3", "running": false, "text": "hi", "waiting": null }),
  );

  let agency = HttpAgency::new(&unit.peer("t"));
  let kept = agency.kept_events(Some(4)).await.unwrap();
  let read = agency.output("agent-a@agent").await.unwrap();

  assert_eq!(
    kept.items,
    [Event {
      kind: "rest.changed".to_owned(),
      data: json!({ "resting": false }),
      id: Some(5),
      at: Some(500),
    }]
  );
  assert!(!kept.more);
  assert_eq!(
    read,
    Output {
      run: "run-3".to_owned(),
      running: false,
      text: "hi".to_owned(),
      waiting: None,
    }
  );
  assert!(read.ended());
  assert_eq!(
    unit.took(),
    [
      call("GET /events", "limit=1000&after=4", None),
      call("GET /sessions/agent-a@agent/output", "", None)
    ]
  );
}

#[tokio::test]
async fn one_supervisor_is_read_by_its_name_with_its_seeding_and_none_where_none_is() {
  let unit = StandIn::start().await;
  let agency = HttpAgency::new(&unit.peer("t"));

  unit.answer(
    "GET /supervisors/agent-a",
    200,
    json!({ "name": "agent-a", "label": "Agent A", "seeded": true, "resetPoint": 1_700_000_000_123_i64 }),
  );
  unit.answer(
    "GET /supervisors/agent-b",
    200,
    json!({ "name": "agent-b", "label": "Agent B", "seeded": false, "resetPoint": null }),
  );
  unit.answer(
    "GET /supervisors/agent-c",
    404,
    json!({ "code": "not-found", "error": "no such supervisor" }),
  );

  let seeded = agency.supervisor("agent-a").await.unwrap().expect("agent-a stands");
  let added = agency.supervisor("agent-b").await.unwrap().expect("agent-b stands");

  assert!(seeded.seeded());
  assert!(!added.seeded());
  assert_eq!(
    agency.supervisor("agent-c").await.unwrap(),
    None,
    "no supervisor of the name reads as none"
  );
  assert_eq!(
    unit.took(),
    [
      call("GET /supervisors/agent-a", "", None),
      call("GET /supervisors/agent-b", "", None),
      call("GET /supervisors/agent-c", "", None),
    ]
  );
}

#[tokio::test]
async fn a_supervisors_reset_point_is_read_alone_and_none_where_no_supervisor_has_the_name() {
  let unit = StandIn::start().await;
  let agency = HttpAgency::new(&unit.peer("t"));

  unit.answer(
    "GET /supervisors/agent-a/reset-point",
    200,
    json!({ "supervisor": "agent-a", "resetPoint": 1_700_000_000_123_i64 }),
  );
  unit.answer(
    "GET /supervisors/agent-b/reset-point",
    200,
    json!({ "supervisor": "agent-b", "resetPoint": null }),
  );
  unit.answer(
    "GET /supervisors/agent-c/reset-point",
    404,
    json!({ "code": "not-found", "error": "no such supervisor" }),
  );

  assert_eq!(
    agency.reset_point("agent-a").await.unwrap().and_then(|point| point.reset_point),
    Some(1_700_000_000_123)
  );
  assert_eq!(
    agency.reset_point("agent-b").await.unwrap().expect("agent-b stands").reset_point,
    None,
    "a supervisor never reset names no point"
  );
  assert_eq!(
    agency.reset_point("agent-c").await.unwrap(),
    None,
    "no supervisor of the name reads as none"
  );
  assert_eq!(
    unit.took(),
    [
      call("GET /supervisors/agent-a/reset-point", "", None),
      call("GET /supervisors/agent-b/reset-point", "", None),
      call("GET /supervisors/agent-c/reset-point", "", None),
    ]
  );
}

#[tokio::test]
async fn a_typed_line_is_read_with_its_typist_and_none_where_none_is_or_no_supervisor_has_the_name() {
  let unit = StandIn::start().await;
  let agency = HttpAgency::new(&unit.peer("t"));

  unit.answer(
    "GET /supervisors/agent-a/typed-line",
    200,
    json!({ "line": { "startedAt": 10, "typedBy": 1 } }),
  );
  unit.answer(
    "GET /supervisors/agent-b/typed-line",
    200,
    json!({ "line": { "startedAt": 11, "typedBy": null } }),
  );
  unit.answer("GET /supervisors/agent-c/typed-line", 200, json!({ "line": null }));
  unit.answer(
    "GET /supervisors/agent-d/typed-line",
    404,
    json!({ "code": "not-found", "error": "no such supervisor" }),
  );

  assert_eq!(
    agency.typed_line("agent-a").await.unwrap(),
    Some(TypedLine {
      started_at: 10,
      typed_by: Some(1)
    })
  );
  assert_eq!(
    agency.typed_line("agent-b").await.unwrap(),
    Some(TypedLine {
      started_at: 11,
      typed_by: None
    }),
    "a pane no one account reaches names no typist"
  );
  assert_eq!(agency.typed_line("agent-c").await.unwrap(), None);
  assert_eq!(
    agency.typed_line("agent-d").await.unwrap(),
    None,
    "no supervisor of the name reads as none"
  );
}

#[tokio::test]
async fn the_sessions_listed_read_each_scope_the_agency_names() {
  let unit = StandIn::start().await;
  let agency = HttpAgency::new(&unit.peer("t"));
  let member = |id: &str, agent: &str, scope: &str, room: Option<i64>| {
    let mut member = json!({ "id": id, "agentName": agent, "scope": scope });

    member["roomId"] = json!(room);
    member
  };

  unit.answer(
    "GET /sessions",
    200,
    json!({ "items": [
      member("agent-a", "agent-a", "agent", None),
      member("agent-a@-7", "agent-a", "room", Some(-7)),
      member("agent-a@own--5", "agent-a", "own-room", Some(-5)),
      member("builder@run:4", "builder", "role", None),
      member("agent-a@conversation:2", "agent-a", "conversation", None),
    ], "more": false }),
  );

  let scopes: Vec<Scope> =
    agency.sessions().await.unwrap().into_iter().map(|session| session.scope).collect();

  assert_eq!(
    scopes,
    [
      Scope::Agent,
      Scope::Room { room: -7 },
      Scope::OwnRoom { room: -5 },
      Scope::Role,
      Scope::Conversation
    ],
    "a role's run is listed as a role's session, never as an agent's"
  );
  assert_eq!(
    [
      Scope::Agent,
      Scope::Room { room: -7 },
      Scope::OwnRoom { room: -5 },
      Scope::Role,
      Scope::Conversation
    ]
    .map(|scope| scope.word()),
    ["agent", "room", "own-room", "role", "conversation"]
  );
  assert_eq!(Scope::OwnRoom { room: -5 }.room(), Some(-5), "an own room's scope names its room");
}

// "a switch its settings do not say, a supervisor the agency does not know ... reads as on"
#[tokio::test]
async fn a_supervisor_s_switches_are_read_off_its_settings_each_on_where_they_do_not_say_it() {
  let unit = StandIn::start().await;
  let agency = HttpAgency::new(&unit.peer("t"));
  let on = Switches {
    brain_on: true,
    reference_on: true,
  };

  unit.answer(
    "GET /supervisors/agent-a/settings",
    200,
    json!({ "name": "agent-a", "settings": { "brainOn": true, "referenceOn": false } }),
  );
  unit.answer(
    "GET /supervisors/agent-b/settings",
    200,
    json!({ "name": "agent-b", "settings": { "brainOn": false } }),
  );
  unit.answer("GET /supervisors/agent-c/settings", 200, json!({ "name": "agent-c", "settings": {} }));
  unit.answer(
    "GET /supervisors/no-agent/settings",
    404,
    json!({ "code": "not-found", "error": "No supervisor is named no-agent." }),
  );

  let reference_off = agency.switches("agent-a").await.unwrap();

  assert_eq!(
    reference_off,
    Switches {
      brain_on: true,
      reference_on: false
    }
  );
  assert!(
    !reference_off.brain_reaches(),
    "the reference off closes the brain as the brain off does"
  );
  assert_eq!(
    agency.switches("agent-b").await.unwrap(),
    Switches {
      brain_on: false,
      reference_on: true
    }
  );
  assert_eq!(agency.switches("agent-c").await.unwrap(), on, "a field not answered reads as on");
  assert_eq!(agency.switches("no-agent").await.unwrap(), on, "a supervisor not known reads as on");
  assert!(on.brain_reaches());
}

#[tokio::test]
async fn a_double_s_slot_a_store_left_is_given_back_by_the_owner_release_under_its_key() {
  let unit = StandIn::start().await;
  let agency = HttpAgency::new(&unit.peer("t"));

  unit.answer("DELETE /slot-requests", 200, json!({ "released": 1 }));

  agency.double_release("delegate:agent-a:42:7").await.unwrap();

  let took = unit.took();

  assert_eq!(took.len(), 1, "{took:?}");
  assert_eq!(took[0].0, "DELETE /slot-requests");
  assert!(took[0].1.contains("owner=delegate%3Aagent-a%3A42%3A7"), "{took:?}");
}

#[tokio::test]
async fn a_live_answer_reads_a_passed_turn_and_a_claim_with_or_without_a_name() {
  let unit = StandIn::start().await;

  unit.answer_events(
    "POST /supervisors/agent-a/live-answers",
    concat!(
      "event: passed\ndata: {}\n\n",
      "event: claimed\ndata: {\"name\":null}\n\n",
      "event: claimed\ndata: {\"name\":\"Mina\"}\n\n",
      "event: misheard\ndata: {\"heard\":\"ice cream\",\"meant\":\"I scream\"}\n\n",
      "event: misheard\ndata: {\"heard\":\"ice cream\"}\n\n",
      "event: ended\ndata: {}\n\n",
    ),
  );

  let agency = HttpAgency::new(&unit.peer("t"));
  let events: Vec<LiveEvent> =
    agency.live_answer("agent-a", &LiveAsk::default()).await.unwrap().collect().await;

  assert_eq!(
    events,
    [
      LiveEvent::Passed,
      LiveEvent::Claimed(None),
      LiveEvent::Claimed(Some("Mina".to_owned())),
      LiveEvent::Misheard {
        heard: "ice cream".to_owned(),
        meant: "I scream".to_owned()
      },
      LiveEvent::Ended
    ]
  );
}

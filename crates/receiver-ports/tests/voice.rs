//! The voice engine's port against a stand-in of the engine's published routes (the voice's `docs/boundary-api.md`,
//! 「Briefings」).

use receiver_ports::voice::{
  Briefing, Conversion, HttpVoice, NewBriefing, NewConversion, Print, Service, VoiceEngine,
};
use serde_json::json;

use crate::stand_in::{StandIn, call};

fn briefing(id: i64, kind: &str, state: &str) -> serde_json::Value {
  json!({ "id": id, "chatId": -5, "messageId": 11, "kind": kind, "state": state, "plays": false })
}

#[tokio::test]
async fn a_briefing_a_lines_lookup_and_a_stop_of_one_kind_go_out_as_the_engine_publishes_them_behind_its_token()
 {
  let unit = StandIn::start().await;
  let voice = HttpVoice::new(&unit.peer("t"));

  unit.answer("POST /briefings", 201, briefing(1, "full", "waiting"));
  unit.answer("GET /briefings", 200, json!({ "items": [briefing(1, "full", "done")], "more": false }));
  unit.answer(
    "POST /briefings/stop",
    200,
    json!({ "items": [briefing(2, "summary", "stopped")], "more": false }),
  );

  let taken = voice
    .brief(&NewBriefing {
      voice_name: "voice-a".to_owned(),
      text: "The backup finished.".to_owned(),
      chat_id: -5,
      message_id: Some(11),
      kind: "full".to_owned(),
      title: None,
      emotion: None,
      plays: false,
      key: None,
      asked_by: "agent-a".to_owned(),
      spoken: None,
    })
    .await
    .unwrap();
  let standing = voice.of_line(-5, 11, "full").await.unwrap();
  let stopped = voice.stop_kind("summary").await.unwrap();
  let read = |id: i64, kind: &str, state: &str| Briefing {
    id,
    kind: kind.to_owned(),
    state: state.to_owned(),
    synthesis_id: None,
  };

  assert_eq!(
    (taken, standing, stopped),
    (
      read(1, "full", "waiting"),
      vec![read(1, "full", "done")],
      vec![read(2, "summary", "stopped")]
    )
  );
  assert_eq!(
    unit.took(),
    [
      call(
        "POST /briefings",
        "",
        Some(json!({
          "voiceName": "voice-a",
          "text": "The backup finished.",
          "chatId": -5,
          "messageId": 11,
          "kind": "full",
          "plays": false,
          "askedBy": "agent-a",
        }))
      ),
      call("GET /briefings", "chatId=-5&messageId=11&kind=full&limit=10", None),
      call("POST /briefings/stop", "", Some(json!({ "kind": "summary" }))),
    ],
    "the stop names its kind and no room, so it stops that kind in every room"
  );
  assert!(unit.calls().iter().all(|call| call.authorization.as_deref() == Some("Bearer t")));
}

#[tokio::test]
async fn a_lines_spoken_words_are_put_to_the_engine_s_check_and_its_refusal_comes_back_with_its_code() {
  let unit = StandIn::start().await;
  let voice = HttpVoice::new(&unit.peer("t"));
  let asked = NewConversion {
    text: "The PR is merged.".to_owned(),
    spoken: "The pee are is merged.".to_owned(),
  };

  unit.answer(
    "POST /spoken-conversions",
    200,
    json!({
      "language": "en",
      "converted": "The pee are is merged.",
      "changed": [],
      "left": [],
      "found": null,
      "spoken": "The pee are is merged.",
    }),
  );

  assert_eq!(
    voice.convert(&asked).await,
    Ok(Conversion {
      spoken: "The pee are is merged.".to_owned()
    })
  );

  unit.answer(
    "POST /spoken-conversions",
    422,
    json!({ "code": "unconverted-run", "error": "the spoken words hold a digit" }),
  );

  let refused = voice.convert(&asked).await.unwrap_err();

  assert_eq!(refused.code(), Some("unconverted-run"));
  assert_eq!(refused.status(), Some(422));
  assert_eq!(
    unit.took()[0],
    call(
      "POST /spoken-conversions",
      "",
      Some(json!({ "text": "The PR is merged.", "spoken": "The pee are is merged." }))
    )
  );
}

#[tokio::test]
async fn a_learning_names_the_talk_and_utterances_with_a_consent_only_where_one_is_given() {
  let unit = StandIn::start().await;
  let voice = HttpVoice::new(&unit.peer("t"));

  unit.answer(
    "POST /voiceprints/sender:-92/learnings",
    200,
    json!({ "key": "sender:-92", "model": "m", "seconds": 4.5, "consentedAt": 1 }),
  );

  voice.learn("sender:-92", "-600-0", &[5, 7], Some("v1")).await.unwrap();
  voice.learn("sender:-92", "-600-0", &[8], None).await.unwrap();

  assert_eq!(
    unit.took(),
    [
      call(
        "POST /voiceprints/sender:-92/learnings",
        "",
        Some(json!({ "talk": "-600-0", "utterances": [5, 7], "consent": "v1" }))
      ),
      call(
        "POST /voiceprints/sender:-92/learnings",
        "",
        Some(json!({ "talk": "-600-0", "utterances": [8] }))
      ),
    ]
  );
}

#[tokio::test]
async fn a_correction_goes_out_under_the_misheard_words_with_what_was_meant() {
  let unit = StandIn::start().await;
  let voice = HttpVoice::new(&unit.peer("t"));

  unit.answer(
    "PUT /hearing-corrections/ice%20cream",
    200,
    json!({ "heard": "ice cream", "meant": "I scream" }),
  );

  assert_eq!(voice.correct_hearing("ice cream", "I scream").await, Ok(()));
  assert_eq!(
    unit.took(),
    [call("PUT /hearing-corrections/ice%20cream", "", Some(json!({ "meant": "I scream" })))]
  );
}

#[tokio::test]
async fn a_hearing_names_a_service_and_its_account_only_where_one_is_chosen() {
  let unit = StandIn::start().await;
  let voice = HttpVoice::new(&unit.peer("t"));

  unit.answer("POST /hearings", 200, json!({ "text": "hello" }));

  for service in [None, Some(Service { id: 7, account: 3 })] {
    voice.hear(b"{}".to_vec(), Some("en"), Some("talk"), service).await.unwrap();
  }

  let took: Vec<_> = unit.calls().into_iter().map(|call| (call.query, call.owner_key)).collect();

  assert_eq!(
    took,
    [
      ("language=en&talk=talk".to_owned(), None),
      ("language=en&talk=talk&service=7".to_owned(), Some("3".to_owned())),
    ]
  );
}

#[tokio::test]
async fn a_print_is_read_and_deleted_and_one_the_engine_keeps_none_of_is_no_failure() {
  let unit = StandIn::start().await;
  let voice = HttpVoice::new(&unit.peer("t"));

  unit.answer(
    "GET /voiceprints/3",
    200,
    json!({ "key": "3", "model": "m", "seconds": 4.5, "consentedAt": 7 }),
  );
  unit.answer_empty("DELETE /voiceprints/3", 204);

  assert_eq!(
    voice.print("3").await,
    Ok(Some(Print {
      seconds: 4.5,
      consented_at: 7
    }))
  );
  assert_eq!(voice.delete_print("3").await, Ok(()));

  let gone = json!({ "code": "not-found", "error": "no voice print" });

  unit.answer("GET /voiceprints/3", 404, gone.clone());
  unit.answer("DELETE /voiceprints/3", 404, gone);

  assert_eq!(voice.print("3").await, Ok(None));
  assert_eq!(voice.delete_print("3").await, Ok(()));
  assert_eq!(
    unit.took()[..2],
    [call("GET /voiceprints/3", "", None), call("DELETE /voiceprints/3", "", None)]
  );
}

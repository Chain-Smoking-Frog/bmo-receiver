//! The gate port against a stand-in of the gate's published routes (`docs/api.md`, 「Reference」, 「Judgements」
//! and 「Gates」).

use receiver_ports::gate::{Audience, Gate, HttpGate, Judgement};
use serde_json::json;

use crate::stand_in::{StandIn, call};

#[tokio::test]
async fn every_call_on_the_gate_goes_out_in_the_shape_the_gate_publishes() {
  let unit = StandIn::start().await;
  let gate = HttpGate::new(&unit.peer("t"));

  unit.answer("POST /judgements", 201, json!({ "id": 1 }));
  unit.answer_empty("POST /judgements/attached", 204);
  unit.answer_empty("POST /options/copied", 204);
  unit.answer("GET /reference/index", 200, json!({ "groups": [] }));

  let judgement = Judgement {
    room_id: -7,
    message_id: None,
    gate_name: "round".to_owned(),
    verdict: "skip".to_owned(),
    detail: None,
    ms: Some(12),
    round: None,
  };

  gate.judge(&judgement).await.unwrap();
  gate.attach(-7, 12, 1_700_000_000_000).await.unwrap();
  gate.copy_options("agent-d", "agent-a").await.unwrap();
  gate.index(-7, None, Some("agent-a"), Audience::Internal).await.unwrap();

  assert_eq!(
    unit.took(),
    [
      call(
        "POST /judgements",
        "",
        Some(json!({ "roomId": -7, "gateName": "round", "verdict": "skip", "ms": 12 }))
      ),
      call(
        "POST /judgements/attached",
        "",
        Some(json!({ "roomId": -7, "messageId": 12, "since": 1_700_000_000_000_i64 }))
      ),
      call(
        "POST /options/copied",
        "",
        Some(json!({ "agentName": "agent-d", "fromAgentName": "agent-a" }))
      ),
      call("GET /reference/index", "room=-7&agent=agent-a&audience=internal", None),
    ]
  );
  assert!(unit.calls().iter().all(|call| call.authorization.as_deref() == Some("Bearer t")));
}

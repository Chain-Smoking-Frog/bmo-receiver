//! The routes that send into rooms and wake agents: sends, instructions, talks, handoffs, handovers, kept
//! lines, the voice briefing and notices.

use super::*;

pub(super) fn add(document: &mut Document) {
  add!(
    document,
    "GET",
    "/rooms/{roomId}/notices",
    "notices",
    "Notices",
    "The notices a room was voiced, by kind and span.",
    vec![
      path_parameter("roomId"),
      parameter("before", "integer", false),
      parameter("after", "integer", false),
      parameter("limit", "integer", false),
      parameter("kind", "string", false),
      parameter("from", "integer", false),
      parameter("to", "integer", false)
    ],
    None,
    vec![(200, json_answer::<Page<Notice>>(&mut document.generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/notices",
    "notice",
    "Notices",
    "A notice queued for the room's voice.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(document.generator.subschema_for::<Value>()),
    vec![(201, json_answer::<Created>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "private-room", "upstream-failed", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/send-verbs",
    "sendVerbs",
    "Sends",
    "The verbs of the road a send naming `via` goes out on in the room; one provider's own are its `can` on `GET /providers`.",
    vec![path_parameter("roomId"), parameter("via", "string", false)],
    None,
    vec![(200, json_answer::<SendVerbs>(&mut document.generator))],
    vec!["unauthorized", "conflict", "failed"]
  );
  add!(
    document,
    "POST",
    "/instructions",
    "queueInstruction",
    "Instructions",
    "An instruction queued for an agent's session in a room.",
    vec![],
    Some(document.generator.subschema_for::<InstructionRequest>()),
    vec![(201, json_answer::<Created>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "private-room-missing", "upstream-failed", "failed"]
  );
  add!(
    document,
    "GET",
    "/instructions/{instructionId}",
    "instruction",
    "Instructions",
    "How far the instruction named has gone.",
    vec![path_parameter("instructionId")],
    None,
    vec![(200, json_answer::<Instruction>(&mut document.generator))],
    vec!["unauthorized", "not-found", "failed"]
  );
  add!(
    document,
    "DELETE",
    "/instructions/{instructionId}",
    "withdrawInstruction",
    "Instructions",
    "The instruction not yet taken withdrawn.",
    vec![path_parameter("instructionId")],
    None,
    vec![(204, empty_answer())],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/words",
    "accountWords",
    "Sends",
    "Words an account said in a room in the console, kept under the owner's sender for the owner's account and under the account's record identity for any other.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(document.generator.subschema_for::<AccountWords>()),
    vec![(201, json_answer::<Created>(&mut document.generator))],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "no-route",
      "conflict",
      "room-archived",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/word-files",
    "accountWordFiles",
    "Sends",
    "Files an account sent into a room in the console, as a form: the owner's files form with account and name in place of chatId.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(document.generator.subschema_for::<Value>()),
    vec![(200, json_answer::<Value>(&mut document.generator))],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "no-route",
      "room-archived",
      "private-room",
      "too-large",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/live-talks",
    "openLiveTalk",
    "Sends",
    "A live voice talk held open in a supervisor's own room or the speaker's private room, its body account, name and since, answered with the talk's name, the voices the account knows and the names its hearing is to be told of.",
    vec![path_parameter("roomId")],
    Some(document.generator.subschema_for::<Value>()),
    vec![(200, json_answer::<Value>(&mut document.generator))],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "no-route",
      "not-own-room",
      "room-archived",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "DELETE",
    "/rooms/{roomId}/live-talks",
    "closeLiveTalk",
    "Sends",
    "The account's live talk switched on at since let go, its body account and since.",
    vec![path_parameter("roomId")],
    Some(document.generator.subschema_for::<Value>()),
    vec![(200, json_answer::<Value>(&mut document.generator))],
    vec!["unauthorized", "forbidden", "bad-request", "private-room", "upstream-failed", "failed"]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/live-parts",
    "livePart",
    "Sends",
    "One part of a live talk, as a form of talk, part (the hearing stream's part event as JSON), passing, cut and the part's sound, kept and handed to the room's agents and answered with messageId, speaker and unknown.",
    vec![path_parameter("roomId")],
    Some(document.generator.subschema_for::<Value>()),
    vec![(200, json_answer::<Value>(&mut document.generator))],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "no-route",
      "no-talk",
      "room-archived",
      "private-room",
      "unkept",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/live-sounds",
    "liveSound",
    "Sends",
    "One sound of a live talk that is no speech, as a form of talk, sound (the hearing stream's sound event as JSON) and the sound itself, kept in the room and answered with messageId.",
    vec![path_parameter("roomId")],
    Some(document.generator.subschema_for::<Value>()),
    vec![(200, json_answer::<Value>(&mut document.generator))],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "no-route",
      "no-talk",
      "room-archived",
      "private-room",
      "unkept",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/live-parts/{messageId}/claim",
    "claimLiveVoice",
    "Sends",
    "The voice that spoke a live talk's part saved as its speaker's, asked by the part's supervisor in its own round, its body asker and name.",
    vec![path_parameter("roomId"), path_parameter("messageId")],
    Some(document.generator.subschema_for::<Value>()),
    vec![(200, json_answer::<Value>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-own-round",
      "not-their-part",
      "no-part",
      "unjudged",
      "not-saved",
      "failed"
    ]
  );
  add!(
    document,
    "POST",
    "/sends",
    "send",
    "Sends",
    "A send carried as its asker in its own round, or handed to the room's supervisor, answered with its lines or its refusal.",
    vec![],
    Some(document.generator.subschema_for::<SendRequest>()),
    vec![(200, json_answer::<SendAnswer>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "failed"]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/messages/{messageId}/forwards",
    "forward",
    "Sends",
    "A message forwarded into another room, kept there as the forwarding account's, the owner's where the body names none, and marked as forwarded.",
    vec![
      path_parameter("roomId"),
      path_parameter("messageId"),
      parameter("account", "integer", false)
    ],
    Some(document.generator.subschema_for::<Forward>()),
    vec![(201, json_answer::<Value>(&mut document.generator))],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "not-found",
      "conflict",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "POST",
    "/talks",
    "talk",
    "Talks",
    "A talk the owner has with the default answerer about a topic it names.",
    vec![],
    Some(document.generator.subschema_for::<Talk>()),
    vec![(200, json_answer::<TalkAnswer>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "conflict", "not-ready", "failed"]
  );
  add!(
    document,
    "POST",
    "/handoffs/{sessionId}",
    "handOff",
    "Handoffs",
    "A standing session, named as the agency names it, asked for its handoff file ahead of a fresh session, kept for that session's first round.",
    vec![name_parameter("sessionId")],
    Some(document.generator.subschema_for::<HandoffAsked>()),
    vec![(200, json_answer::<HandoffWritten>(&mut document.generator)), (204, empty_answer())],
    vec!["unauthorized", "bad-request", "upstream-failed", "stopping"]
  );
  add!(
    document,
    "POST",
    "/handovers/{agentName}",
    "handOver",
    "Handovers",
    "An agent's one session asked to hand over at its next round: it writes its handoff note and a fresh session opens on it.",
    vec![name_parameter("agentName")],
    Some(document.generator.subschema_for::<HandoverAsked>()),
    vec![(202, json_answer::<HandoverPending>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "conflict", "upstream-failed"]
  );
  add!(
    document,
    "POST",
    "/lines/{agentName}",
    "keepLine",
    "Kept lines",
    "A fixed line another unit composes kept in the agent's owner's private room, in its record alone and sent to no chat service.",
    vec![name_parameter("agentName")],
    Some(document.generator.subschema_for::<KeptLineAsked>()),
    vec![(201, json_answer::<KeptLine>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "conflict", "private-room-missing", "upstream-failed"]
  );
  add!(
    document,
    "GET",
    "/voice-briefing",
    "voiceBriefing",
    "Voice briefing",
    "The voice briefing's two switches as they stand.",
    vec![],
    None,
    vec![(200, json_answer::<VoiceBriefing>(&mut document.generator))],
    vec!["unauthorized"]
  );
  add!(
    document,
    "PUT",
    "/voice-briefing",
    "switchVoiceBriefing",
    "Voice briefing",
    "One of the voice briefing's switches moved; moving the whole briefing is told to the owner, and setting it off stops every briefing the voice engine holds.",
    vec![],
    Some(document.generator.subschema_for::<VoiceBriefingSwitch>()),
    vec![(200, json_answer::<VoiceBriefing>(&mut document.generator))],
    vec!["unauthorized", "one-switch", "upstream-failed"]
  );
  add!(
    document,
    "GET",
    "/notice-switches",
    "noticeSwitches",
    "Notices",
    "The two notice switches of the account named as Owner-Key, the restart's and the rest's, kept on its private chat, as they stand.",
    vec![],
    None,
    vec![(200, json_answer::<NoticeSwitches>(&mut document.generator))],
    vec!["unauthorized", "private-room-missing"]
  );
  add!(
    document,
    "PUT",
    "/notice-switches/{kind}",
    "switchNotice",
    "Notices",
    "One of the notice switches of the account named as Owner-Key moved, answered with both as they now stand.",
    vec![name_parameter("kind")],
    Some(document.generator.subschema_for::<NoticeSwitch>()),
    vec![(200, json_answer::<NoticeSwitches>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "private-room-missing", "failed"]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/messages/{messageId}/reading",
    "readLine",
    "Voice briefing",
    "A line's full reading, made from the line's own words in the voice engine where none stands, answered as it stands there otherwise.",
    vec![
      path_parameter("roomId"),
      path_parameter("messageId"),
      parameter("account", "integer", false)
    ],
    None,
    vec![(200, json_answer::<LineReading>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "voiceless",
      "untranslated",
      "unreachable",
      "private-room",
      "upstream-failed"
    ]
  );
}

//! The routes of supervisors.

use super::*;

pub(super) fn add(document: &mut Document) {
  add!(
    document,
    "POST",
    "/supervisors",
    "addSupervisor",
    "Supervisors",
    "A supervisor added with a room of the console's own.",
    vec![],
    Some(document.generator.subschema_for::<SupervisorRequest>()),
    vec![(201, json_answer::<SupervisorAdded>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-owners-account",
      "name",
      "label",
      "room",
      "name-taken",
      "provider",
      "model",
      "repository",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "POST",
    "/supervisors/{supervisorName}/resets",
    "resetSupervisor",
    "Supervisors",
    "A supervisor started afresh, handed the rooms that name it alone and beside another.",
    vec![name_parameter("supervisorName")],
    Some(document.generator.subschema_for::<SupervisorReset>()),
    vec![(200, json_answer::<Value>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "upstream-failed"]
  );
  add!(
    document,
    "GET",
    "/supervisors/{supervisorName}/rooms",
    "supervisorRooms",
    "Supervisors",
    "The rooms a supervisor answers: those that name it and, for the default answerer, those naming none.",
    vec![name_parameter("supervisorName")],
    None,
    vec![(200, json_answer::<Page<SupervisorRoom>>(&mut document.generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "GET",
    "/supervisors/{supervisorName}/watches",
    "answerWatches",
    "Supervisors",
    "A supervisor's standing answer watches, those of one room where one is named, oldest first.",
    vec![name_parameter("supervisorName"), parameter("chat", "integer", false)],
    None,
    vec![(200, json_answer::<Page<AnswerWatch>>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "failed"]
  );
  add!(
    document,
    "POST",
    "/supervisors/{supervisorName}/watches",
    "openAnswerWatch",
    "Supervisors",
    "An answer watch opened on a person in a room the receiver holds.",
    vec![name_parameter("supervisorName")],
    Some(document.generator.subschema_for::<AnswerWatchRequest>()),
    vec![(201, json_answer::<AnswerWatch>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "failed"]
  );
  add!(
    document,
    "DELETE",
    "/supervisors/{supervisorName}/watches/{watchId}",
    "closeAnswerWatch",
    "Supervisors",
    "One of a supervisor's answer watches closed.",
    vec![name_parameter("supervisorName"), path_parameter("watchId")],
    None,
    vec![(200, json_answer::<AnswerWatchClosed>(&mut document.generator))],
    vec!["unauthorized", "not-found", "failed"]
  );
  add!(
    document,
    "GET",
    "/supervisors/{supervisorName}/rooms/{roomId}/messages",
    "supervisorRoomMessages",
    "Supervisors",
    "A group room's messages as a supervisor reads them: the room's answerer, or a member's own supervisor.",
    vec![
      name_parameter("supervisorName"),
      path_parameter("roomId"),
      parameter("before", "integer", false),
      parameter("after", "integer", false),
      parameter("limit", "integer", false)
    ],
    None,
    vec![(200, json_answer::<Page<Message>>(&mut document.generator))],
    vec!["unauthorized", "not-a-group", "not-a-member", "not-found", "failed"]
  );
  add!(
    document,
    "GET",
    "/acting-account",
    "actingAccount",
    "Supervisors",
    "The account the agent verbs of an agent act as: the named agent's own owner account alone, a call naming none refused no-agent; and whether the relation store names that account a platform administrator. With room, personalRound is judged by the rounds carried in that room alone.",
    vec![parameter("supervisor", "string", false), parameter("room", "integer", false)],
    None,
    vec![(200, json_answer::<ActingAccount>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "conflict", "upstream-failed", "failed"]
  );
  add!(
    document,
    "GET",
    "/acting-ground",
    "actingGround",
    "Supervisors",
    "Whose ground the named agent stands on, as a relation subject, and the folders of that ground: a supervisor's or an agent's owner account, the organisation unit an agent is filed under, or the account the job running on a worker acts as.",
    vec![parameter("supervisor", "string", false)],
    None,
    vec![(200, json_answer::<ActingGround>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "conflict", "upstream-failed", "failed"]
  );
  add!(
    document,
    "GET",
    "/default-answerer",
    "defaultAnswerer",
    "Supervisors",
    "The supervisor that answers every room naming none.",
    vec![],
    None,
    vec![(200, json_answer::<DefaultAnswerer>(&mut document.generator))],
    vec!["unauthorized"]
  );
  add!(
    document,
    "PUT",
    "/default-answerer",
    "setDefaultAnswerer",
    "Supervisors",
    "The default answerer setting moved to a supervisor the agency registers.",
    vec![],
    Some(document.generator.subschema_for::<DefaultAnswerer>()),
    vec![(200, json_answer::<DefaultAnswerer>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "upstream-failed", "failed"]
  );
  add!(
    document,
    "DELETE",
    "/supervisors/{supervisorName}",
    "removeSupervisor",
    "Supervisors",
    "A supervisor taken out, the rooms naming it handed to the agency as shared; a seeded supervisor, the \
     default answerer and one a round holds are refused.",
    vec![
      name_parameter("supervisorName"),
      parameter("by", "string", false),
      parameter("forgetBrain", "boolean", false),
      parameter("force", "boolean", false),
    ],
    None,
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "not-found",
      "conflict",
      "upstream-failed",
      "failed"
    ]
  );
}

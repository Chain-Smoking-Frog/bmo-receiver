//! The receiver's OpenAPI 3.1 document (`docs/openapi.json`): every route of the fixed API, in the common wire
//! format. The bodies' schemas are generated from this crate's own types; the TypeScript package is generated from
//! this document.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use schemars::Schema;
use schemars::generate::{SchemaGenerator, SchemaSettings};
use serde_json::{Map, Value, json};

use crate::types::*;
use crate::wire::{ListedPage, Page, WireError};

/// Where the schemas the routes refer to stand in the document.
const SCHEMAS: &str = "/components/schemas";

const DESCRIPTION: &str = "The chat receiver: the rooms and their messages, the rules, rights and windows of each \
  room, the envelope a round goes out in, and the waking of the agents a room's words, a quiet instruction or a \
  job's end calls for. Every route answers in the common wire format: camelCase keys, times as integers of epoch \
  milliseconds, rooms, messages and people as signed 64-bit integers, lists as pages of items and more, and every \
  failure as a non-2xx answer carrying code and error. The routes a chat provider hands messages over on stand \
  under /chat, as bmo-chat's protocol states them.";

/// One route as the document states it.
struct Route {
  id: &'static str,
  tag: &'static str,
  summary: &'static str,
  parameters: Vec<Value>,
  body: Option<Schema>,
  /// Whether a call must carry the body; a route that reads a missing body as an empty one says it may not.
  body_required: bool,
  answers: Vec<(u16, Option<Value>)>,
  codes: Vec<&'static str>,
}

fn parameter(name: &str, kind: &str, required: bool) -> Value {
  json!({
    "name": name,
    "in": "query",
    "required": required,
    "schema": { "type": kind },
  })
}

fn choice_parameter(name: &str, values: &[&str]) -> Value {
  json!({
    "name": name,
    "in": "query",
    "required": false,
    "schema": { "type": "string", "enum": values },
  })
}

fn path_parameter(name: &str) -> Value {
  json!({
    "name": name,
    "in": "path",
    "required": true,
    "schema": { "type": "integer", "format": "int64" },
  })
}

fn name_parameter(name: &str) -> Value {
  json!({
    "name": name,
    "in": "path",
    "required": true,
    "schema": { "type": "string" },
  })
}

fn json_answer<Answer: JsonSchema>(generator: &mut SchemaGenerator) -> Option<Value> {
  Some(json!({ "application/json": { "schema": generator.subschema_for::<Answer>() } }))
}

fn bytes_answer() -> Option<Value> {
  Some(json!({ "application/octet-stream": { "schema": { "type": "string", "format": "binary" } } }))
}

fn empty_answer() -> Option<Value> {
  None
}

impl Route {
  fn operation(self, error: &Schema) -> Value {
    let mut responses = Map::new();

    for (status, content) in self.answers {
      let description = match status {
        201 => "Created.",
        204 => "Done; no content.",
        _ => "Answered.",
      };
      let mut answer = json!({ "description": description });
      if let Some(content) = content {
        answer["content"] = content;
      }
      responses.insert(status.to_string(), answer);
    }

    if !self.codes.is_empty() {
      let codes = self.codes.join(", ");
      responses.insert(
        "default".to_owned(),
        json!({
          "description": format!("A refusal or failure: {}", codes),
          "content": { "application/json": { "schema": error } },
        }),
      );
    }

    let mut operation = json!({
      "operationId": self.id,
      "tags": [self.tag],
      "summary": self.summary,
      "responses": responses,
      "x-codes": self.codes,
    });
    if !self.parameters.is_empty() {
      operation["parameters"] = self.parameters.into();
    }
    if let Some(body) = self.body {
      operation["requestBody"] = json!({
        "required": self.body_required,
        "content": { "application/json": { "schema": body } },
      });
    }

    operation
  }
}

/// The document as JSON.
pub fn openapi() -> Value {
  let mut generator = SchemaSettings::draft2020_12()
    .for_serialize()
    .with(|settings| {
      settings.definitions_path = SCHEMAS.into();
      settings.meta_schema = None;
    })
    .into_generator();
  let error: Schema = generator.subschema_for::<WireError>();
  let route = |item: Route| item.operation(&error);
  let mut paths: BTreeMap<String, Value> = BTreeMap::new();

  macro_rules! on {
    ($method:literal, $path:literal, $id:literal, $tag:literal, $summary:literal, { params: $params:expr, body: $body:expr, answers: $answers:expr, codes: $codes:expr }) => {
      on!($method, $path, $id, $tag, $summary, {
        params: $params,
        body: $body,
        body_required: true,
        answers: $answers,
        codes: $codes
      })
    };
    ($method:literal, $path:literal, $id:literal, $tag:literal, $summary:literal, { params: $params:expr, body: $body:expr, body_required: $required:expr, answers: $answers:expr, codes: $codes:expr }) => {{
      let item = Route {
        id: $id,
        tag: $tag,
        summary: $summary,
        parameters: $params,
        body: $body,
        body_required: $required,
        answers: $answers,
        codes: $codes,
      };
      route(item)
    }};
  }

  let put = |paths: &mut BTreeMap<String, Value>, path: &str, method: &str, operation: Value| {
    let entry = paths.entry(path.to_owned()).or_insert_with(|| json!({}));
    entry[method.to_lowercase()] = operation;
  };

  macro_rules! add {
    ($method:literal, $path:literal, $id:literal, $tag:literal, $summary:literal, $params:expr, $body:expr, $answers:expr, $codes:expr) => {{
      let operation = on!($method, $path, $id, $tag, $summary, {
        params: $params,
        body: $body,
        answers: $answers,
        codes: $codes
      });
      put(&mut paths, $path, $method, operation);
    }};
  }

  // A route whose body may be left out, read then as an empty one.
  macro_rules! add_optional_body {
    ($method:literal, $path:literal, $id:literal, $tag:literal, $summary:literal, $params:expr, $body:expr, $answers:expr, $codes:expr) => {{
      let operation = on!($method, $path, $id, $tag, $summary, {
        params: $params,
        body: Some($body),
        body_required: false,
        answers: $answers,
        codes: $codes
      });
      put(&mut paths, $path, $method, operation);
    }};
  }

  add!(
    "GET",
    "/health",
    "health",
    "Health",
    "Whether the receiver is ready, why not where it is not, and its version.",
    vec![],
    None,
    vec![(200, json_answer::<Health>(&mut generator))],
    vec!["bad-request", "unauthorized", "failed"]
  );
  add!(
    "GET",
    "/owner",
    "owner",
    "Rooms",
    "The owner as a sender: the number every road knows him by.",
    vec![],
    None,
    vec![(200, json_answer::<Owner>(&mut generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    "GET",
    "/accounts/{account}/private-room",
    "privateRoom",
    "Rooms",
    "An account's private room, found the same way for everyone.",
    vec![path_parameter("account")],
    None,
    vec![(200, json_answer::<PrivateRoom>(&mut generator))],
    vec!["unauthorized", "private-room-missing", "upstream-failed", "failed"]
  );
  add!(
    "GET",
    "/senders/{sender}/private-room",
    "senderPrivateRoom",
    "Rooms",
    "A sender's private room: the private room of the account the sender is linked to.",
    vec![path_parameter("sender")],
    None,
    vec![(200, json_answer::<PrivateRoom>(&mut generator))],
    vec!["unauthorized", "private-room-missing", "upstream-failed", "failed"]
  );
  add!(
    "GET",
    "/rooms",
    "rooms",
    "Rooms",
    "Every room the record shows, the pinned ones first.",
    vec![],
    None,
    vec![(200, json_answer::<Page<Room>>(&mut generator))],
    vec!["unauthorized", "upstream-failed", "failed"]
  );
  add!(
    "POST",
    "/rooms",
    "addRoom",
    "Rooms",
    "A room added on a chat service, one of its account's rooms or the room a conversation it starts comes to, kept with its title and its providers set to that service and the record. The account named as Owner-Key is its adder, written its owner in the relation store; an addition on a chat service naming none is refused bad-request.",
    vec![],
    Some(generator.subschema_for::<RoomAddition>()),
    vec![(201, json_answer::<Room>(&mut generator))],
    vec!["unauthorized", "bad-request", "conflict", "upstream-failed", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}",
    "room",
    "Rooms",
    "One room.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<Room>(&mut generator))],
    vec!["unauthorized", "not-found", "upstream-failed", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/registration",
    "roomRegistration",
    "Rooms",
    "What the receiver holds of a room's registration, read by the administrator in a room he governs: whether it was added, its providers, its answerers, and whether it is read-only and by which chat services.",
    vec![path_parameter("roomId"), parameter("by", "string", true)],
    None,
    vec![(200, json_answer::<RoomRegistration>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-administrator",
      "not-room-leader",
      "not-found",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    "GET",
    "/rooms/{roomId}/leaders",
    "roomLeaders",
    "Rooms",
    "Who leads a room: the accounts that own a supervisor answering it and the units one is filed under.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<RoomLeaders>(&mut generator))],
    vec!["unauthorized", "upstream-failed", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/archive",
    "roomArchive",
    "Rooms",
    "Whether a room is archived and locked, when and by whom.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<RoomArchive>(&mut generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    "PUT",
    "/rooms/{roomId}/archive",
    "changeRoomArchive",
    "Rooms",
    "A room archived and locked, or opened again, by an account that governs it: its leader, a head of a unit that leads it, or the administrator in a room no account or unit leads.",
    vec![
      path_parameter("roomId"),
      parameter("by", "string", true),
      parameter("account", "integer", false)
    ],
    Some(generator.subschema_for::<ChangeRoomArchive>()),
    vec![(200, json_answer::<RoomArchive>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-room-leader",
      "not-found",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    "GET",
    "/rooms/{roomId}/title",
    "roomTitle",
    "Rooms",
    "A room's name.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<RoomTitle>(&mut generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    "PUT",
    "/rooms/{roomId}/title",
    "changeRoomTitle",
    "Rooms",
    "A room on the record alone retitled; a room a chat service carries keeps its service's title.",
    vec![path_parameter("roomId")],
    Some(generator.subschema_for::<ChangeRoomTitle>()),
    vec![(200, json_answer::<RoomTitle>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "private-room",
      "titled-by-service",
      "failed"
    ]
  );
  add!(
    "GET",
    "/rooms/{roomId}/answerers",
    "roomAnswerers",
    "Rooms",
    "The default answerer, the voice and every agent answering a room.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<Answerers>(&mut generator))],
    vec!["unauthorized", "upstream-failed", "failed"]
  );
  add!(
    "GET",
    "/answerers",
    "answerers",
    "Rooms",
    "Every room with its agents answering it, or one room's where named.",
    vec![parameter("room", "integer", false)],
    None,
    vec![(200, json_answer::<Page<RoomAnswerers>>(&mut generator))],
    vec!["unauthorized", "upstream-failed", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/messages",
    "messages",
    "Messages",
    "A room's messages, by a cursor and a limit, those carrying a text or holding a kind, or an agent's unread or marked ones.",
    vec![
      path_parameter("roomId"),
      parameter("before", "integer", false),
      parameter("after", "integer", false),
      parameter("limit", "integer", false),
      parameter("agentName", "string", false),
      parameter("since", "integer", false),
      parameter("marked", "boolean", false),
      parameter("unread", "boolean", false),
      parameter("by", "string", false),
      parameter("q", "string", false),
      choice_parameter("holding", &["media", "file", "music", "voice", "link"])
    ],
    None,
    vec![(200, json_answer::<Page<Message>>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/messages/{messageId}",
    "message",
    "Messages",
    "One message.",
    vec![path_parameter("roomId"), path_parameter("messageId")],
    None,
    vec![(200, json_answer::<Message>(&mut generator))],
    vec!["unauthorized", "not-found", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/messages/{messageId}/metadata",
    "messageMetadata",
    "Messages",
    "What the chat service handed over beside a message.",
    vec![path_parameter("roomId"), path_parameter("messageId")],
    None,
    vec![(200, json_answer::<MessageMetadata>(&mut generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/messages/{messageId}/sender-is-owner",
    "senderIsOwner",
    "Messages",
    "Whether the message's sender is the owner in that room.",
    vec![path_parameter("roomId"), path_parameter("messageId")],
    None,
    vec![(200, json_answer::<SenderOwner>(&mut generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/messages/{messageId}/files",
    "messageFiles",
    "Messages",
    "A message's files, by their place.",
    vec![path_parameter("roomId"), path_parameter("messageId")],
    None,
    vec![(200, json_answer::<Page<FileEntry>>(&mut generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/messages/{messageId}/files/{place}",
    "messageFile",
    "Messages",
    "The bytes of one of a message's files.",
    vec![
      path_parameter("roomId"),
      path_parameter("messageId"),
      name_parameter("place"),
      parameter("download", "boolean", false)
    ],
    None,
    vec![(200, bytes_answer()), (206, bytes_answer())],
    vec!["unauthorized", "not-found"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/messages/{messageId}/picture",
    "messagePicture",
    "Messages",
    "The bytes of a message's picture: its first, or the one at `place`, from 0, among its pictures.",
    vec![
      path_parameter("roomId"),
      path_parameter("messageId"),
      parameter("place", "integer", false)
    ],
    None,
    vec![(200, bytes_answer())],
    vec!["unauthorized", "not-found"]
  );
  add!(
    "POST",
    "/rooms/{roomId}/file-fills",
    "fillFiles",
    "Messages",
    "A bounded pass over a room's placeholder rows that kept no file, asking its chat service for their files again, each row asked once.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(generator.subschema_for::<FileFill>()),
    vec![(200, json_answer::<FileFills>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "room-fetches-no-files",
      "room-files-filling",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    "POST",
    "/rooms/{roomId}/line-mends",
    "mendLines",
    "Messages",
    "A pass over the room's lines the record misfiled as an agent's: each loses its agent and takes its person's name, and a mended row that kept no file is asked of its chat service by the number its delivery there was answered under.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(generator.subschema_for::<LineMend>()),
    vec![(200, json_answer::<LineMends>(&mut generator))],
    vec!["unauthorized", "bad-request", "private-room", "upstream-failed", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/day-start",
    "dayStart",
    "Messages",
    "The first message a person said at or after a moment.",
    vec![path_parameter("roomId"), parameter("from", "integer", true)],
    None,
    vec![(200, json_answer::<Value>(&mut generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/message-hits",
    "messageHits",
    "Messages",
    "Every message of the whole room carrying the phrase `q`, oldest first, by number; none for a blank phrase.",
    vec![path_parameter("roomId"), parameter("q", "string", false)],
    None,
    vec![(200, json_answer::<MessageHits>(&mut generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    "GET",
    "/avatars",
    "avatars",
    "Rooms",
    "The profile pictures kept, oldest taken first.",
    vec![parameter("after", "integer", false), parameter("limit", "integer", false)],
    None,
    vec![(200, json_answer::<Avatars>(&mut generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/avatar",
    "roomAvatar",
    "Rooms",
    "The bytes of a room's kept profile picture.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, bytes_answer())],
    vec!["unauthorized", "not-found"]
  );
  add!(
    "GET",
    "/people/{personId}/avatar",
    "personAvatar",
    "Rooms",
    "The bytes of a person's kept profile picture.",
    vec![path_parameter("personId")],
    None,
    vec![(200, bytes_answer())],
    vec!["unauthorized", "not-found"]
  );
  add!(
    "PUT",
    "/avatars/{kind}/{subject}",
    "setAvatar",
    "Rooms",
    "A picture set from the console on a room, a person or an agent, as a form with one picture, by one who governs the subject.",
    vec![
      name_parameter("kind"),
      name_parameter("subject"),
      parameter("account", "integer", false)
    ],
    Some(generator.subschema_for::<Value>()),
    vec![(200, json_answer::<Value>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "picture-forbidden",
      "unknown-kind",
      "no-picture-given",
      "not-a-picture",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    "DELETE",
    "/avatars/{kind}/{subject}",
    "unsetAvatar",
    "Rooms",
    "A picture set from the console let go by one who governs the subject, so the one its chat service handed over stands.",
    vec![
      name_parameter("kind"),
      name_parameter("subject"),
      parameter("account", "integer", false)
    ],
    None,
    vec![(200, json_answer::<Value>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "picture-forbidden",
      "unknown-kind",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    "GET",
    "/rooms/{roomId}/pictures",
    "pictures",
    "Rooms",
    "A room's pictures, walked from a picture the reader holds.",
    vec![
      path_parameter("roomId"),
      parameter("at", "integer", false),
      parameter("before", "integer", false),
      parameter("after", "integer", false),
      parameter("limit", "integer", false)
    ],
    None,
    vec![(200, json_answer::<Pictures>(&mut generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/figures",
    "figures",
    "Rooms",
    "A room's figures, by hour and agent.",
    vec![path_parameter("roomId"), parameter("zone", "string", false)],
    None,
    vec![(200, json_answer::<Figures>(&mut generator))],
    vec!["unauthorized", "bad-request", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/window",
    "window",
    "Rooms",
    "How long the default answerer's window in a room has left.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<Window>(&mut generator))],
    vec!["unauthorized", "upstream-failed", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/situation",
    "situation",
    "Rooms",
    "A room's situation note as it stands, with when it last changed.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<RoomSituation>(&mut generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    "GET",
    "/providers",
    "providers",
    "Rooms",
    "Every chat provider a room may be on.",
    vec![],
    None,
    vec![(200, json_answer::<Page<Provider>>(&mut generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    "GET",
    "/providers/{key}/rooms",
    "accountRooms",
    "Rooms",
    "The rooms a provider's account is in, or those of the messenger account the person `accountId` names set on it, off its own listing, each with whether the receiver holds it and whether it added it.",
    vec![
      name_parameter("key"),
      parameter("after", "integer", false),
      parameter("limit", "integer", false),
      parameter("accountId", "integer", false)
    ],
    None,
    vec![(200, json_answer::<ListedPage<AccountRoom>>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "conflict",
      "upstream-failed",
      "not-ready",
      "failed"
    ]
  );
  add!(
    "GET",
    "/providers/{key}/keeping",
    "serviceKeeping",
    "Rooms",
    "Whether a chat service's rooms that stand on no list are kept, or, where `account` names a person, the rooms their messenger account reads there.",
    vec![name_parameter("key"), parameter("account", "integer", false)],
    None,
    vec![(200, json_answer::<ServiceKeeping>(&mut generator))],
    vec!["unauthorized", "not-found", "failed"]
  );
  add!(
    "PUT",
    "/providers/{key}/keeping",
    "setServiceKeeping",
    "Rooms",
    "Sets whether a chat service's rooms that stand on no list are kept, or, where `account` names a person, their own choice for the rooms their messenger account reads there.",
    vec![name_parameter("key"), parameter("account", "integer", false)],
    Some(generator.subschema_for::<ServiceKeeping>()),
    vec![(200, json_answer::<ServiceKeeping>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "failed"]
  );
  add!(
    "PUT",
    "/rooms/{roomId}/keeping",
    "setRoomKeeping",
    "Rooms",
    "Sets one room's keeping choice over its readers' and its service's, or takes it away with null.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(generator.subschema_for::<RoomKeeping>()),
    vec![(200, json_answer::<RoomKeeping>(&mut generator))],
    vec!["unauthorized", "bad-request", "private-room", "failed"]
  );
  add!(
    "PUT",
    "/rooms/{roomId}/own-program",
    "setOwnProgram",
    "Rooms",
    "Sets whether a room keeps a program of its own: every supervisor's rounds there go on a lane and a session of the room's own from its next round.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(generator.subschema_for::<OwnProgram>()),
    vec![(200, json_answer::<OwnProgram>(&mut generator))],
    vec!["unauthorized", "bad-request", "private-room", "failed"]
  );
  add!(
    "PUT",
    "/rooms/{roomId}/listed",
    "setListed",
    "Rooms",
    "Sets whether a room stands on the console's room list: a room left off it belongs to another unit's screen.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(generator.subschema_for::<Listed>()),
    vec![(200, json_answer::<Listed>(&mut generator))],
    vec!["unauthorized", "bad-request", "private-room", "failed"]
  );
  add!(
    "PUT",
    "/rooms/{roomId}/holder",
    "setHolder",
    "Rooms",
    "Sets the unit that holds a room, which alone removes it from then on; a unit's own call, naming no account.",
    vec![path_parameter("roomId")],
    Some(generator.subschema_for::<Holder>()),
    vec![(200, json_answer::<Holder>(&mut generator))],
    vec!["unauthorized", "bad-request", "failed"]
  );
  add!(
    "PUT",
    "/rooms/{roomId}/avatar-mode",
    "setAvatarMode",
    "Rooms",
    "Sets a room's avatar switch, whether an agent's words may go out in a person's own messenger account there, by an account that governs it.",
    vec![
      path_parameter("roomId"),
      parameter("by", "string", true),
      parameter("account", "integer", false)
    ],
    Some(generator.subschema_for::<AvatarMode>()),
    vec![(200, json_answer::<AvatarMode>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-room-leader", "not-found", "failed"]
  );
  add!(
    "PUT",
    "/rooms/{roomId}/brief",
    "setRoomBrief",
    "Rooms",
    "Sets a room's brief, which rides that room's rounds alone, or takes it away with null.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(generator.subschema_for::<RoomBrief>()),
    vec![(200, json_answer::<RoomBrief>(&mut generator))],
    vec!["unauthorized", "bad-request", "private-room", "failed"]
  );
  add!(
    "GET",
    "/providers/{key}/contacts",
    "accountContacts",
    "Rooms",
    "The contacts of a provider's account, or of the account `accountId` names, off its own listing, each with its one-to-one, whether the receiver holds it and whether it added it.",
    vec![
      name_parameter("key"),
      parameter("after", "integer", false),
      parameter("limit", "integer", false),
      parameter("accountId", "integer", false)
    ],
    None,
    vec![(200, json_answer::<ListedPage<AccountContact>>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "conflict",
      "upstream-failed",
      "not-ready",
      "failed"
    ]
  );
  add!(
    "GET",
    "/providers/{key}/people",
    "findPeople",
    "Rooms",
    "The people a provider finds on its platform under `name` for the account `accountId` names, beyond its contacts, asked now and answered whole as one page, each a contact a one-to-one start takes, with whether the receiver holds that one-to-one and whether it added it; an empty page found nobody. Nothing is opened.",
    vec![
      name_parameter("key"),
      parameter("name", "string", true),
      parameter("accountId", "integer", false)
    ],
    None,
    vec![(200, json_answer::<Page<AccountContact>>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "conflict", "upstream-failed", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/providers",
    "roomProviders",
    "Rooms",
    "The chat providers a room is on, and whether its list was set.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<RoomProviders>(&mut generator))],
    vec!["unauthorized", "not-found", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/members",
    "roomMembers",
    "Rooms",
    "The people in a room as its own chat service lists them, each by the sender number the room's messages carry.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<RoomMembers>(&mut generator))],
    vec![
      "unauthorized",
      "not-found",
      "record-only-room",
      "members-unlisted",
      "members-unheld",
      "upstream-failed",
      "not-ready",
      "failed"
    ]
  );
  add!(
    "PUT",
    "/rooms/{roomId}/providers",
    "chooseProviders",
    "Rooms",
    "A room's chat providers set whole.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(generator.subschema_for::<ChooseProviders>()),
    vec![(200, json_answer::<RoomProviders>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "providers-fixed",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    "GET",
    "/rooms/{roomId}/roads",
    "road",
    "Rooms",
    "A room's road: whom the room is private to, and whether a one-to-one.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<Road>(&mut generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/own-number",
    "ownNumber",
    "Rooms",
    "The sender an agent's own words stand under in a room.",
    vec![path_parameter("roomId"), parameter("agentName", "string", true)],
    None,
    vec![(200, json_answer::<OwnNumber>(&mut generator))],
    vec!["unauthorized", "upstream-failed", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/spoke-between",
    "spokeBetween",
    "People",
    "Whether a person spoke in a room in a span.",
    vec![
      path_parameter("roomId"),
      parameter("person", "integer", true),
      parameter("from", "integer", true),
      parameter("to", "integer", true)
    ],
    None,
    vec![(200, json_answer::<Spoke>(&mut generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/people",
    "roomPeople",
    "People",
    "Of those asked, the people who have stood as a sender in a room.",
    vec![path_parameter("roomId"), parameter("ids", "string", true)],
    None,
    vec![(200, json_answer::<Page<Person>>(&mut generator))],
    vec!["unauthorized", "bad-request", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/owner-spoke",
    "ownerSpoke",
    "People",
    "Whether the person is the owner, and whether the owner spoke in the span.",
    vec![
      path_parameter("roomId"),
      parameter("person", "integer", true),
      parameter("before", "integer", true),
      parameter("windowMs", "integer", true)
    ],
    None,
    vec![(200, json_answer::<OwnerSpoke>(&mut generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/read-marks",
    "readMarks",
    "Read marks",
    "How many of a room's messages an agent has marked.",
    vec![path_parameter("roomId"), parameter("agentName", "string", true)],
    None,
    vec![(200, json_answer::<ReadMarkCount>(&mut generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    "POST",
    "/rooms/{roomId}/read-marks",
    "keepMarks",
    "Read marks",
    "The room's messages marked as read into an agent's book.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(generator.subschema_for::<KeepMarks>()),
    vec![(204, empty_answer())],
    vec!["unauthorized", "bad-request", "private-room", "upstream-failed", "failed"]
  );
  add!(
    "DELETE",
    "/rooms/{roomId}/read-marks",
    "forgetMarks",
    "Read marks",
    "Every mark of an agent's book let go, off one room.",
    vec![
      path_parameter("roomId"),
      parameter("agentName", "string", true),
      parameter("account", "integer", false)
    ],
    None,
    vec![(200, json_answer::<Forgotten>(&mut generator))],
    vec!["unauthorized", "private-room", "upstream-failed", "failed"]
  );
  add!(
    "POST",
    "/read-mark-counts",
    "readMarkCounts",
    "Read marks",
    "Every room holding messages past an agent's marks, each with how many.",
    vec![],
    Some(generator.subschema_for::<ReadMarkCounts>()),
    vec![(200, json_answer::<Page<RoomReadCount>>(&mut generator))],
    vec!["unauthorized", "bad-request", "failed"]
  );
  add!(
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
    vec![(200, json_answer::<Page<Notice>>(&mut generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    "POST",
    "/rooms/{roomId}/notices",
    "notice",
    "Notices",
    "A notice queued for the room's voice.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(generator.subschema_for::<Value>()),
    vec![(201, json_answer::<Created>(&mut generator))],
    vec!["unauthorized", "bad-request", "private-room", "upstream-failed", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/send-verbs",
    "sendVerbs",
    "Sends",
    "The verbs of the road a send naming `via` goes out on in the room; one provider's own are its `can` on `GET /providers`.",
    vec![path_parameter("roomId"), parameter("via", "string", false)],
    None,
    vec![(200, json_answer::<SendVerbs>(&mut generator))],
    vec!["unauthorized", "conflict", "failed"]
  );
  add!(
    "GET",
    "/people",
    "people",
    "People",
    "Each person asked with the name they last went by.",
    vec![parameter("ids", "string", true)],
    None,
    vec![(200, json_answer::<Page<Person>>(&mut generator))],
    vec!["unauthorized", "bad-request", "failed"]
  );
  add!(
    "POST",
    "/promise-readings",
    "promiseReading",
    "Readings",
    "Whether a text waits for something to happen first.",
    vec![],
    Some(generator.subschema_for::<PromiseAsk>()),
    vec![(200, json_answer::<PromiseReading>(&mut generator))],
    vec!["unauthorized", "bad-request"]
  );
  add!(
    "POST",
    "/instructions",
    "queueInstruction",
    "Instructions",
    "An instruction queued for an agent's session in a room.",
    vec![],
    Some(generator.subschema_for::<InstructionRequest>()),
    vec![(201, json_answer::<Created>(&mut generator))],
    vec!["unauthorized", "bad-request", "private-room-missing", "upstream-failed", "failed"]
  );
  add!(
    "GET",
    "/instructions/{instructionId}",
    "instruction",
    "Instructions",
    "How far the instruction named has gone.",
    vec![path_parameter("instructionId")],
    None,
    vec![(200, json_answer::<Instruction>(&mut generator))],
    vec!["unauthorized", "not-found", "failed"]
  );
  add!(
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
    "GET",
    "/rooms/{roomId}/audience",
    "roomAudience",
    "Rooms",
    "Whether everyone in a room stands in the company of a supervisor's owner: its audience for that supervisor.",
    vec![path_parameter("roomId"), parameter("agent", "string", true)],
    None,
    vec![(200, json_answer::<RoomAudience>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/accounts",
    "roomAccounts",
    "Rooms",
    "A room's members by account in the console; a private room's own account alone.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<RoomAccounts>(&mut generator))],
    vec!["unauthorized", "not-found", "upstream-failed", "failed"]
  );
  add!(
    "PUT",
    "/rooms/{roomId}/accounts/{account}",
    "letIn",
    "Rooms",
    "An account let into a room by another, with a line saying so; the member as it stands where it already is one.",
    vec![path_parameter("roomId"), path_parameter("account")],
    Some(generator.subschema_for::<LetIn>()),
    vec![(200, json_answer::<RoomAccount>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "private-room", "upstream-failed", "failed"]
  );
  add!(
    "POST",
    "/rooms/{roomId}/accounts",
    "letInSeveral",
    "Rooms",
    "Several accounts let into a room by another, with one line naming those it let in; a member already one stands as it is.",
    vec![path_parameter("roomId")],
    Some(generator.subschema_for::<LetInSeveral>()),
    vec![(200, json_answer::<LetInAccounts>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "private-room", "upstream-failed", "failed"]
  );
  add!(
    "POST",
    "/rooms/{roomId}/unit-accounts",
    "letInUnit",
    "Rooms",
    "An organisation unit's people who have not left, as the web unit answers them at that moment, let into a room by another, with one line naming the unit; the room keeps no link to the unit.",
    vec![path_parameter("roomId")],
    Some(generator.subschema_for::<LetInUnit>()),
    vec![(200, json_answer::<LetInUnitAccounts>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "private-room", "upstream-failed", "failed"]
  );
  add!(
    "DELETE",
    "/rooms/{roomId}/accounts/{account}",
    "takeOut",
    "Rooms",
    "A member taken out of a room, or leaving it where by is itself, with a line saying so.",
    vec![path_parameter("roomId"), path_parameter("account"), parameter("by", "integer", true)],
    None,
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "private-room",
      "federation-denied",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    "GET",
    "/rooms/{roomId}/accounts/{account}/entry",
    "roomEntry",
    "Rooms",
    "Whether the web unit's entry check lets one account let another into the room or take it out, relayed as it answers; nothing written.",
    vec![
      path_parameter("roomId"),
      path_parameter("account"),
      parameter("by", "string", true),
      json!({
        "name": "act",
        "in": "query",
        "required": true,
        "schema": { "type": "string", "enum": ["let-in", "take-out"] }
      })
    ],
    None,
    vec![(200, json_answer::<RoomEntry>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "upstream-failed", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/accounts/{account}/grants",
    "roomMemberGrants",
    "Rooms",
    "One member's rights over the room's people, and whether the asking account may write them.",
    vec![path_parameter("roomId"), path_parameter("account"), parameter("by", "string", true)],
    None,
    vec![(200, json_answer::<RoomMemberGrants>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "upstream-failed", "failed"]
  );
  add!(
    "PUT",
    "/rooms/{roomId}/accounts/{account}/grants",
    "grantMemberRight",
    "Rooms",
    "One of a member's rights granted by a manager who governs the room, the rights as they now stand.",
    vec![path_parameter("roomId"), path_parameter("account")],
    Some(generator.subschema_for::<GrantMemberRight>()),
    vec![(200, json_answer::<MemberGrants>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "private-room",
      "not-room-leader",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    "DELETE",
    "/rooms/{roomId}/accounts/{account}/grants",
    "revokeMemberRight",
    "Rooms",
    "One of a member's rights taken back by a manager who governs the room.",
    vec![
      path_parameter("roomId"),
      path_parameter("account"),
      parameter("by", "string", true),
      json!({
        "name": "right",
        "in": "query",
        "required": true,
        "schema": { "type": "string", "enum": ["let-in", "take-out"] }
      })
    ],
    None,
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "private-room",
      "not-room-leader",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    "GET",
    "/rooms/{roomId}/accounts/{account}/mutes",
    "roomAccountMute",
    "Rooms",
    "Whether an account the console let in is muted in the room, its words waking no agent there, and whether the asking account may write mutes there.",
    vec![path_parameter("roomId"), path_parameter("account"), parameter("by", "string", true)],
    None,
    vec![(200, json_answer::<RoomMemberMute>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "upstream-failed", "failed"]
  );
  add!(
    "PUT",
    "/rooms/{roomId}/accounts/{account}/mutes",
    "muteRoomAccount",
    "Rooms",
    "An account the console let in muted in the room by an account that governs it, the mute as it now stands; the owner is muted nowhere.",
    vec![path_parameter("roomId"), path_parameter("account")],
    Some(generator.subschema_for::<MuteMember>()),
    vec![(200, json_answer::<MemberMute>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "private-room",
      "owner-not-muted",
      "not-room-leader",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    "DELETE",
    "/rooms/{roomId}/accounts/{account}/mutes",
    "unmuteRoomAccount",
    "Rooms",
    "The mute of an account the console let in in the room lifted by an account that governs it, the mute as it now stands.",
    vec![path_parameter("roomId"), path_parameter("account"), parameter("by", "string", true)],
    None,
    vec![(200, json_answer::<MemberMute>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "private-room",
      "owner-not-muted",
      "not-room-leader",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    "GET",
    "/rooms/{roomId}/members/{person}/mutes",
    "roomPersonMute",
    "Rooms",
    "Whether a person the room's chat service lists is muted in the room, its words waking no agent there, and whether the asking account may write mutes there.",
    vec![path_parameter("roomId"), path_parameter("person"), parameter("by", "string", true)],
    None,
    vec![(200, json_answer::<RoomMemberMute>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "upstream-failed", "failed"]
  );
  add!(
    "PUT",
    "/rooms/{roomId}/members/{person}/mutes",
    "muteRoomPerson",
    "Rooms",
    "A person the room's chat service lists muted in the room by an account that governs it, the mute as it now stands; the owner is muted nowhere.",
    vec![path_parameter("roomId"), path_parameter("person")],
    Some(generator.subschema_for::<MuteMember>()),
    vec![(200, json_answer::<MemberMute>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "private-room",
      "owner-not-muted",
      "not-room-leader",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    "DELETE",
    "/rooms/{roomId}/members/{person}/mutes",
    "unmuteRoomPerson",
    "Rooms",
    "The mute of a person the room's chat service lists in the room lifted by an account that governs it, the mute as it now stands.",
    vec![path_parameter("roomId"), path_parameter("person"), parameter("by", "string", true)],
    None,
    vec![(200, json_answer::<MemberMute>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "private-room",
      "owner-not-muted",
      "not-room-leader",
      "upstream-failed",
      "failed"
    ]
  );
  add_optional_body!(
    "PUT",
    "/accounts/{account}/identity",
    "accountIdentity",
    "Rooms",
    "An account's record identity, made where it does not stand and the same one ever after; a name given is the one it goes by from then, as a name its words carry is.",
    vec![path_parameter("account")],
    generator.subschema_for::<AccountNaming>(),
    vec![(200, json_answer::<AccountIdentity>(&mut generator))],
    vec!["unauthorized", "bad-request", "failed"]
  );
  add!(
    "GET",
    "/accounts/{account}/rooms",
    "accountMemberships",
    "Rooms",
    "The rooms an account is a member of in the console now, its private rooms among them.",
    vec![path_parameter("account")],
    None,
    vec![(200, json_answer::<AccountMemberships>(&mut generator))],
    vec!["unauthorized", "bad-request", "upstream-failed", "failed"]
  );
  add!(
    "GET",
    "/accounts/{account}/linked-rooms",
    "accountLinkedRooms",
    "Rooms",
    "The rooms an account's linked messenger identities reach: each room a sender the web unit links to the account has a message in, and each such sender's one-to-one the receiver holds, another account's private room and a sealed room left out; with those senders.",
    vec![path_parameter("account")],
    None,
    vec![(200, json_answer::<AccountLinkedRooms>(&mut generator))],
    vec!["unauthorized", "bad-request", "upstream-failed", "failed"]
  );
  add!(
    "GET",
    "/accounts/{account}/voices",
    "accountVoices",
    "Rooms",
    "The voices saved for an account: those claimed in its live talks and the print under its own number, each with its person's name, the speech it holds and when the person consented.",
    vec![path_parameter("account")],
    None,
    vec![(200, json_answer::<AccountVoices>(&mut generator))],
    vec!["unauthorized", "bad-request", "upstream-failed", "failed"]
  );
  add!(
    "DELETE",
    "/accounts/{account}/voices/{key}",
    "deleteAccountVoice",
    "Rooms",
    "A saved voice of the account deleted: its print at the voice engine, its link in each agent's brain and its record.",
    vec![path_parameter("account"), name_parameter("key")],
    None,
    vec![(204, empty_answer())],
    vec!["unauthorized", "bad-request", "not-found", "upstream-failed", "failed"]
  );
  add!(
    "GET",
    "/accounts/{account}/removal",
    "accountRemoval",
    "Rooms",
    "What an account's removal would take now, by kind, every kind named; nothing written. A platform administrator's alone, under the console's token, or a key holding removals, with an Owner-Key the relation store names a platform administrator.",
    vec![path_parameter("account")],
    None,
    vec![(200, json_answer::<RemovalCounts>(&mut generator))],
    vec!["unauthorized", "forbidden", "bad-request", "upstream-failed", "failed"]
  );
  add!(
    "DELETE",
    "/accounts/{account}",
    "removeAccount",
    "Rooms",
    "An account removed for good: each of its private rooms removed whole, its memberships of every other room and its record identity taken; what it took, by kind. A platform administrator's alone, under the console's token, or a key holding removals, with an Owner-Key the relation store names a platform administrator.",
    vec![path_parameter("account")],
    None,
    vec![(200, json_answer::<RemovalTaken>(&mut generator))],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "seeded-room",
      "infrastructure",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    "GET",
    "/org-units/{unit}/removal",
    "orgUnitRemoval",
    "Rooms",
    "What an organisation unit's removal would take: nothing, since the receiver keys nothing by one. A platform administrator's alone, under the console's token, or a key holding removals, with an Owner-Key the relation store names a platform administrator.",
    vec![path_parameter("unit"), parameter("company", "integer", false)],
    None,
    vec![(200, json_answer::<RemovalCounts>(&mut generator))],
    vec!["unauthorized", "forbidden", "bad-request", "upstream-failed"]
  );
  add!(
    "DELETE",
    "/org-units/{unit}",
    "removeOrgUnit",
    "Rooms",
    "An organisation unit's removal: nothing taken, since the receiver keys nothing by one. A platform administrator's alone, under the console's token, or a key holding removals, with an Owner-Key the relation store names a platform administrator.",
    vec![path_parameter("unit"), parameter("company", "integer", false)],
    None,
    vec![(200, json_answer::<RemovalTaken>(&mut generator))],
    vec!["unauthorized", "forbidden", "bad-request", "upstream-failed"]
  );
  add!(
    "PUT",
    "/accounts/{account}/presence",
    "accountPresence",
    "Rooms",
    "An account's presence as the console tells it, one source among the account's; told on the event stream in each room the account stands in, and never kept.",
    vec![path_parameter("account")],
    Some(generator.subschema_for::<AccountPresence>()),
    vec![(204, empty_answer())],
    vec!["unauthorized", "bad-request", "failed"]
  );
  add!(
    "POST",
    "/rooms/{roomId}/typing",
    "accountTyping",
    "Rooms",
    "An account writing in a room in the console, or no longer: told on the event stream and handed to the room's chat services as a typing send in the writer's own voice, never kept.",
    vec![path_parameter("roomId")],
    Some(generator.subschema_for::<AccountTyping>()),
    vec![(204, empty_answer())],
    vec!["unauthorized", "bad-request", "not-found", "private-room", "upstream-failed", "failed"]
  );
  add!(
    "POST",
    "/rooms/{roomId}/words",
    "accountWords",
    "Sends",
    "Words an account said in a room in the console, kept under the owner's sender for the owner's account and under the account's record identity for any other.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(generator.subschema_for::<AccountWords>()),
    vec![(201, json_answer::<Created>(&mut generator))],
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
    "POST",
    "/rooms/{roomId}/word-files",
    "accountWordFiles",
    "Sends",
    "Files an account sent into a room in the console, as a form: the owner's files form with account and name in place of chatId.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(generator.subschema_for::<Value>()),
    vec![(200, json_answer::<Value>(&mut generator))],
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
    "POST",
    "/rooms/{roomId}/live-talks",
    "openLiveTalk",
    "Sends",
    "A live voice talk held open in a supervisor's own room or the speaker's private room, its body account, name and since, answered with the talk's name.",
    vec![path_parameter("roomId")],
    Some(generator.subschema_for::<Value>()),
    vec![(200, json_answer::<Value>(&mut generator))],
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
    "DELETE",
    "/rooms/{roomId}/live-talks",
    "closeLiveTalk",
    "Sends",
    "The account's live talk switched on at since let go, its body account and since.",
    vec![path_parameter("roomId")],
    Some(generator.subschema_for::<Value>()),
    vec![(200, json_answer::<Value>(&mut generator))],
    vec!["unauthorized", "forbidden", "bad-request", "private-room", "upstream-failed", "failed"]
  );
  add!(
    "POST",
    "/rooms/{roomId}/live-parts",
    "livePart",
    "Sends",
    "One part of a live talk, as a form of talk, part (the hearing stream's part event as JSON), passing, cut and the part's sound, kept and handed to the room's agents and answered with messageId.",
    vec![path_parameter("roomId")],
    Some(generator.subschema_for::<Value>()),
    vec![(200, json_answer::<Value>(&mut generator))],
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
    "PUT",
    "/rooms/{roomId}/live-parts/{messageId}/claim",
    "claimLiveVoice",
    "Sends",
    "The voice that spoke a live talk's part saved as its speaker's, asked by the part's supervisor in its own round, its body asker and name.",
    vec![path_parameter("roomId"), path_parameter("messageId")],
    Some(generator.subschema_for::<Value>()),
    vec![(200, json_answer::<Value>(&mut generator))],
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
    "PUT",
    "/room-holders/{holderName}",
    "declareHolder",
    "Rooms",
    "A unit declared a holder of rows naming a room.",
    vec![name_parameter("holderName")],
    Some(generator.subschema_for::<RoomHolder>()),
    vec![(204, empty_answer())],
    vec!["unauthorized", "bad-request", "failed"]
  );
  add!(
    "POST",
    "/sends",
    "send",
    "Sends",
    "A send carried as its asker in its own round, or handed to the room's supervisor, answered with its lines or its refusal.",
    vec![],
    Some(generator.subschema_for::<SendRequest>()),
    vec![(200, json_answer::<SendAnswer>(&mut generator))],
    vec!["unauthorized", "bad-request", "failed"]
  );
  add!(
    "GET",
    "/rooms/{roomId}/pins",
    "pins",
    "Messages",
    "A room's pinned messages, newest pin first.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<Pins>(&mut generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    "PUT",
    "/rooms/{roomId}/messages/{messageId}/reactions/mine",
    "reactAsMe",
    "Messages",
    "The signed-in person's reaction put on a message.",
    vec![
      path_parameter("roomId"),
      path_parameter("messageId"),
      parameter("account", "integer", false)
    ],
    Some(generator.subschema_for::<Reacting>()),
    vec![(200, json_answer::<Message>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "no-caller",
      "message-unknown",
      "message-deleted",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    "DELETE",
    "/rooms/{roomId}/messages/{messageId}/reactions/mine",
    "unreactAsMe",
    "Messages",
    "The signed-in person's reaction taken off a message.",
    vec![
      path_parameter("roomId"),
      path_parameter("messageId"),
      parameter("account", "integer", false)
    ],
    None,
    vec![(200, json_answer::<Message>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "no-caller",
      "message-unknown",
      "message-deleted",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    "PUT",
    "/rooms/{roomId}/messages/{messageId}/pin",
    "pinAsMe",
    "Messages",
    "A message pinned or unpinned by the signed-in person.",
    vec![
      path_parameter("roomId"),
      path_parameter("messageId"),
      parameter("account", "integer", false)
    ],
    Some(generator.subschema_for::<Pinning>()),
    vec![(200, json_answer::<Message>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "no-caller",
      "message-unknown",
      "message-deleted",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    "PATCH",
    "/rooms/{roomId}/messages/{messageId}",
    "editAsMe",
    "Messages",
    "The signed-in person's own message edited.",
    vec![
      path_parameter("roomId"),
      path_parameter("messageId"),
      parameter("account", "integer", false)
    ],
    Some(generator.subschema_for::<Editing>()),
    vec![(200, json_answer::<Message>(&mut generator))],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "no-caller",
      "message-unknown",
      "message-deleted",
      "message-forbidden",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    "PUT",
    "/rooms/{roomId}/messages/{messageId}/speaker",
    "changeSpeaker",
    "Messages",
    "A line under an agent's own number in the room filed as that agent's, on the record alone.",
    vec![path_parameter("roomId"), path_parameter("messageId")],
    Some(generator.subschema_for::<ChangeSpeaker>()),
    vec![(200, json_answer::<Message>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "message-unknown",
      "message-not-agents",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    "DELETE",
    "/rooms/{roomId}/messages/{messageId}",
    "deleteAsMe",
    "Messages",
    "The signed-in person's own message deleted, or any by one who governs the room, never in another account's private room.",
    vec![
      path_parameter("roomId"),
      path_parameter("messageId"),
      parameter("account", "integer", false)
    ],
    None,
    vec![(200, json_answer::<Message>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "no-caller",
      "message-unknown",
      "message-deleted",
      "message-forbidden",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    "POST",
    "/rooms/{roomId}/messages/{messageId}/resends",
    "resendAsMe",
    "Messages",
    "The signed-in person's own message sent again to each messenger its send is held for.",
    vec![
      path_parameter("roomId"),
      path_parameter("messageId"),
      parameter("account", "integer", false)
    ],
    None,
    vec![(200, json_answer::<Message>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "no-caller",
      "message-unknown",
      "message-deleted",
      "message-forbidden",
      "room-archived",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    "GET",
    "/stickers",
    "stickers",
    "Messages",
    "The stickers the record keeps, each by its emoji.",
    vec![],
    None,
    vec![(200, json_answer::<Stickers>(&mut generator))],
    vec!["unauthorized"]
  );
  add!(
    "POST",
    "/rooms/{roomId}/stickers",
    "stickerAsMe",
    "Messages",
    "A sticker of the record's set sent as the signed-in person.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(generator.subschema_for::<StickerSend>()),
    vec![(201, json_answer::<Message>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "no-caller",
      "unknown-sticker",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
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
    Some(generator.subschema_for::<Forward>()),
    vec![(201, json_answer::<Value>(&mut generator))],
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
    "POST",
    "/talks",
    "talk",
    "Talks",
    "A talk the owner has with the default answerer about a topic it names.",
    vec![],
    Some(generator.subschema_for::<Talk>()),
    vec![(200, json_answer::<TalkAnswer>(&mut generator))],
    vec!["unauthorized", "bad-request", "conflict", "not-ready", "failed"]
  );
  add!(
    "POST",
    "/handoffs/{sessionId}",
    "handOff",
    "Handoffs",
    "A standing session, named as the agency names it, asked for its handoff file ahead of a fresh session, kept for that session's first round.",
    vec![name_parameter("sessionId")],
    Some(generator.subschema_for::<HandoffAsked>()),
    vec![(200, json_answer::<HandoffWritten>(&mut generator)), (204, empty_answer())],
    vec!["unauthorized", "bad-request", "upstream-failed", "stopping"]
  );
  add!(
    "POST",
    "/handovers/{agentName}",
    "handOver",
    "Handovers",
    "An agent's one session asked to hand over at its next round: it writes its handoff note and a fresh session opens on it.",
    vec![name_parameter("agentName")],
    Some(generator.subschema_for::<HandoverAsked>()),
    vec![(202, json_answer::<HandoverPending>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "conflict", "upstream-failed"]
  );
  add!(
    "POST",
    "/lines/{agentName}",
    "keepLine",
    "Kept lines",
    "A fixed line another unit composes kept in the agent's owner's private room, in its record alone and sent to no chat service.",
    vec![name_parameter("agentName")],
    Some(generator.subschema_for::<KeptLineAsked>()),
    vec![(201, json_answer::<KeptLine>(&mut generator))],
    vec!["unauthorized", "bad-request", "conflict", "private-room-missing", "upstream-failed"]
  );
  add!(
    "GET",
    "/voice-briefing",
    "voiceBriefing",
    "Voice briefing",
    "The voice briefing's two switches as they stand.",
    vec![],
    None,
    vec![(200, json_answer::<VoiceBriefing>(&mut generator))],
    vec!["unauthorized"]
  );
  add!(
    "PUT",
    "/voice-briefing",
    "switchVoiceBriefing",
    "Voice briefing",
    "One of the voice briefing's switches moved; moving the whole briefing is told to the owner, and setting it off stops every briefing the voice engine holds.",
    vec![],
    Some(generator.subschema_for::<VoiceBriefingSwitch>()),
    vec![(200, json_answer::<VoiceBriefing>(&mut generator))],
    vec!["unauthorized", "one-switch", "upstream-failed"]
  );
  add!(
    "GET",
    "/notice-switches",
    "noticeSwitches",
    "Notices",
    "The two notice switches of the account named as Owner-Key, the restart's and the rest's, kept on its private chat, as they stand.",
    vec![],
    None,
    vec![(200, json_answer::<NoticeSwitches>(&mut generator))],
    vec!["unauthorized", "private-room-missing"]
  );
  add!(
    "PUT",
    "/notice-switches/{kind}",
    "switchNotice",
    "Notices",
    "One of the notice switches of the account named as Owner-Key moved, answered with both as they now stand.",
    vec![name_parameter("kind")],
    Some(generator.subschema_for::<NoticeSwitch>()),
    vec![(200, json_answer::<NoticeSwitches>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "private-room-missing", "failed"]
  );
  add!(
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
    vec![(200, json_answer::<LineReading>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "voiceless",
      "unreachable",
      "private-room",
      "upstream-failed"
    ]
  );
  add!(
    "POST",
    "/events",
    "publishEvent",
    "Events",
    "An event a process beside the receiver publishes.",
    vec![],
    Some(generator.subschema_for::<PublishedEvent>()),
    vec![(204, empty_answer())],
    vec!["unauthorized", "bad-request", "not-found"]
  );
  add!(
    "GET",
    "/events",
    "events",
    "Events",
    "The receiver's one stream, as server-sent events.",
    vec![
      parameter("after", "string", false),
      parameter("run", "string", false),
      parameter("kinds", "string", false),
      parameter("roomId", "integer", false)
    ],
    None,
    vec![(200, Some(json!({ "text/event-stream": { "schema": { "type": "string" } } })))],
    vec!["unauthorized"]
  );
  add!(
    "GET",
    "/live",
    "live",
    "Events",
    "The picture of what the process runs, asked for once.",
    vec![],
    None,
    vec![(200, json_answer::<Live>(&mut generator))],
    vec!["unauthorized"]
  );
  add!(
    "POST",
    "/hooks/{point}",
    "hook",
    "Hooks",
    "A hook the agency calls at a point of its work.",
    vec![name_parameter("point")],
    Some(generator.subschema_for::<Value>()),
    vec![(200, json_answer::<HookAnswer>(&mut generator))],
    vec!["unauthorized", "bad-request", "failed"]
  );
  add!(
    "GET",
    "/federation/v1/server",
    "federationServer",
    "Federation",
    "This server's key document, for another server of a federated room.",
    vec![],
    None,
    vec![(200, json_answer::<Value>(&mut generator))],
    vec!["federation-off", "failed"]
  );
  add!(
    "PUT",
    "/federation/v1/events",
    "federationEvents",
    "Federation",
    "Events of federated rooms another server sends, signed by its key.",
    vec![],
    Some(generator.subschema_for::<Value>()),
    vec![(200, json_answer::<Value>(&mut generator))],
    vec![
      "federation-off",
      "federation-unsigned",
      "federation-rate",
      "bad-request",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    "POST",
    "/federation/v1/rooms/{room}/missing",
    "federationMissing",
    "Federation",
    "The events of a room not among or before those another server has.",
    vec![name_parameter("room")],
    Some(generator.subschema_for::<Value>()),
    vec![(200, json_answer::<Value>(&mut generator))],
    vec![
      "federation-off",
      "federation-unsigned",
      "federation-rate",
      "bad-request",
      "federation-unknown",
      "federation-not-member",
      "failed"
    ]
  );
  add!(
    "POST",
    "/federation/v1/rooms/{room}/join",
    "federationJoin",
    "Federation",
    "Where a join on an invite follows, or the join taken in and the room's events.",
    vec![name_parameter("room")],
    Some(generator.subschema_for::<Value>()),
    vec![(200, json_answer::<Value>(&mut generator))],
    vec![
      "federation-off",
      "federation-unsigned",
      "federation-rate",
      "bad-request",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    "GET",
    "/federation/v1/media/{hash}",
    "federationMedia",
    "Federation",
    "An encrypted file of a room the asking server is in.",
    vec![name_parameter("hash")],
    None,
    vec![(200, bytes_answer())],
    vec![
      "federation-off",
      "federation-unsigned",
      "federation-rate",
      "federation-unknown",
      "failed"
    ]
  );
  add!(
    "POST",
    "/federation/rooms",
    "makeFederatedRoom",
    "Federation",
    "A room shared with other servers made, the account its owner.",
    vec![],
    Some(generator.subschema_for::<Value>()),
    vec![(201, json_answer::<Value>(&mut generator))],
    vec!["unauthorized", "forbidden", "bad-request", "federation-off", "failed"]
  );
  add!(
    "POST",
    "/federation/joins",
    "joinFederatedRoom",
    "Federation",
    "An account brought into the room an invite code names.",
    vec![],
    Some(generator.subschema_for::<Value>()),
    vec![(201, json_answer::<Value>(&mut generator))],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "federation-off",
      "federation-unreached",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    "POST",
    "/rooms/{roomId}/federation/invites",
    "inviteToFederatedRoom",
    "Federation",
    "An invite code for a federated room, by an account that may invite.",
    vec![path_parameter("roomId")],
    Some(generator.subschema_for::<Value>()),
    vec![(201, json_answer::<Value>(&mut generator))],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "federation-off",
      "private-room",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    "GET",
    "/rooms/{roomId}/federation",
    "getFederatedRoom",
    "Federation",
    "A federated room's owner, admins, members, settings and succession.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<Value>(&mut generator))],
    vec!["unauthorized", "forbidden", "federation-unknown", "failed"]
  );
  add!(
    "PUT",
    "/rooms/{roomId}/federation/settings",
    "setFederatedSettings",
    "Federation",
    "A federated room's settings changed.",
    vec![path_parameter("roomId")],
    Some(generator.subschema_for::<Value>()),
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "private-room",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    "PUT",
    "/rooms/{roomId}/federation/admins/{user}",
    "appointFederatedAdmin",
    "Federation",
    "A member appointed an admin by the owner.",
    vec![path_parameter("roomId"), name_parameter("user")],
    Some(generator.subschema_for::<Value>()),
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "private-room",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    "DELETE",
    "/rooms/{roomId}/federation/admins/{user}",
    "dismissFederatedAdmin",
    "Federation",
    "An admin dismissed by the owner.",
    vec![path_parameter("roomId"), name_parameter("user")],
    None,
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "private-room",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    "PUT",
    "/rooms/{roomId}/federation/grants/{user}",
    "setFederatedGrants",
    "Federation",
    "The permissions a member holds from now on.",
    vec![path_parameter("roomId"), name_parameter("user")],
    Some(generator.subschema_for::<Value>()),
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "private-room",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    "POST",
    "/rooms/{roomId}/federation/kicks",
    "kickFederatedMember",
    "Federation",
    "A member put out of a federated room.",
    vec![path_parameter("roomId")],
    Some(generator.subschema_for::<Value>()),
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "private-room",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    "POST",
    "/rooms/{roomId}/federation/leave",
    "leaveFederatedRoom",
    "Federation",
    "An account's own leaving.",
    vec![path_parameter("roomId")],
    Some(generator.subschema_for::<Value>()),
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "private-room",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    "DELETE",
    "/rooms/{roomId}/federation/invites/{tokenId}",
    "revokeFederatedInvite",
    "Federation",
    "An invite code taken back.",
    vec![path_parameter("roomId"), name_parameter("tokenId")],
    None,
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "private-room",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    "POST",
    "/rooms/{roomId}/federation/ownership",
    "transferFederatedRoom",
    "Federation",
    "The ownership offered to a member.",
    vec![path_parameter("roomId")],
    Some(generator.subschema_for::<Value>()),
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "private-room",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    "POST",
    "/rooms/{roomId}/federation/ownership/accept",
    "acceptFederatedRoom",
    "Federation",
    "The offered ownership taken up.",
    vec![path_parameter("roomId")],
    Some(generator.subschema_for::<Value>()),
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "private-room",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    "POST",
    "/rooms/{roomId}/federation/votes",
    "voteFederatedOwner",
    "Federation",
    "A voter's candidate in an open succession.",
    vec![path_parameter("roomId")],
    Some(generator.subschema_for::<Value>()),
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "private-room",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    "DELETE",
    "/rooms/{roomId}",
    "removeRoom",
    "Rooms",
    "A room's registration removed, or with dryRun what the removal would do, by the administrator in a room he governs and never in another account's private room, or with holder by the unit that holds it, naming no account.",
    vec![
      path_parameter("roomId"),
      parameter("by", "string", false),
      parameter("dryRun", "boolean", false),
      parameter("holder", "string", false)
    ],
    None,
    vec![(200, json_answer::<Value>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "private-room",
      "not-administrator",
      "not-room-leader",
      "seeded-room",
      "infrastructure",
      "held-room",
      "not-found",
      "upstream-failed",
      "not-ready",
      "failed"
    ]
  );
  add!(
    "GET",
    "/rounds/openings",
    "roundOpenings",
    "Rounds",
    "For a room and the rounds named, what each settled.",
    vec![parameter("room", "integer", true), parameter("rounds", "string", false)],
    None,
    vec![(200, json_answer::<Page<RoundOpening>>(&mut generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    "GET",
    "/rounds/openings/{instructionId}",
    "roundOpening",
    "Rounds",
    "One quiet instruction's whole text.",
    vec![path_parameter("instructionId"), parameter("room", "integer", true)],
    None,
    vec![(200, json_answer::<OpeningText>(&mut generator))],
    vec!["unauthorized", "not-found", "failed"]
  );
  add!(
    "GET",
    "/rounds/pipeline",
    "roundPipeline",
    "Rounds",
    "For a room and the rounds named, or its newest rounds where none is named, every row each round's log wrote.",
    vec![
      parameter("room", "integer", true),
      parameter("rounds", "string", false),
      parameter("limit", "integer", false),
    ],
    None,
    vec![(200, json_answer::<Page<RoundPipeline>>(&mut generator))],
    vec!["unauthorized", "bad-request", "failed"]
  );
  add!(
    "POST",
    "/supervisors",
    "addSupervisor",
    "Supervisors",
    "A supervisor added with a room of the console's own.",
    vec![],
    Some(generator.subschema_for::<SupervisorRequest>()),
    vec![(201, json_answer::<SupervisorAdded>(&mut generator))],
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
    "POST",
    "/supervisors/{supervisorName}/resets",
    "resetSupervisor",
    "Supervisors",
    "A supervisor started afresh, handed the rooms that name it alone and beside another.",
    vec![name_parameter("supervisorName")],
    Some(generator.subschema_for::<SupervisorReset>()),
    vec![(200, json_answer::<Value>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "upstream-failed"]
  );
  add!(
    "GET",
    "/supervisors/{supervisorName}/rooms",
    "supervisorRooms",
    "Supervisors",
    "The rooms a supervisor answers: those that name it and, for the default answerer, those naming none.",
    vec![name_parameter("supervisorName")],
    None,
    vec![(200, json_answer::<Page<SupervisorRoom>>(&mut generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    "GET",
    "/supervisors/{supervisorName}/watches",
    "answerWatches",
    "Supervisors",
    "A supervisor's standing answer watches, those of one room where one is named, oldest first.",
    vec![name_parameter("supervisorName"), parameter("chat", "integer", false)],
    None,
    vec![(200, json_answer::<Page<AnswerWatch>>(&mut generator))],
    vec!["unauthorized", "bad-request", "failed"]
  );
  add!(
    "POST",
    "/supervisors/{supervisorName}/watches",
    "openAnswerWatch",
    "Supervisors",
    "An answer watch opened on a person in a room the receiver holds.",
    vec![name_parameter("supervisorName")],
    Some(generator.subschema_for::<AnswerWatchRequest>()),
    vec![(201, json_answer::<AnswerWatch>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "failed"]
  );
  add!(
    "DELETE",
    "/supervisors/{supervisorName}/watches/{watchId}",
    "closeAnswerWatch",
    "Supervisors",
    "One of a supervisor's answer watches closed.",
    vec![name_parameter("supervisorName"), path_parameter("watchId")],
    None,
    vec![(200, json_answer::<AnswerWatchClosed>(&mut generator))],
    vec!["unauthorized", "not-found", "failed"]
  );
  add!(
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
    vec![(200, json_answer::<Page<Message>>(&mut generator))],
    vec!["unauthorized", "not-a-group", "not-a-member", "not-found", "failed"]
  );
  add!(
    "GET",
    "/acting-account",
    "actingAccount",
    "Supervisors",
    "The account the agent verbs of an agent act as: the named agent's own owner account alone, a call naming none refused no-agent; and whether the relation store names that account a platform administrator.",
    vec![parameter("supervisor", "string", false)],
    None,
    vec![(200, json_answer::<ActingAccount>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "conflict", "upstream-failed", "failed"]
  );
  add!(
    "GET",
    "/acting-ground",
    "actingGround",
    "Supervisors",
    "Whose ground the named agent stands on, as a relation subject, and the folders of that ground: a supervisor's or an agent's owner account, the organisation unit an agent is filed under, or the account the job running on a worker acts as.",
    vec![parameter("supervisor", "string", false)],
    None,
    vec![(200, json_answer::<ActingGround>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "conflict", "upstream-failed", "failed"]
  );
  add!(
    "GET",
    "/default-answerer",
    "defaultAnswerer",
    "Supervisors",
    "The supervisor that answers every room naming none.",
    vec![],
    None,
    vec![(200, json_answer::<DefaultAnswerer>(&mut generator))],
    vec!["unauthorized"]
  );
  add!(
    "PUT",
    "/default-answerer",
    "setDefaultAnswerer",
    "Supervisors",
    "The default answerer setting moved to a supervisor the agency registers.",
    vec![],
    Some(generator.subschema_for::<DefaultAnswerer>()),
    vec![(200, json_answer::<DefaultAnswerer>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "upstream-failed", "failed"]
  );
  add!(
    "PUT",
    "/rooms/{roomId}/supervisors",
    "setRoomSupervisors",
    "Rooms",
    "A room's whole list of supervisors; an empty list hands the room to the default answerer.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(generator.subschema_for::<RoomSupervisors>()),
    vec![(200, json_answer::<RoomSupervisorsSet>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "private-room", "upstream-failed", "failed"]
  );
  add!(
    "POST",
    "/rooms/{roomId}/supervisors",
    "addRoomSupervisor",
    "Rooms",
    "One more supervisor a room names, one the agency registers; the names it names already stay as they are.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(generator.subschema_for::<RoomSupervisor>()),
    vec![(200, json_answer::<RoomSupervisorsSet>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "private-room", "upstream-failed", "failed"]
  );
  add!(
    "DELETE",
    "/rooms/{roomId}/supervisors/{supervisorName}",
    "removeRoomSupervisor",
    "Rooms",
    "One supervisor a room names taken off it; the others stay as they are.",
    vec![
      path_parameter("roomId"),
      name_parameter("supervisorName"),
      parameter("account", "integer", false)
    ],
    None,
    vec![(200, json_answer::<RoomSupervisorsSet>(&mut generator))],
    vec!["unauthorized", "bad-request", "private-room", "upstream-failed", "failed"]
  );
  add!(
    "PUT",
    "/rooms/{roomId}/supervisors/{supervisorName}/answering",
    "setRoomSupervisorAnswering",
    "Rooms",
    "A supervisor standing in a room turned off there, so it answers nothing in the room, or on again.",
    vec![
      path_parameter("roomId"),
      name_parameter("supervisorName"),
      parameter("account", "integer", false)
    ],
    Some(generator.subschema_for::<Answering>()),
    vec![(200, json_answer::<AnsweringSet>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "private-room", "upstream-failed", "failed"]
  );
  add!(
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
  add!(
    "GET",
    "/room-moves",
    "listRoomMoves",
    "Rooms",
    "The rooms given another number, each move as it stands, in the order they were told.",
    vec![],
    None,
    vec![(200, json_answer::<Page<RoomMoved>>(&mut generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    "GET",
    "/room-moves/{roomId}",
    "getRoomLead",
    "Rooms",
    "Where an old number leads, and where a message of it stands there; not-found where the number leads nowhere.",
    vec![path_parameter("roomId"), parameter("messageId", "integer", false)],
    None,
    vec![(200, json_answer::<RoomLead>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "failed"]
  );
  add!(
    "DELETE",
    "/room-moves/{roomId}",
    "undoRoomMove",
    "Rooms",
    "Both rooms put back as they stood before the move, by the administrator.",
    vec![path_parameter("roomId"), parameter("by", "string", true)],
    None,
    vec![(200, json_answer::<RoomMoved>(&mut generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "private-room",
      "not-administrator",
      "at-work",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    "PUT",
    "/pinned-rooms",
    "pinRooms",
    "Rooms",
    "The pinned order set whole.",
    vec![parameter("account", "integer", false)],
    Some(generator.subschema_for::<PinRooms>()),
    vec![(200, json_answer::<PinnedRooms>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "private-room", "upstream-failed", "failed"]
  );
  add!(
    "POST",
    "/pinned-rooms",
    "pinRoom",
    "Rooms",
    "A room stood last in the pinned order.",
    vec![parameter("account", "integer", false)],
    Some(generator.subschema_for::<PinRoom>()),
    vec![(200, json_answer::<PinnedRooms>(&mut generator))],
    vec!["unauthorized", "bad-request", "not-found", "private-room", "upstream-failed", "failed"]
  );
  add!(
    "DELETE",
    "/pinned-rooms/{roomId}",
    "unpinRoom",
    "Rooms",
    "A room taken out of the pinned order.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    None,
    vec![(200, json_answer::<PinnedRooms>(&mut generator))],
    vec!["unauthorized", "bad-request", "private-room", "upstream-failed", "failed"]
  );

  let schemas: Map<String, Value> = generator.take_definitions(true);

  json!({
    "openapi": "3.1.0",
    "info": {
      "title": "bmo-receiver",
      "version": env!("CARGO_PKG_VERSION"),
      "description": DESCRIPTION,
    },
    "x-layer": "downstream",
    "x-stage": 5,
    "paths": paths,
    "components": {
      "schemas": schemas,
    },
  })
}

/// The document as `docs/openapi.json` keeps it: pretty, ending in a line break.
pub fn openapi_json() -> String {
  let mut written = serde_json::to_string_pretty(&openapi()).expect("the document is JSON");

  written.push('\n');
  written
}

/// The body `POST /promise-readings` takes.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PromiseAsk {
  pub text: String,
}

/// The body that marks a room's messages read into an agent's book.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct KeepMarks {
  pub agent_name: String,
  pub message_ids: Vec<i64>,
}

/// The body that counts the messages past an agent's marks.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReadMarkCounts {
  pub agent_name: String,
  #[serde(default)]
  pub since: Vec<RoomSince>,
}

/// One room's moment to count from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomSince {
  pub room: i64,
  /// Epoch milliseconds.
  pub since: i64,
}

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

/// What the routes are written into: the schemas they name, the error every route refuses in and the paths.
struct Document {
  generator: SchemaGenerator,
  error: Schema,
  paths: BTreeMap<String, Value>,
}

impl Document {
  fn put(&mut self, path: &str, method: &str, item: Route) {
    let operation = item.operation(&self.error);
    let entry = self.paths.entry(path.to_owned()).or_insert_with(|| json!({}));
    entry[method.to_lowercase()] = operation;
  }
}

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
    Route {
      id: $id,
      tag: $tag,
      summary: $summary,
      parameters: $params,
      body: $body,
      body_required: $required,
      answers: $answers,
      codes: $codes,
    }
  }};
}

macro_rules! add {
  ($document:ident, $method:literal, $path:literal, $id:literal, $tag:literal, $summary:literal, $params:expr, $body:expr, $answers:expr, $codes:expr) => {{
    let item = on!($method, $path, $id, $tag, $summary, {
      params: $params,
      body: $body,
      answers: $answers,
      codes: $codes
    });
    $document.put($path, $method, item);
  }};
}

// A route whose body may be left out, read then as an empty one.
macro_rules! add_optional_body {
  ($document:ident, $method:literal, $path:literal, $id:literal, $tag:literal, $summary:literal, $params:expr, $body:expr, $answers:expr, $codes:expr) => {{
    let item = on!($method, $path, $id, $tag, $summary, {
      params: $params,
      body: Some($body),
      body_required: false,
      answers: $answers,
      codes: $codes
    });
    $document.put($path, $method, item);
  }};
}

mod federation;
mod messages;
mod rooms;
mod sends;
mod supervisors;

/// Schemas of one generic share a name and are numbered as first asked for, so the pages are asked for here, in the
/// order that keeps each its number in the document.
fn name_pages(generator: &mut SchemaGenerator) {
  generator.subschema_for::<Page<Room>>();
  generator.subschema_for::<Page<RoomAnswerers>>();
  generator.subschema_for::<Page<Message>>();
  generator.subschema_for::<Page<FileEntry>>();
  generator.subschema_for::<Page<Provider>>();
  generator.subschema_for::<ListedPage<AccountRoom>>();
  generator.subschema_for::<ListedPage<AccountContact>>();
  generator.subschema_for::<Page<AccountContact>>();
  generator.subschema_for::<Page<Person>>();
  generator.subschema_for::<Page<RoomReadCount>>();
  generator.subschema_for::<Page<Notice>>();
  generator.subschema_for::<Page<RoundOpening>>();
  generator.subschema_for::<Page<SupervisorRoom>>();
  generator.subschema_for::<Page<AnswerWatch>>();
  generator.subschema_for::<Page<RoomMoved>>();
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
  name_pages(&mut generator);
  let mut document = Document {
    generator,
    error,
    paths: BTreeMap::new(),
  };

  add!(
    document,
    "GET",
    "/health",
    "health",
    "Health",
    "Whether the receiver is ready, why not where it is not, and its version.",
    vec![],
    None,
    vec![(200, json_answer::<Health>(&mut document.generator))],
    vec!["bad-request", "unauthorized", "failed"]
  );
  add!(
    document,
    "POST",
    "/events",
    "publishEvent",
    "Events",
    "An event a process beside the receiver publishes.",
    vec![],
    Some(document.generator.subschema_for::<PublishedEvent>()),
    vec![(204, empty_answer())],
    vec!["unauthorized", "bad-request", "not-found"]
  );
  add!(
    document,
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
    document,
    "GET",
    "/live",
    "live",
    "Events",
    "The picture of what the process runs, asked for once.",
    vec![],
    None,
    vec![(200, json_answer::<Live>(&mut document.generator))],
    vec!["unauthorized"]
  );
  add!(
    document,
    "POST",
    "/hooks/{point}",
    "hook",
    "Hooks",
    "A hook the agency calls at a point of its work.",
    vec![name_parameter("point")],
    Some(document.generator.subschema_for::<Value>()),
    vec![(200, json_answer::<HookAnswer>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "failed"]
  );
  rooms::add(&mut document);
  messages::add(&mut document);
  sends::add(&mut document);
  federation::add(&mut document);
  supervisors::add(&mut document);

  let schemas: Map<String, Value> = document.generator.take_definitions(true);

  json!({
    "openapi": "3.1.0",
    "info": {
      "title": "bmo-receiver",
      "version": env!("CARGO_PKG_VERSION"),
      "description": DESCRIPTION,
    },
    "x-layer": "downstream",
    "x-stage": 5,
    "paths": document.paths,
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

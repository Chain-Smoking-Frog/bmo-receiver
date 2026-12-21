//! The rooms an agent opens, reads and names its answerers for (docs/chat-mcp.md): an agent room on the
//! record alone, its supervisors added and taken off one at a time, the rooms a supervisor answers, and a
//! chat-service room added on the owner's word; and the agent's answer watches. Every call asks the running receiver for
//! the room, as the `bmo` commands doing the same asks ask it.

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use receiver_client::{AnswerWatchRequest, ReceiverClient, sent_under};
use room_calls::additions;
use room_calls::bot::Service;
use room_calls::line::{Line, NO_ROOM};
use room_calls::verbs::{self, Noun, Request};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use tool_call::{Answer, Asked, Entry, Handed, MadeSchema, Session, input_schema};

const CATALOGUE: &[&str] = &["room.tools"];
const REACHES_OUT: &[(&str, bool)] = &[("open_world", true)];
const READS: &[(&str, bool)] = &[("read_only", true)];
// What a name keeps unescaped as one segment of a path: a supervisor's own name reads as it is.
const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_');

const fn entry(
  name: &'static str,
  description: &'static str,
  input: &'static str,
  schema: MadeSchema,
  hints: &'static [(&'static str, bool)],
) -> Entry {
  Entry {
    namespace: "bmo",
    name,
    title: None,
    description,
    input,
    input_schema: schema,
    output: None,
    capabilities: CATALOGUE,
    hints,
    grant: None,
  }
}

/// Every entry the executable answers, as its manifest declares them.
pub const ENTRIES: &[Entry] = &[
  entry(
    "room_open",
    "Open an agent room on the record alone, with the supervisors that answer it.",
    "open.json",
    input_schema::<OpenInput>,
    REACHES_OUT,
  ),
  entry(
    "room_list",
    "Read the rooms a supervisor answers, each with its number and title.",
    "list.json",
    input_schema::<ListInput>,
    READS,
  ),
  entry(
    "room_supervisor_add",
    "Name one more supervisor to answer a room, leaving the others as they are.",
    "supervisor.json",
    input_schema::<SupervisorInput>,
    REACHES_OUT,
  ),
  entry(
    "room_supervisor_remove",
    "Take one supervisor off the supervisors that answer a room, leaving the others as they are.",
    "supervisor.json",
    input_schema::<SupervisorInput>,
    REACHES_OUT,
  ),
  entry(
    "answer_watch_open",
    "Wait for a person's answer in a room: their words there wake you until you close the watch.",
    "answer_watch_open.json",
    input_schema::<WatchInput>,
    REACHES_OUT,
  ),
  entry(
    "answer_watch_list",
    "Read the answer watches you keep, each with what was asked and what to do once answered.",
    "answer_watch_list.json",
    input_schema::<WatchListInput>,
    READS,
  ),
  entry(
    "answer_watch_close",
    "Close an answer watch, once the awaited answer has come or is no longer wanted.",
    "answer_watch_close.json",
    input_schema::<WatchCloseInput>,
    REACHES_OUT,
  ),
  entry(
    "room_add",
    "Add a chat-service room, or list a provider's rooms and contacts.",
    "add.json",
    input_schema::<AddInput>,
    REACHES_OUT,
  ),
  entry(
    "room",
    "A room you read: list, show, set its title, lock or pinned place, or remove it, previewed first.",
    "verb.json",
    input_schema::<Request>,
    REACHES_OUT,
  ),
  entry(
    "room_member",
    "A room's members by account: list, show one's rights, add or remove one, and set its rights one at a time.",
    "verb.json",
    input_schema::<Request>,
    REACHES_OUT,
  ),
  entry(
    "room_answerer",
    "The supervisors standing in a room: list them, or set one answering there on or off.",
    "verb.json",
    input_schema::<Request>,
    REACHES_OUT,
  ),
  entry(
    "avatar",
    "The picture set on a room, a person or an agent: set it from a file, or remove it.",
    "verb.json",
    input_schema::<Request>,
    REACHES_OUT,
  ),
  entry(
    "notice_switch",
    "The owner's private chat's notice switches: list them, or set one on or off.",
    "verb.json",
    input_schema::<Request>,
    REACHES_OUT,
  ),
  entry(
    "default_answerer",
    "The supervisor answering every room naming none: show it, or set another.",
    "verb.json",
    input_schema::<Request>,
    REACHES_OUT,
  ),
  entry(
    "message",
    "A room's messages: list, search or narrow to the pinned ones, show one, or remove one.",
    "verb.json",
    input_schema::<Request>,
    REACHES_OUT,
  ),
];

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct OpenInput {
  /// The room's title, as a person reads it.
  title: String,
  /// The supervisors that answer it; the calling agent is added where it names none.
  supervisors: Vec<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ListInput {
  /// The supervisor whose rooms are read; the calling agent where none is given.
  supervisor: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SupervisorInput {
  /// The room, by its number.
  room_id: i64,
  /// The supervisor, by its name.
  supervisor: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct WatchInput {
  /// The room the answer is awaited in; the round's room where none is given.
  chat: Option<i64>,
  /// The awaited person, as the `[user:…]` of their lines names them.
  person: String,
  /// What was asked.
  asked: String,
  /// The answer awaited.
  awaited: String,
  /// Why it waits.
  why: String,
  /// What to do once the awaited answer has come.
  then: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct WatchListInput {
  /// The room whose watches are read; every room's where none is given.
  chat: Option<i64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct WatchCloseInput {
  /// The watch, by its number.
  id: i64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AddInput {
  /// The chat service's key.
  provider: String,
  /// The room as that service numbers it.
  room_id: Option<i64>,
  /// A contact to start a one-to-one with.
  contact_id: Option<i64>,
  /// The contacts to start a group with, under `title`.
  contact_ids: Option<Vec<i64>>,
  /// The room's title; a group's, which a group needs.
  title: Option<String>,
}

fn read<T: serde::de::DeserializeOwned>(name: &str, arguments: Value) -> Result<T, Answer> {
  serde_json::from_value(arguments)
    .map_err(|why| Answer::failure(format!("the arguments of {name} do not read: {why}")))
}

struct Receiver {
  base: String,
  token: String,
  key: Option<String>,
}

impl Receiver {
  fn of(session: &Session) -> Result<Self, Answer> {
    let service = Service::of(&session.data_root);
    let token = service.token.unwrap_or_default();

    if token.trim().is_empty() && service.agency_key.is_none() {
      return Err(Answer::failure("the receiver's token stands in no setting this call reads"));
    }

    Ok(Self {
      base: service.address.trim().to_owned(),
      token,
      key: service.agency_key,
    })
  }

  fn client(&self) -> reqwest::Client {
    reqwest::Client::new()
  }

  fn typed(&self) -> Result<ReceiverClient, Answer> {
    ReceiverClient::new(&self.base, self.token.clone())
      .map(|client| client.keyed(self.key.clone()))
      .map_err(|why| Answer::failure(format!("the receiver could not be called: {why}")))
  }

  async fn answered(&self, request: reqwest::RequestBuilder, path: &str) -> Answer {
    let answer = match sent_under(request, self.key.as_deref(), &self.token).await {
      Ok(answer) => answer,
      Err(why) => return Answer::failure(format!("the receiver did not answer {path}: {why}")),
    };
    let status = answer.status();
    let written: Value = answer.json().await.unwrap_or(Value::Null);

    if status.is_success() {
      return Answer::text(serde_json::to_string_pretty(&written).unwrap_or_default());
    }

    let why = written.get("error").and_then(Value::as_str).unwrap_or("no reason given");

    Answer::failure(format!("the receiver refused {path} ({}): {why}", status.as_u16()))
  }
}

/// One call of an entry, answered.
pub async fn call(session: &Session, name: &str, arguments: Value) -> Answer {
  let receiver = match Receiver::of(session) {
    Ok(receiver) => receiver,
    Err(answer) => return answer,
  };
  let line = Line::of(&session.line_variables());
  let client = receiver.client();

  match name {
    "room_open" => {
      let input: OpenInput = match read(name, arguments) {
        Ok(input) => input,
        Err(answer) => return answer,
      };
      let mut members = input.supervisors;

      if let Some(agent) = line.agent
        && !members.iter().any(|name| name == &agent)
      {
        members.push(agent);
      }

      let body = json!({ "title": input.title, "supervisors": members });
      receiver
        .answered(client.post(format!("{}/rooms", receiver.base)).json(&body), "/rooms")
        .await
    }
    "room_list" => {
      let input: ListInput = match read(name, arguments) {
        Ok(input) => input,
        Err(answer) => return answer,
      };
      let Some(supervisor) = input.supervisor.or(line.agent) else {
        return Answer::failure("the call names no supervisor and stands in no agent's round");
      };
      let path = format!("/supervisors/{supervisor}/rooms");

      receiver.answered(client.get(format!("{}{path}", receiver.base)), &path).await
    }
    "room_supervisor_add" | "room_supervisor_remove" => {
      let input: SupervisorInput = match read(name, arguments) {
        Ok(input) => input,
        Err(answer) => return answer,
      };
      let supervisor = input.supervisor.trim();

      if supervisor.is_empty() {
        return Answer::failure(
          "the call names no supervisor to add or take off; call again with supervisor, a supervisor's name",
        );
      }

      let path = format!("/rooms/{}/supervisors", input.room_id);
      let (request, path) = match name {
        "room_supervisor_add" => (
          client
            .post(format!("{}{path}", receiver.base))
            .json(&json!({ "supervisor": supervisor })),
          path,
        ),
        _ => {
          let path = format!("{path}/{}", utf8_percent_encode(supervisor, SEGMENT));

          (client.delete(format!("{}{path}", receiver.base)), path)
        }
      };

      receiver.answered(request, &path).await
    }
    "answer_watch_open" | "answer_watch_list" | "answer_watch_close" => {
      watched(&receiver, &line, name, arguments).await
    }
    "room_add" => {
      let input: AddInput = match read(name, arguments) {
        Ok(input) => input,
        Err(answer) => return answer,
      };

      let chosen =
        match additions::chosen(input.room_id, input.contact_id, input.contact_ids, input.title.as_deref())
        {
          Ok(chosen) => chosen,
          Err(why) => return Answer::failure(why),
        };
      let client = match receiver.typed() {
        Ok(client) => client,
        Err(answer) => return answer,
      };

      // The rooms and contacts are the acting account's own, and the room is added through it (docs/receiver.md,
      // 「Adding a room」).
      let account = match client.acting_account(line.agent.as_deref()).await {
        Ok(acting) => acting.account,
        Err(why) => return Answer::failure(why.to_string()),
      };

      match chosen {
        None => match additions::candidates(&client, input.provider.trim(), Some(account)).await {
          Ok(candidates) => Answer::text(additions::lines(&candidates).join("\n")),
          Err(why) => Answer::failure(why),
        },
        Some(chosen) => {
          match additions::add(&client, input.provider.trim(), &chosen, input.title.as_deref(), account)
            .await
          {
            Ok(room) => Answer::text(serde_json::to_string_pretty(&room).unwrap_or_default()),
            Err(why) => Answer::failure(why.to_string()),
          }
        }
      }
    }
    other => match Noun::of_entry(other) {
      Some(noun) => worked(&receiver, line.agent.as_deref(), noun, arguments).await,
      None => Answer::failure(format!("this executable holds no entry {other}")),
    },
  }
}

// One call on the answer watches of the round's agent, which keeps its own alone.
async fn watched(receiver: &Receiver, line: &Line, name: &str, arguments: Value) -> Answer {
  let Some(agent) = line.agent.as_deref() else {
    return Answer::failure(
      "an answer watch is the round's agent's own, and this call stands in no agent's round",
    );
  };
  let path = format!("/supervisors/{}/watches", utf8_percent_encode(agent, SEGMENT));
  let url = format!("{}{path}", receiver.base);
  let client = receiver.client();
  let (request, path) = match name {
    "answer_watch_open" => {
      let input: WatchInput = match read(name, arguments) {
        Ok(input) => input,
        Err(answer) => return answer,
      };
      let Some(room) = line.room(input.chat) else {
        return Answer::failure(NO_ROOM);
      };
      let body = AnswerWatchRequest {
        chat: room.chat,
        person: input.person,
        asked: input.asked,
        awaited: input.awaited,
        why: input.why,
        then: input.then,
      };

      (client.post(url).json(&body), path)
    }
    "answer_watch_list" => {
      let input: WatchListInput = match read(name, arguments) {
        Ok(input) => input,
        Err(answer) => return answer,
      };
      let asked = input.chat.map(|chat| [("chat", chat)]);

      (client.get(url).query(&asked), path)
    }
    _ => {
      let input: WatchCloseInput = match read(name, arguments) {
        Ok(input) => input,
        Err(answer) => return answer,
      };
      let path = format!("{path}/{}", input.id);

      (client.delete(format!("{}{path}", receiver.base)), path)
    }
  };

  receiver.answered(request, &path).await
}

// One step of a room or message noun, worked as the account the round's agent acts as.
async fn worked(receiver: &Receiver, agent: Option<&str>, noun: Noun, arguments: Value) -> Answer {
  let asked: Request = match read(noun.entry(), arguments) {
    Ok(asked) => asked,
    Err(answer) => return answer,
  };
  // The account is the round's agent's; a call standing in no agent's round acts as no one (docs/verbs.md).
  let Some(agent) = agent else {
    return Answer::failure(format!(
      "{} acts as the account of the agent whose round calls it, and this call stands in no agent's round; call it \
       from your own round, or run bmo {} on the operations machine",
      noun.entry(),
      noun.command()
    ));
  };
  let verbs = match verbs::Receiver::new(&receiver.base, receiver.token.clone()) {
    Ok(verbs) => verbs.keyed(receiver.key.clone()),
    Err(why) => return Answer::failure(format!("the receiver could not be called: {why}")),
  };
  let worked = match verbs.actor(Some(agent)).await {
    Ok(actor) => noun.run(&verbs, &actor, &asked).await,
    Err(refusal) => Err(refusal),
  };

  match worked {
    Ok(answer) => Answer::text(serde_json::to_string_pretty(&answer).unwrap_or_default()),
    Err(refusal) => Answer::failure(refusal.to_string()),
  }
}

/// One request answered: a call of an entry by its full name.
pub async fn answer(handed: Handed) -> Result<Value, String> {
  let answered = match handed.asked {
    Asked::Call {
      entry: asked,
      arguments,
    } => match asked.strip_prefix("bmo/") {
      Some(name) if ENTRIES.iter().any(|entry| entry.name == name) => {
        call(&handed.session, name, arguments).await
      }
      _ => Answer::failure(format!("this executable holds no entry {asked}")),
    },
    Asked::ResourcesList => return Ok(json!({ "resources": [] })),
    Asked::ResourcesRead { .. } => return Ok(json!({ "error": "this executable serves no resources" })),
    Asked::Other => return Err("this executable answers calls alone".to_owned()),
  };

  serde_json::to_value(answered).map_err(|why| format!("the answer could not be written: {why}"))
}

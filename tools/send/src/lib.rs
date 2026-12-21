//! The sends the agents make into rooms, the entries of the `send` tool (docs/chat-mcp.md, 「Its entries」;
//! 「How a call runs」): a line said into a room, a picture or an album, a file or an album of files, a voice
//! note, words said aloud, a reaction, a pin, a sticker and a fair draw. Words go into a room only as a `say` of
//! the agent's own round: the receiver sends them straight into a room that round's agent answers and hands them
//! to the supervisor of any other. Every entry asks the
//! running receiver for the send, as the `bmo` commands doing the same sends ask it. A call reads its line
//! afresh from the session's record and refuses one its agent's reset overtook before it asks anything, and
//! reaches each unit where the record's data root names it (docs/chat-mcp.md, 「Where each unit is found」).

use serde_json::{Value, json};

use room_calls::{
  bot::Service,
  line::{Line, UNNAMED_ROOM},
  sends::{
    Act, Asker, BriefInput, FileInput, PhotoInput, PinInput, RandomDrawInput, ReactInput, SayInput,
    SpeakInput, StickerInput, Unsent, VoiceInput, ask,
  },
};
use tool_call::{Answer, Asked, Entry, Handed, MadeSchema, Session, input_schema};

/// The catalogue's capability every entry is shown by.
const CATALOGUE: &[&str] = &["room.tools"];

// A send reaches past this machine into a room, takes nothing away, and a second call sends a second time.
const REACHES_OUT: &[(&str, bool)] = &[("open_world", true)];

const fn entry(
  name: &'static str,
  description: &'static str,
  input: &'static str,
  schema: MadeSchema,
  grant: Option<&'static str>,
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
    hints: REACHES_OUT,
    grant,
  }
}

/// Every entry the executable answers, as its manifest declares them.
pub const ENTRIES: &[Entry] = &[
  entry(
    "say",
    "Say words into a room: straight only into the room this round answers. Any other room, even one you answer yourself, gets them through its own session, which acts on them in its own round; that is how work is handed to another room's session. Always name the room with `chat`, this round's own included.",
    "say.json",
    input_schema::<SayInput>,
    None,
  ),
  entry(
    "photo",
    "Send a picture, or several as one album, with no caption.",
    "photo.json",
    input_schema::<PhotoInput>,
    None,
  ),
  entry(
    "file",
    "Send a file from this machine, or several as one album, with no caption.",
    "file.json",
    input_schema::<FileInput>,
    None,
  ),
  entry(
    "voice",
    "Send an OGG/Opus voice note from this machine: straight only into the room this round answers. Any other room, even one you answer yourself, gets it through its own session, which acts on it in its own round; that is how work is handed to another room's session. Always name the room with `chat`, this round's own included.",
    "voice.json",
    input_schema::<VoiceInput>,
    None,
  ),
  entry(
    "speak",
    "Say your own words aloud as a voice note in your own voice.",
    "speak.json",
    input_schema::<SpeakInput>,
    None,
  ),
  entry(
    "brief",
    "Make a voice briefing for your own line: after saying a notice line in a notice round, call with `summary`; for a line to be read aloud with your own script, call in your own round with `full`. `text` is written as sentences spoken aloud, `emotion` is one of the voice's words, and a summary carries a one-line `title`.",
    "brief.json",
    input_schema::<BriefInput>,
    None,
  ),
  entry(
    "react",
    "Put an emoji reaction on a message, or clear your own.",
    "react.json",
    input_schema::<ReactInput>,
    None,
  ),
  entry("pin", "Pin a message quietly, or unpin it.", "pin.json", input_schema::<PinInput>, None),
  entry(
    "sticker",
    "Send one of the deployment's stickers by its emoji.",
    "sticker.json",
    input_schema::<StickerInput>,
    None,
  ),
  entry(
    "random_draw",
    "Make a fair draw, post its result and seed in the room, and answer with the result.",
    "random_draw.json",
    input_schema::<RandomDrawInput>,
    None,
  ),
];

// What the receiver said of a send: its lines, or those it said before the refusal with the refusal last.
fn said(answered: Result<Vec<String>, Unsent>) -> Answer {
  match answered {
    Ok(lines) => Answer::text(lines.join("\n")),
    Err(Unsent::Unreached(why)) => Answer::failure(why),
    Err(unsent) => Answer::refusal(unsent.lines().join("\n")),
  }
}

/// One send asked of the running receiver as the call's line, in the room the call names, on
/// the road the round names for that room alone.
async fn send(receiver: &Service, line: &Line, chat: Option<i64>, via: Option<String>, act: Act) -> Answer {
  let Some(chat) = chat else { return Answer::refusal(UNNAMED_ROOM) };
  let room = line.room(chat);
  let mut asker = Asker::of_line(line, Some(&room));

  if via.is_some() {
    asker.via = via;
  }

  said(ask(receiver, &room_calls::sends::Asked { asker, act }).await)
}

fn read<T: serde::de::DeserializeOwned>(name: &str, arguments: Value) -> Result<T, Answer> {
  serde_json::from_value(arguments)
    .map_err(|why| Answer::failure(format!("invalid arguments: {name}: {why}")))
}

/// One call of an entry, by its name, with its arguments, answered through the units the record's data root
/// reaches.
pub async fn call(session: &Session, name: &str, arguments: Value) -> Answer {
  let receiver = Service::of(&session.data_root);
  let line = Line::of(&session.line_variables());

  let asked = async {
    Ok::<Answer, Answer>(match name {
      "say" => {
        let input: SayInput = read(name, arguments)?;

        send(&receiver, &line, input.chat, input.via.clone(), Act::Say(input)).await
      }
      "photo" => {
        let input: PhotoInput = read(name, arguments)?;

        send(&receiver, &line, input.chat, input.via.clone(), Act::Photo(input)).await
      }
      "file" => {
        let input: FileInput = read(name, arguments)?;

        send(&receiver, &line, input.chat, input.via.clone(), Act::File(input)).await
      }
      "voice" => {
        let input: VoiceInput = read(name, arguments)?;

        send(&receiver, &line, input.chat, input.via.clone(), Act::Voice(input)).await
      }
      "speak" => {
        let input: SpeakInput = read(name, arguments)?;

        send(&receiver, &line, input.chat, input.via.clone(), Act::Speak(input)).await
      }
      "brief" => {
        let input: BriefInput = read(name, arguments)?;

        send(&receiver, &line, input.chat, None, Act::Brief(input)).await
      }
      "react" => {
        let input: ReactInput = read(name, arguments)?;

        send(&receiver, &line, input.chat, input.via.clone(), Act::React(input)).await
      }
      "pin" => {
        let input: PinInput = read(name, arguments)?;

        send(&receiver, &line, input.chat, input.via.clone(), Act::Pin(input)).await
      }
      "sticker" => {
        let input: StickerInput = read(name, arguments)?;

        send(&receiver, &line, input.chat, input.via.clone(), Act::Sticker(input)).await
      }
      "random_draw" => {
        let input: RandomDrawInput = read(name, arguments)?;

        send(&receiver, &line, input.chat, input.via.clone(), Act::RandomDraw(input)).await
      }
      other => Answer::failure(format!("this executable holds no entry {other}")),
    })
  };

  asked.await.unwrap_or_else(|refused| refused)
}

/// One request answered: a call of an entry by its full name, resource requests answered as a tool that serves
/// none, and any other kind refused.
pub async fn answer(handed: Handed) -> Result<Value, String> {
  let answered = match handed.asked {
    Asked::Call {
      entry: asked,
      arguments,
    } => match strip_namespace(&asked) {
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

// The entry's name as the executable holds it, out of the call's full name.
fn strip_namespace(full: &str) -> Option<&str> {
  full.strip_prefix("bmo/")
}

//! A send asked of the running receiver (docs/api.md, 「Sends」; docs/chat-mcp.md, 「How a call runs」):
//! a picture or an album, a file or an album of files, a reaction, a pin, a sticker or a fair draw, carried on the
//! receiver's own lines as the agent the asker names, on the road the round names — since a sending tool's process
//! and a shell's hold none of them — and the verbs the road a room is answered on performs.
//!
//! Words go into a room as a `say` of the agent's own round (docs/messages.md, 「What an agent can send back」):
//! an act holding words — a line, a voice note, words said aloud, a picture or a file with a caption — asked in
//! its agent's own round for the room its round works in or any other room the agent answers goes straight there
//! through the round's own gates, and every other send is handed to the room's supervisor as an order, whose round
//! there takes it up in its own round, and nothing goes out on that call. A send an agent asks into a room its
//! quiet round works in is refused before any of these, which no room's words opened and which holds only
//! agent-only rows. A send the round puts straight into a room, words or a picture or a file, is held while words
//! a person said there are unread by the round's program, refused with their lines.

use std::sync::Arc;

use axum::{
  body::Bytes,
  extract::{Path, RawQuery, State},
  http::StatusCode,
};
use bmo_chat_client::ChatSend;
use serde::Deserialize;
use serde_json::json;

use receiver_codes::{SendRefusal, SupervisorRefusal};
use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::fill_marks;
use room_calls::line::NO_ROOM;
use room_calls::reach::Reach;
use room_calls::sends::{Act, Asked, Asker};

use super::{Answered, Served, answered, query, read, refused};
use crate::chat::conversation::Saying;
use crate::chat::cut_off;
use crate::chat::handed;
use crate::chat::output_language::{self, OutputLanguages};
use crate::chat::owner_order;
use crate::chat::prompt;
use crate::chat::quiet_round;
use crate::chat::relays::{self, Relay};
use crate::chat::spoken;
use crate::chat::talk_handdown;
use crate::chat::talk_lane;
use crate::form::outgoing;
use crate::receiver::Receiver;
use crate::receiver::wake::agents;
use crate::verbs::room_files::Asking;
use crate::verbs::sends::Sends;
use crate::verbs::{VerbError, draws, messages};

// Whose word a room's file named in this send goes on, `named` being the owner's message the call names.
async fn asking(receiver: &Receiver, asker: &Asker, named: Option<i64>) -> Asking {
  if asker.job {
    Asking::Job
  } else if owner_order::owners(receiver, asker, named).await {
    Asking::Owner
  } else {
    Asking::Round
  }
}

// Holds a send of the asker's round into `chat` while words a person said there are unread by its program: the
// refusal, those words in the lines a push shows them as.
async fn unread_there(receiver: &Receiver, asker: &Asker, chat: i64) -> Result<(), String> {
  let agent = asker.agent_name.as_deref().map(str::trim).filter(|agent| !agent.is_empty());
  let (Some(runner), Some(agent), Some(round_chat)) = (receiver.runner(), agent, handed::round_room(asker))
  else {
    return Ok(());
  };
  let words = runner.unread_words(agent, asker.session.as_deref(), round_chat, chat).await;

  if words.is_empty() {
    return Ok(());
  }

  let (lines, _) = prompt::lines_in_order(receiver, &words, &[], &[]).await.map_err(|why| why.detail)?;

  Err(
    SendRefusal::NewWords {
      room: chat,
      words: lines.join("\n"),
    }
    .to_string(),
  )
}

// The sends of a picture or a file that holds no words, held as words are.
fn held_for_unread(sends: Sends, receiver: &Receiver, asker: &Asker, chat: i64) -> Sends {
  let (receiver, asker) = (receiver.clone(), asker.clone());

  sends.held_by(Arc::new(move || {
    let (receiver, asker) = (receiver.clone(), asker.clone());

    Box::pin(async move { unread_there(&receiver, &asker, chat).await })
  }))
}

// One send that holds no words carried as its asker, answering the lines it said, or those lines with the refusal
// it ended in.
async fn carried(receiver: &Receiver, asked: &Asked) -> Result<Vec<String>, VerbError> {
  let Asked { asker, act } = asked;
  let chat = asker.room.ok_or_else(|| VerbError::Refused(NO_ROOM.to_owned()))?;
  let sends = Sends::new(receiver.clone(), asker.agent_name.clone(), asker.via.clone());

  match act {
    Act::Photo(input) => {
      let pictures: Vec<messages::Picture> = input
        .pictures
        .iter()
        .map(|picture| messages::Picture {
          url: picture.url.clone(),
          label: picture.label.clone(),
        })
        .collect();

      let reach = reach(receiver, asker).await?;

      let asking = asking(receiver, asker, input.owner_message).await;

      let sends = held_for_unread(sends, receiver, asker, chat);

      messages::photo(&reach, &sends, receiver.data_root(), chat, &pictures, input.reply_to, asking).await
    }
    Act::File(input) => {
      let files: Vec<messages::SendFile> = input
        .files
        .iter()
        .map(|file| messages::SendFile {
          path: file.path.clone(),
          name: file.name.clone(),
        })
        .collect();

      let reach = reach(receiver, asker).await?;

      let asking = asking(receiver, asker, input.owner_message).await;

      let sends = held_for_unread(sends, receiver, asker, chat);

      messages::file(&reach, &sends, receiver.data_root(), chat, &files, input.reply_to, asking).await
    }
    Act::React(input) => messages::react(&sends, chat, input.message, &input.emoji).await,
    Act::Pin(input) => messages::pin(&sends, chat, input.message, input.unpin).await,
    Act::Sticker(input) => messages::sticker(&sends, chat, &input.emoji, input.reply_to).await,
    Act::RandomDraw(input) => draws::draw(&sends, chat, &input.request(), asker.via.as_deref()).await,
    // Words are never carried: `sends` sends them in the round's own room or hands them before it comes here.
    Act::Say(_) | Act::Talk(_) | Act::Voice(_) | Act::Speak(_) | Act::Brief(_) => Err(VerbError::Refused(
      "words go into a room with a say of the agent's own round".to_owned(),
    )),
  }
}

// Holds the written words of an act, a line or a caption, to the message language of the agent saying them.
fn in_message_language(languages: OutputLanguages, act: &Act) -> Result<(), String> {
  let (text, as_is) = match act {
    Act::Say(input) => (Some(input.text.as_str()), &input.as_is),
    Act::Photo(input) => (input.caption.as_deref(), &input.as_is),
    Act::File(input) => (input.caption.as_deref(), &input.as_is),
    Act::Voice(input) => (input.caption.as_deref(), &input.as_is),
    Act::Speak(input) => (Some(input.text.as_str()), &input.as_is),
    _ => return Ok(()),
  };
  let Some(text) = text.filter(|text| !text.trim().is_empty()) else { return Ok(()) };
  let Some(language) = languages.message else { return Ok(()) };

  match room_calls::output_language::foreign(language, text, as_is) {
    None => Ok(()),
    Some(sentence) => Err(
      SendRefusal::OutputLanguage {
        language: language.code().to_owned(),
        sentence,
      }
      .to_string(),
    ),
  }
}

// Holds a sound file to the voice language of the agent sending it, by what it is told the sound says, since the
// receiver hears none of it.
fn in_voice_language(languages: OutputLanguages, act: &Act) -> Result<(), String> {
  let Act::Voice(input) = act else { return Ok(()) };
  let Some(language) = languages.voice else { return Ok(()) };
  let code = language.code().to_owned();
  let filled = |words: &Option<String>| words.clone().filter(|words| !words.trim().is_empty());
  let Some(transcript) = filled(&input.transcript) else {
    return Err(SendRefusal::VoiceUntranscribed { language: code }.to_string());
  };
  let foreign = [Some(transcript), filled(&input.said)]
    .into_iter()
    .flatten()
    .find_map(|words| room_calls::output_language::foreign(language, &words, &input.as_is));

  match foreign {
    None => Ok(()),
    Some(sentence) => Err(
      SendRefusal::SpokenLanguage {
        language: code,
        sentence,
      }
      .to_string(),
    ),
  }
}

// One act holding words, asked by the agent's own round for a room its words go straight into: its send built as
// the tool asked it, and put into the room through the round's own gates, which carry everything that follows the
// room's answer going out (docs/messages.md, 「What an agent can send back」). The lines the room is answered with.
async fn said(receiver: &Receiver, asked: &Asked, silent: bool) -> Result<Vec<String>, String> {
  let Asked { asker, act } = asked;
  let chat = asker.room.ok_or_else(|| NO_ROOM.to_owned())?;
  let agent = asker
    .agent_name
    .as_deref()
    .map(str::trim)
    .filter(|agent| !agent.is_empty())
    .ok_or_else(|| "no agent's round asks this send".to_owned())?;
  let round_chat = handed::round_room(asker).ok_or_else(|| NO_ROOM.to_owned())?;
  let runner = receiver.runner().ok_or_else(|| "no conversations stand to say anything".to_owned())?;

  let languages = output_language::of(receiver, agent).await;

  in_message_language(languages, act)?;
  in_voice_language(languages, act)?;

  let (words, send, reply_to, via, spoken, mut lines) = match act {
    Act::Say(input) => (
      input.text.clone(),
      None,
      input.reply_to,
      input.via.clone().or_else(|| asker.via.clone()),
      None,
      vec![],
    ),
    Act::Speak(input) => (
      input.text.clone(),
      None,
      input.reply_to,
      input.via.clone().or_else(|| asker.via.clone()),
      match silent {
        true => None,
        false => Some(spoken::said_aloud(receiver, agent, input, languages.voice).await?),
      },
      vec![],
    ),
    Act::Voice(input) => {
      let reach = reach(receiver, asker).await.map_err(|why| why.to_string())?;
      let audio = reach
        .carried(&input.path)
        .map_err(|why| format!("{} is no file on this machine: {why}", input.path))?;
      let caption = input.caption.as_deref().map(outgoing).filter(|caption| !caption.trim().is_empty());
      let said = input.said.as_deref().or(input.caption.as_deref()).map(outgoing).unwrap_or_default();
      let send = ChatSend::Voice {
        audio,
        transcript: input.transcript.as_deref().map(outgoing),
        caption: caption.clone(),
        said: said.clone(),
      };

      (
        said,
        Some(send),
        input.reply_to,
        input.via.clone().or_else(|| asker.via.clone()),
        None,
        vec![],
      )
    }
    Act::Photo(input) => {
      let reach = reach(receiver, asker).await.map_err(|why| why.to_string())?;
      let pictures: Vec<messages::Picture> = input
        .pictures
        .iter()
        .map(|picture| messages::Picture {
          url: picture.url.clone(),
          label: picture.label.clone(),
        })
        .collect();
      let caption = input.caption.as_deref().map(outgoing);
      let asking = asking(receiver, asker, input.owner_message).await;
      let (send, lines) =
        messages::album(&reach, receiver.data_root(), chat, &pictures, caption.clone(), asking)
          .await
          .map_err(|why| why.to_string())?;

      (
        caption.unwrap_or_default(),
        Some(send),
        input.reply_to,
        input.via.clone().or_else(|| asker.via.clone()),
        None,
        lines,
      )
    }
    Act::File(input) => {
      let reach = reach(receiver, asker).await.map_err(|why| why.to_string())?;
      let sends = Sends::new(receiver.clone(), asker.agent_name.clone(), asker.via.clone());
      let limit = sends.file_limit(chat).await.map_err(|why| why.to_string())?;
      let files: Vec<messages::SendFile> = input
        .files
        .iter()
        .map(|file| messages::SendFile {
          path: file.path.clone(),
          name: file.name.clone(),
        })
        .collect();
      let caption = input.caption.as_deref().map(outgoing);
      let asking = asking(receiver, asker, input.owner_message).await;
      let send = messages::files_album(
        &reach,
        receiver.data_root(),
        chat,
        &files,
        caption.clone(),
        asking,
        limit.as_ref(),
      )
      .await
      .map_err(|why| why.to_string())?;

      (
        caption.unwrap_or_default(),
        Some(send),
        input.reply_to,
        input.via.clone().or_else(|| asker.via.clone()),
        None,
        vec![],
      )
    }
    // A spoken talk is asked by its words alone and goes to the room's supervisor, never straight out.
    Act::Talk(_) => return Err("a spoken talk is handed to the room's supervisor".to_owned()),
    Act::Brief(_) => return Err("a briefing is made by its own act".to_owned()),
    other => return Err(format!("{} holds no words to say", other.tool())),
  };

  // What the talk had been told when the answer was taken to be said aloud.
  let talk = match act {
    Act::Speak(_) if !silent => receiver.live_talks().talk_in(chat, agent),
    _ => None,
  };
  let parts = talk.as_ref().map(|talk| talk.floor.parts());

  unread_there(receiver, asker, chat).await?;

  let sent = runner
    .say(
      agent,
      asker.session.as_deref(),
      round_chat,
      chat,
      Saying {
        words,
        send,
        reply_to,
        via,
        spoken,
      },
    )
    .await?;

  // Asked once more now its voice is under way: words that came meanwhile outdate it before it sounds.
  if let Some(talk) = talk
    && let Some((message, words)) = parts.and_then(|parts| talk.floor.newer_than(parts))
  {
    let outdated = talk.floor.outdated(None);

    if !outdated.is_empty() {
      talk_lane::withdraw(receiver, &talk, &outdated, message, &words).await;
    }
  }

  lines.push(fill_marks(
    &CHAT_ROUND.said.line,
    &[("room", &chat.to_string()), ("id", &sent.message_id.to_string())],
  ));

  Ok(lines)
}

// The words of an act the talk's session tells in the working session's place.
fn words_to_tell(act: &Act) -> Option<(&'static str, &str)> {
  match act {
    Act::Say(input) => Some(("say", &input.text)),
    Act::Speak(input) => Some(("speak", &input.text)),
    _ => None,
  }
}

// The talk's session told of a picture or a file that went into its room; the send stands whether or not it is.
async fn tell_sent(receiver: &Receiver, asked: &Asked) {
  let (what, words) = match &asked.act {
    Act::Photo(input) => ("a picture", input.caption.as_deref()),
    Act::File(input) => ("a file", input.caption.as_deref()),
    Act::Voice(input) => ("a voice note", input.said.as_deref().or(input.caption.as_deref())),
    _ => return,
  };
  let Some((room, agent)) = asked.asker.room.zip(asked.asker.agent_name.as_deref()) else {
    return;
  };

  if let Err(why) = talk_handdown::sent(receiver, room, agent.trim(), what, words.unwrap_or_default()).await
  {
    eprintln!("chat {room}: the talk's session was not told of {what} sent there: {}", why.detail);
  }
}

// Whether the words of the asker's own round go straight into the room the act names: the room its round works
// in, or any room the asker's own agent answers. Only another supervisor's room is handed.
async fn goes_direct(receiver: &Receiver, asked: &Asked) -> bool {
  let Asked { asker, act } = asked;

  if !matches!(act, Act::Say(_) | Act::Speak(_) | Act::Voice(_) | Act::Photo(_) | Act::File(_)) {
    return false;
  }

  let Some(chat) = asker.room else { return false };

  handed::goes_direct(receiver, asker, chat).await.unwrap_or(false)
}

// How far the asker of a send reaches on this machine: the reach of the account the supervisor it names acts as,
// which is the one rule every call that names a path is judged by (docs/room-files.md, 「Tools that take a
// path」). A send whose asker names no supervisor acts as no account and is refused, reaching nothing.
async fn reach(receiver: &Receiver, asker: &Asker) -> Result<Reach, VerbError> {
  super::supervisors::reach(receiver, asker.agent_name.as_deref())
    .await
    .map_err(|why| VerbError::Refused(why.error))
}

// Why a supervisor of one room may not send to the room the asker names; none where it may, or no such supervisor
// asks. A registration that cannot be read sends nothing.
async fn held_elsewhere(receiver: &Receiver, asker: &Asker) -> Option<String> {
  let agent = asker.agent_name.as_deref().map(str::trim).filter(|agent| !agent.is_empty())?;

  match agents::bound_room(receiver, agent).await {
    Ok(Some(own)) if asker.room != Some(own) => Some(
      SupervisorRefusal::RoomBound {
        supervisor: agent.to_owned(),
        room: own,
      }
      .to_string(),
    ),
    Ok(_) => None,
    Err(why) => Some(why.to_string()),
  }
}

// One send handed to the room's supervisor, answering the line saying so and the order's number. A line asking
// for an answer back from a round of another room waits on the order for that answer.
async fn handed(receiver: &Receiver, asked: &Asked) -> Result<serde_json::Value, VerbError> {
  let Asked { asker, act } = asked;
  let chat = asker.room.ok_or_else(|| VerbError::Refused(NO_ROOM.to_owned()))?;
  let refused = |why: crate::receiver::NotReceived| VerbError::Refused(why.to_string());
  let agent = handed::supervisor(receiver, asker, chat).await.map_err(refused)?;

  // An answer wanted back in another room would carry the words of a supervisor of one room out of it.
  if let Act::Say(input) = act
    && input.reply
    && handed::round_room(asker).is_some_and(|asking| asking != chat)
    && let Some(room) = agents::bound_room(receiver, &agent).await.map_err(refused)?
  {
    return Err(VerbError::Refused(
      SupervisorRefusal::RoomBound {
        supervisor: agent,
        room,
      }
      .to_string(),
    ));
  }

  let handing = handed::hand(receiver, asker, &agent, chat, &handed::asked(asker, act))
    .await
    .map_err(refused)?;
  let mut lines = vec![handing.line()];

  if let Act::Say(input) = act
    && input.reply
    && let Some(asking) = handed::round_room(asker).filter(|asking| *asking != chat)
    && relays::wait_on_order(receiver.db(), chat, asking, handing.id, &input.text)
      .await
      .map_err(VerbError::Store)?
      == Relay::Dropped
  {
    lines.push(handed::relay_dropped());
  }

  Ok(json!({ "lines": lines, "handed": handing.id }))
}

pub async fn sends(State(served): State<Served>, body: Bytes) -> Answered {
  let asked = read::<Asked>(&body)?;
  let receiver: Receiver = (*served.receiver).clone();

  if let Some(refusal) = cut_off::overtaken(&receiver, &asked.asker).await {
    return answered(json!({ "lines": [], "refusal": refusal }));
  }

  if let Some(refusal) = held_elsewhere(&receiver, &asked.asker).await {
    return answered(json!({ "lines": [], "refusal": refusal }));
  }

  if let Some(phrase) = asked.act.absent_as_is() {
    let refusal = SendRefusal::AsIsAbsent {
      phrase: phrase.to_owned(),
    };

    return answered(json!({ "lines": [], "refusal": refusal.to_string() }));
  }

  if let Act::Brief(input) = &asked.act {
    let answer = if asked.asker.job || !handed::own_round(&receiver, &asked.asker) {
      json!({
        "lines": [],
        "refusal": "a briefing is made only in the agent's own round: call brief from a round working in the room \
                    of its line",
      })
    } else {
      match crate::chat::briefing::briefed(&receiver, &asked.asker, input).await {
        Ok(lines) => json!({ "lines": lines }),
        Err(refusal) => json!({ "lines": [], "refusal": refusal }),
      }
    };

    return answered(answer);
  }

  if let Some(refusal) = quiet_round::refused(&receiver, &asked.asker) {
    return answered(json!({ "lines": [], "refusal": refusal }));
  }

  // A room a live talk stands in is spoken in by the talk's session: with the exchange on the working session's
  // words are that session's to tell, and with it off they go out written.
  let beside = talk_handdown::beside(&receiver, &asked.asker);

  if beside.is_some_and(|setup| setup.exchange)
    && let Some((how, words)) = words_to_tell(&asked.act)
    && let Some((room, agent)) = asked.asker.room.zip(asked.asker.agent_name.as_deref())
  {
    return answered(match talk_handdown::handed_down(&receiver, room, agent.trim(), how, words).await {
      Ok(line) => json!({ "lines": [line] }),
      Err(why) => json!({ "lines": [], "refusal": why.detail }),
    });
  }

  let own_round = handed::own_round(&receiver, &asked.asker);

  // A supervisor's own line to its room is its answer; anything else it sends there is sent with its tools.
  if own_round
    && !matches!(asked.act, Act::Say(_))
    && (!asked.act.holds_words() || goes_direct(&receiver, &asked).await)
    && let Some(room) = asked.asker.room
    && let Some(agent) = asked.asker.agent_name.as_deref()
  {
    match crate::federation::supervisors::tools_barred(&receiver, room, agent).await {
      Ok(None) => {}
      Ok(Some(refusal)) => return answered(json!({ "lines": [], "refusal": refusal })),
      Err(why) => return answered(json!({ "lines": [], "refusal": why.to_string() })),
    }
  }

  if own_round && asked.act.holds_words() && goes_direct(&receiver, &asked).await {
    let silent = beside.is_some_and(|setup| !setup.exchange);

    return answered(match said(&receiver, &asked, silent).await {
      Ok(lines) => {
        if beside.is_some_and(|setup| setup.exchange) {
          tell_sent(&receiver, &asked).await;
        }

        json!({ "lines": lines })
      }
      Err(why) => json!({ "lines": [], "refusal": why }),
    });
  }

  if !own_round || asked.act.holds_words() {
    return answered(match handed(&receiver, &asked).await {
      Ok(said) => said,
      Err(why) => json!({ "lines": [], "refusal": why.to_string() }),
    });
  }

  let said = match carried(&receiver, &asked).await {
    Ok(lines) => json!({ "lines": lines }),
    Err(VerbError::Partly { lines, refusal }) => json!({ "lines": lines, "refusal": refusal }),
    Err(why) => json!({ "lines": [], "refusal": why.to_string() }),
  };

  answered(said)
}

#[derive(Deserialize, Default)]
struct CanBody {
  #[serde(default)]
  via: Option<String>,
}

pub async fn can(State(served): State<Served>, Path(room): Path<i64>, raw: RawQuery) -> Answered {
  let asked = query::<CanBody>(raw)?;
  let receiver: Receiver = (*served.receiver).clone();
  let sends = Sends::new(receiver.clone(), None, asked.via.clone());

  match sends.answering_can(room).await {
    Ok(can) => answered(json!({ "items": can, "more": false })),
    Err(VerbError::Refused(why)) => Err(refused(StatusCode::CONFLICT, "conflict", &why)),
    Err(why) => Err(refused(StatusCode::CONFLICT, "conflict", &why.to_string())),
  }
}

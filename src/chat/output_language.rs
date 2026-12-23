//! The languages a supervisor's outgoing words are held to, as its registration at the agency says
//! (docs/answer-checks.md, 「The language an answer goes out in」).

use serde_json::Value;

use crate::receiver::Receiver;
use room_calls::output_language::Language;

/// The language each kind of outgoing words is held to; none where the agent judges it itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OutputLanguages {
  pub message: Option<Language>,
  pub voice: Option<Language>,
  pub briefing: Option<Language>,
}

/// The agent's output languages, read afresh: the last read ones while the agency does not answer, and none
/// where none was ever read.
pub async fn of(receiver: &Receiver, agent: &str) -> OutputLanguages {
  match receiver.units().agency.supervisor(agent).await {
    Ok(found) => {
      let read = |setting: &str| {
        found
          .as_ref()
          .and_then(|found| found.row.get(setting))
          .and_then(Value::as_str)
          .and_then(|code| serde_json::from_value(Value::from(code)).ok())
      };
      let languages = OutputLanguages {
        message: read("messageLanguage"),
        voice: read("voiceLanguage"),
        briefing: read("briefingLanguage"),
      };

      receiver.keep_output_languages(agent, languages);

      languages
    }
    Err(why) => {
      eprintln!("the output languages of {agent} could not be read: {why}");

      receiver.kept_output_languages(agent)
    }
  }
}

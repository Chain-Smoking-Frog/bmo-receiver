//! The words' form before any road's marks: what a text is cleaned of before it is read into a room's marks.
//! The scaffolding a session's own program writes is cut out, and a text left with nothing is refused; and a dash
//! left between words is replaced by the net under the writing rules. Every way the receiver's words leave for a
//! room passes this one place, so none of them has to remember it.

use std::sync::LazyLock;

use crate::dashes::without_dashes;
use crate::js;
use regex::Regex;

// Where the scaffolding begins: whatever follows the first of these is no message.
static SCAFFOLDING: LazyLock<Vec<Regex>> = LazyLock::new(|| {
  [
    r"(?:^|\n)[ \t]*(?:END OF )?BMO ROOM CONTEXT(?:[ \t]|$)",
    r"(?:^|\n)[ \t]*Chat -?[0-9]+[^\n]*· (?:the owner's private chat|a user's own private chat|a group chat)",
    r"(?:^|\n)[ \t]*Archived messages since your last reply(?: \([0-9]+\))?:[ \t]*(?:\n|$)",
    r"(?:^|\n)[ \t]*Messages of this room that called nobody, since your last reply(?: \([0-9]+\))?",
    r"(?:^|\n)[ \t]*New messages(?: \([0-9]+\))?:[ \t]*\n[ \t]*\[[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}",
    r"(?:^|\n)[ \t]*END OF (?:NEW|ARCHIVED|WAITED) MESSAGES[ \t]*(?:\n|$)",
    r"(?:^|\n)[ \t]*Reference for this message(?: \([0-9]+\))?:[ \t]*(?:\n|$)",
    r"(?:^|\n)[ \t]*END OF REFERENCE[ \t]*(?:\n|$)",
    r"(?:^|\n)[ \t]*Quiet instruction from the system(?: \([0-9]+\))?:[ \t]*(?:\n|$)",
    r"(?:^|\n)[ \t]*END OF QUIET INSTRUCTION[ \t]*(?:\n|$)",
    r"(?:^|\n)[ \t]*Documents you rely on were updated(?: \([0-9]+\))?:[ \t]*(?:\n|$)",
    r"(?:^|\n)[ \t]*END OF DOCUMENTS[ \t]*(?:\n|$)",
    r"(?:^|\n)[ \t]*\[[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}[^\]]*\][^\n]*#[0-9]+ ",
    r"(?:^|\n)[ \t]*No further messages arrived\.[ \t]*(?:\n|$)",
    r"(?:^|\n)[ \t]*The waiting window is over\. Give your final answer now",
  ]
  .iter()
  .map(|pattern| Regex::new(pattern).expect("a scaffolding pattern"))
  .collect()
});

// A context summary belongs to the program that carries a round: where a reply opens with one, only what follows
// its closing separator is the message.
static SUMMARY_OPENING: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(r"(?m)^[ \t]*#{1,3}[ \t]*(?:Session[ \t]+)?Context Summary[ \t]*$")
    .expect("a summary's opening")
});
static SUMMARY_SEPARATOR: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(r"\n[ \t]*-{3,}[ \t]*\n").expect("a summary's separator"));

fn without_context_summary(text: &str) -> &str {
  let Some(opening) = SUMMARY_OPENING.find(text) else { return text };

  if js::units(&text[..opening.start()]) > 200 {
    return text;
  }

  SUMMARY_SEPARATOR
    .find_iter(text)
    .last()
    .map_or("", |separator| &text[separator.end()..])
}

/// A reply with the scaffolding cut off where it begins and the markup of a tool call a program wrote as text
/// taken out, then trimmed.
pub fn strip_prompt_scaffolding(input: &str) -> String {
  let text = without_context_summary(input);
  let cut = SCAFFOLDING
    .iter()
    .filter_map(|pattern| pattern.find(text).map(|found| found.start()))
    .min()
    .unwrap_or(text.len());

  js::trim(&without_tool_calls(&text[..cut])).to_owned()
}

// The markup a program writes when it means a call it did not make: the wrapper some models write around a
// function and its parameters. Everything inside a fenced block is left as written, so a quotation of one stays.
static TOOL_CALL: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(r"(?is)<tool_call\b.*?(?:</tool_call\s*>|\z)|<\|tool_call\|>.*?(?:<\|/tool_call\|>|\z)")
    .expect("a tool call pattern")
});
static FENCED: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(r"(?s)```.*?(?:```|\z)").expect("a fenced block"));

fn without_tool_calls(text: &str) -> String {
  let mut out = String::new();
  let mut last = 0;

  for fence in FENCED.find_iter(text) {
    out.push_str(&TOOL_CALL.replace_all(&text[last..fence.start()], ""));
    out.push_str(fence.as_str());
    last = fence.end();
  }

  out.push_str(&TOOL_CALL.replace_all(&text[last..], ""));
  out
}

/// Words on their way out of a room, their dashes replaced.
pub fn outgoing(text: &str) -> String {
  without_dashes(text, false)
}

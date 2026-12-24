//! What a round of a chat session is handed (docs/bmo-window.md, 「What every round carries」): every fixed
//! line its prompt is written in.

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Voice {
  /// The emotions a briefing may be said with.
  pub emotions: Vec<String>,
}

impl Voice {
  /// Whether a word is one of the emotions a briefing may be said with.
  pub fn knows(&self, emotion: &str) -> bool {
    self.emotions.iter().any(|one| one == emotion)
  }
}

/// A live talk answered apart: its clocks and what its session and the working session are told.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LiveLane {
  /// How long a talk its web let go is held for a reconnect.
  pub grace_ms: u64,
  /// How long a talk may hear nothing before the room goes back to the working lane.
  pub idle_ms: u64,
  /// How long a talk's end waits on the round working in its lane.
  pub round_wait_ms: u64,
  /// The room's latest lines a new talk session is told.
  pub recent_lines: u64,
  /// The parts he has to have said for a talk to be worth a summary.
  pub summary_parts: u32,
  /// How long after the talk's last part a sound still wakes the room.
  pub sound_wake_ms: i64,
  /// The line a talk's note names its speaker by, as a room's line names a sender.
  pub opened_by: String,
  /// The publisher the working session's rows of a talk are kept under.
  pub tag: String,
  pub opening: String,
  /// What a talk's session is told where nobody has spoken after a part told with more to come.
  pub rested: String,
  /// How long a send waits for words still being heard in its talk.
  pub hearing_wait_ms: u64,
  /// How long a line said aloud and not heard sounding may still be taken back by newer words.
  pub unsounded_within_ms: u64,
  /// How many lines in a row newer words take back before one is let stand.
  pub withdrawn_limit: u32,
  /// What a talk's session is told of its line taken back.
  pub withdrawn: String,
  /// How long after a line was said it may still be told as heard.
  pub sounded_within_ms: i64,
  /// `{room}` the chat.
  pub own_session: String,
  pub again: String,
  pub exchange_on: String,
  pub exchange_off: String,
  pub rules: String,
  pub lines_head: String,
  pub since_head: String,
  pub note_head: String,
  /// What a talk's session is told as the room's note is renewed during the talk, `{note}` the note.
  pub note_renewed: String,
  pub summary_ask: String,
  /// `{summary}` the talk session's words.
  pub summary_row: String,
  /// The line under a summary for the sounds no part took up, with `{sounds}` each as `summary_sound` words it.
  pub summary_sounds: String,
  /// One of them, with `{names}` its labels and `{id}` its message.
  pub summary_sound: String,
  /// `{lines}` the talk's lines.
  pub lines_row: String,
  pub report_row: String,
  pub report_asked: String,
  /// `{room}` the chat, `{how}` the send and `{text}` its words.
  pub handed_down: String,
  /// `{room}` the chat.
  pub handed_down_line: String,
  /// `{room}` the chat, `{what}` what was sent and `{text}` its caption.
  pub handed_sent: String,
  /// `{state}`, `{room}` and `{tools}` of the working session's send.
  pub work_now: String,
  pub work_idle: String,
  pub work_elsewhere: String,
  /// How long the running jobs are waited for.
  pub work_jobs_wait_ms: u64,
  /// `{jobs}` the running jobs.
  pub work_jobs: String,
  pub work_jobs_unread: String,
  /// `{asked}` what the talk handed over.
  pub work_handed: String,
}

/// What the `brief` tool answers with: the briefing the engine took for a message, a full reading the line
/// already has, and a summary not made while the voice briefing is switched off.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Brief {
  /// The line answered once the engine took the briefing: `{kind}`, `{id}` the engine's number and `{message}`
  /// the line's number in the room.
  pub made: String,
  /// The line answered where a line already has a full reading: `{message}` the line and `{id}` its briefing.
  pub standing: String,
  /// The line answered where a summary was asked while the whole switch stands off: `{message}` the line.
  pub off: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reads {
  pub range: String,
  pub one: String,
  pub span: String,
}

/// The head every line a session reads opens with, as the grammar of docs/messages.md, 「The line grammar」 states.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
  /// The offset from UTC, in minutes, the time of every line is shown at, whatever zone the machine is in.
  pub utc_offset_minutes: i64,
  /// How the time is written, as a chrono format string, and the bracketed field it stands in, `{at}` the time.
  pub time_format: String,
  /// How the end a sentence names is written where it falls in another year than the one it is said in.
  pub dated_time_format: String,
  pub time: String,
  /// How the time of a part said in a live talk is written.
  pub live_time_format: String,
  /// What the words' own later lines are indented with.
  pub indent: String,
  /// The separator between a line's head and its words.
  pub colon: String,
}

/// One message's line: its head fields and the notes under its words.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shape {
  /// The head of a message's line: `{chat}`, `{voice}` the voice mark or nothing, `{user}` and `{message}`.
  pub head: String,
  /// The fields that follow the head where the message carries them: `{id}` the message it replies to and
  /// `{seconds}` the length of a voice message.
  pub reply: String,
  pub audio: String,
  /// The mark of words said aloud and written down by machine.
  pub voice: String,
  /// The fields of a part said in a live talk: that it was one, `{seconds}` the silence before it, and that its
  /// speaker had not finished.
  pub live: String,
  pub after: String,
  pub more: String,
  /// The note of a part said over the agent's voice: `{id}` the message and `{seconds}` how far it was heard.
  pub cut: String,
  /// The sender a line names where neither the message nor the agent's record names one.
  pub unknown: String,
  pub album: String,
  pub album_pictures: String,
  pub image_attached_blind: String,
  pub image_attached_gone: String,
  pub image_not_stored: String,
  pub image_attached: String,
  pub voice_empty: String,
  pub voice_failed: String,
  /// Who a voice message's voice sounded like, with `{name}` the shown name; recognised by voice only.
  pub voice_heard_as: String,
  /// The line of a live talk's sound, with `{names}` its labels.
  pub sound: String,
  /// The note under a part of a sound heard before it, with `{names}` its labels and `{id}` its message.
  pub sound_before: String,
  /// A voice message's unrecognised voice, with `{number}` its number within the talk.
  pub voice_heard_unknown: String,
  /// A voice message's voice still being told apart, with `{number}` its number within the talk.
  pub voice_heard_telling: String,
  pub file_saved: String,
  pub file_not_stored: String,
  /// The note of a small emoticon set among a message's words, with `{path}` its picture.
  pub emoticon_attached: String,
  pub quote_limit: usize,
  pub quote_cut: String,
  pub quoted_passage: String,
}

/// How the conversations keep time.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Conversation {
  pub queue_ms: u64,
  pub window_seconds: i64,
  pub stalled_seconds: i64,
  pub stalled_look_seconds: u64,
}

/// The answer one room sent back to another, as a quiet instruction: its tag and its words, `{chat}` the room that
/// answered and `{answer}` what it said.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Relay {
  pub tag: String,
  pub answer: String,
}

/// The line a round carries for a watched sender's words: its tag and its words, `{id}` the watch, `{room}` and
/// `{person}` whom it watches, and `{asked}`, `{awaited}`, `{why}` and `{then}` what it was opened with.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnswerWatch {
  pub tag: String,
  pub line: String,
}

/// A send asked outside its agent's own round, handed to the room's supervisor as an order: who handed it, each
/// act's words, the order around them and what the asker is answered with.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Handed {
  pub sort: String,
  /// The tag the handed words carry, and the line around them, `{who}` who handed them and `{asked}` what was
  /// asked.
  pub tag: String,
  pub line: String,
  pub job: String,
  pub agent: String,
  /// How an agent's own round names itself when its words are handed to another room: `{agent}` the agent and
  /// `{room}` the room its round works in.
  pub round: String,
  pub nobody: String,
  pub through: String,
  pub said: String,
  /// What a `speak` handed as an order says of its words: `{emotion}` the emotion they are said with and
  /// `{text}` the words.
  pub said_aloud: String,
  pub spoken: String,
  pub spoken_words: String,
  pub relay_dropped: String,
  pub act: String,
  pub reply_to: String,
  pub answer_wanted: String,
  pub via: String,
  pub answered: String,
}

/// What a send of the agent's own round into a room it answers is answered with once its words went out.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Said {
  /// The line the asker is answered with: `{room}` the room the words went into, `{id}` the number the room keeps
  /// them under.
  pub line: String,
}

/// The continuation a round whose send was cut is carried on with: the tag its line stands under, its words with
/// the moment and the cause, and the words the rest is named by.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cut {
  pub tag: String,
  pub line: String,
  pub rest: String,
}

/// How often a working round is offered the words that came for its room, and how long it is offered none after
/// the agency refused a push.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pushing {
  pub look_ms: u64,
}

/// When a working round's send is held for words its program has not read: the holds in a row for new words, how
/// long told words hold again, and how long a push under way and the agency's answer are waited for.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unread {
  pub limit: u32,
  pub again_ms: i64,
  pub settle_ms: u64,
  pub ask_ms: u64,
}

/// How a send cut from the round that follows it is re-attached to: the wait between two tries while the agency
/// answers nothing, how long the round keeps trying before it fails, and how long one of its calls is waited on.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attach {
  pub pace_ms: u64,
  pub reattach_ms: u64,
  pub answer_ms: u64,
}

/// How a round's message is put into its room: how many times its send is tried before the round fails, and the
/// wait between two tries.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Send {
  pub tries: u64,
  pub gap_ms: u64,
}

/// How often a working round's picture is published where only its counts changed.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Progress {
  pub gap_ms: u64,
}

/// The thinking block the picture of a round working in the owner's private chat carries: the most characters of
/// the block carried, an ellipsis marking the cut.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Thinking {
  pub ceiling_chars: usize,
}

/// The instruction pass's clock, its pacing, how many failures the agency answered a row goes through before it
/// is let go, the fields of a row's line, and what a row for a room whose registration is gone opens with in the
/// owner's private chat, `{room}` the room's number.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Instructions {
  pub tick_seconds: u64,
  pub watch_ms: u64,
  pub cold_wake_gap_ms: i64,
  pub failure_limit: i64,
  /// How many minutes a row let go as failed keeps a row of the same agent, room, publisher, kind, sort, events,
  /// run and words from being queued again.
  pub repeat_minutes: i64,
  pub room_removed: String,
  /// The fields of a quiet instruction's line (docs/messages.md, 「The line grammar」): the publisher's tag, the room
  /// it is for where that is not the agent's own private room and `[again]` where it was handed before.
  pub tag: String,
  pub room: String,
  pub again: String,
  /// The publisher a row is shown as where it carries none and its kind names none.
  pub unknown_publisher: String,
}

/// The words a restart left unread, read back at the start: how long the start settles first, and the while within
/// which an unread line still wakes an agent.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Backlog {
  pub settle_ms: u64,
  pub within_minutes: i64,
}

/// How often a room being answered is shown typing again.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Typing {
  pub every_ms: u64,
}

/// The clocks of the loop told to the rooms.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Loops {
  pub told_gap_ms: u64,
  pub typed_poll_ms: u64,
  pub typed_wait_ms: u64,
  pub tools: ToolStates,
}

/// The tools whose calls name the state a loop is told in, each by its lowercased name; a tool in none is told as
/// a tool.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolStates {
  pub command: Vec<String>,
  pub reading: Vec<String>,
  pub editing: Vec<String>,
  pub searching: Vec<String>,
  pub web: Vec<String>,
}

/// A line typed into the default answerer's program: the tag its line stands under.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Typed {
  pub tag: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatRound {
  pub live_lane: LiveLane,
  pub recent_messages: u64,
  pub archived_messages: u64,
  pub voice: Voice,
  pub brief: Brief,
  pub reads: Reads,
  pub line: Line,
  pub shape: Shape,
  pub conversation: Conversation,
  pub relay: Relay,
  pub answer_watch: AnswerWatch,
  pub handed: Handed,
  pub said: Said,
  pub cut: Cut,
  pub pushing: Pushing,
  pub unread: Unread,
  pub attach: Attach,
  pub send: Send,
  pub progress: Progress,
  pub thinking: Thinking,
  pub typing: Typing,
  pub loops: Loops,
  pub instructions: Instructions,
  pub backlog: Backlog,
  pub typed: Typed,
  pub situation: Situation,
  pub voice_print: VoicePrint,
  pub language: LanguageTold,
  pub room_brief: RoomBriefTold,
}

/// The line that tells a session its room's brief.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoomBriefTold {
  pub tag: String,
}

/// The line that tells a session its output languages.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LanguageTold {
  pub tag: String,
  /// The line: `{message}`, `{voice}` and `{briefing}` each `named` or `free`.
  pub told: String,
  /// A kind held to the language `{name}`.
  pub named: String,
  /// A kind held to none.
  pub free: String,
}

/// A voice claimed in a live talk.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoicePrint {
  /// The consent version a spoken claim stands for at the voice engine.
  pub spoken_claim_consent: String,
  /// The most utterances of one voice a talk holds to be learned with a claim.
  pub kept_utterances: usize,
  /// The fact the brain keeps of a claim, `{name}` the person and `{key}` the print.
  pub link_fact: String,
}

/// The room's situation note, updated by one send before the supervisor's judgement.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Situation {
  pub ceiling_chars: usize,
  /// The most messages between the note's mark and the newest before the update reads the newest this many alone;
  /// 0 reads every message since the mark.
  pub gap_messages: usize,
  /// How long after a working round a room's note is renewed for live talks.
  pub renew_wait_ms: u64,
  /// The tag the note send's line stands under, and its words, `{room}` the room the note is of and `{ceiling}`
  /// the ceiling.
  pub tag: String,
  pub line: String,
  pub cut: String,
  /// A first-person claim in the room's language that a reply, fix, attachment or send happened.
  pub claim: String,
}

crate::part!(pub CHAT_ROUND: ChatRound = "chat-round.toml");

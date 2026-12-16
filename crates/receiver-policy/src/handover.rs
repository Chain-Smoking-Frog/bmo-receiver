//! What passes from a closed session to the one that replaces it (docs/unified-bmo.md, 「Replacing the
//! session」): the instruction the closing session writes its handoff file by, how much of the old conversation a
//! transcript keeps, and the lines the new session's first round opens with.

use serde::Deserialize;

/// The line an answer is kept in a transcript by.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transcript {
  pub answer: String,
}

/// The lines of a replacement: the tag they stand under, the one asking the closing session for its handoff file
/// (`{path}`), the one asking a session about to be folded to consolidate its brain, the one asking a session
/// about to be closed clean, and the three a new session's first round opens on: where a handoff file stands
/// (`{path}`), where only the transcript does, and where nothing was recovered.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Notes {
  pub tag: String,
  pub ask: String,
  pub consolidate: String,
  pub clean: String,
  pub handed: String,
  pub carried: String,
  pub lost: String,
}

/// The kind of the notice the owner is queued where nothing of a replaced session could be carried over.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LostNotice {
  pub kind: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Handover {
  /// How much of an old conversation a transcript keeps, in UTF-16 units.
  pub transcript_tail_chars: usize,
  /// What a room's own speaker is named in a transcript.
  pub room_speaker: String,
  /// The span within which a handoff asked again for the same agent is not asked of its session, in minutes.
  pub again_minutes: i64,
  /// The folder under the data root an agent's handoffs are kept in, `{agent}` its name.
  pub folder: String,
  /// The name the newest handoff is copied to.
  pub latest: String,
  pub transcript: Transcript,
  pub chat: Notes,
  pub lost_notice: LostNotice,
}

crate::part!(pub HANDOVER: Handover = "handover.toml");

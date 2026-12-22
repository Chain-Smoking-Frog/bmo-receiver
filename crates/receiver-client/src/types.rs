//! Every body and member of the receiver's fixed API (`docs/api.md`), in the common wire format: camelCase keys,
//! epoch milliseconds, signed 64-bit ids, one page of items and more. A route's request and its answer are each a
//! type here, so the OpenAPI document and the Rust client are both written from these.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `GET /health`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Health {
  pub ready: bool,
  pub reason: Option<String>,
  pub version: String,
}

/// `GET /owner`: the owner as a sender, the number every road knows him by, and every sender of his.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Owner {
  pub sender: i64,
  /// His number first, then the other senders linked to his account.
  pub senders: Vec<i64>,
}

/// `GET /accounts/{account}/private-room` and `GET /senders/{sender}/private-room`: a person's account and the
/// private room that account keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PrivateRoom {
  pub account: Option<i64>,
  pub room: i64,
}

/// One room, as the room list and one room's read answer it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Room {
  pub id: i64,
  pub title: Option<String>,
  pub message_count: i64,
  /// Epoch milliseconds; null where the room holds no message.
  pub last_message_at: Option<i64>,
  pub pinned: bool,
  /// The people that have stood as a sender in the room.
  pub senders: Vec<i64>,
  /// The supervisors the room names to answer it, in name order; empty where it names none and the default
  /// answerer answers it.
  pub supervisors: Vec<String>,
  pub registered: bool,
  /// Whether the room stands on the listen list, the rooms the owner allowed with his allow command and has not
  /// denied since.
  pub listened: bool,
  /// The room where work filed from this one is told: the room itself while its registration stands, null once it
  /// is gone, since a removed room's work goes to the private room of the account it belongs to.
  pub work_room: Option<i64>,
  /// Whether the room was added from a chat service.
  #[serde(default)]
  pub added: bool,
  /// The account whose private room this is: a BMO's own room on the record, or a person's one-to-one; null for
  /// every other room, a group room every other member has left among them.
  pub private_of: Option<i64>,
  /// Whether the room is a private room whose account is not known yet, so no account writes in it.
  pub sealed: bool,
  /// Whether the room holds one person and one supervisor, a private room among them: the room a console shows
  /// as a one-to-one.
  #[serde(default)]
  pub person_and_supervisor: bool,
  /// Whether the room keeps a program of its own, its supervisors' rounds there going on a lane and a session of
  /// the room's own.
  #[serde(default)]
  pub own_program: bool,
  /// Whether the room stands on the console's room list; a room left off it belongs to another unit's screen.
  #[serde(default = "on_the_list")]
  pub listed: bool,
  /// Whether an agent's words may go out in a person's own messenger account in the room, its avatar switch.
  #[serde(default)]
  pub avatar_mode: bool,
  /// The room's brief, null where it has none.
  #[serde(default)]
  pub brief: Option<String>,
  /// The two people the room's last kept member list holds, where it holds exactly two, each with a sender
  /// number; null for a room of any other count or whose members were never kept. It is read off the store alone,
  /// so it names who a one-to-one is between and never asks the chat service.
  #[serde(default)]
  pub pair: Option<[i64; 2]>,
  /// Whether the room is one shared with other servers, which no server hosts.
  #[serde(default)]
  pub federated: bool,
  /// The unit that holds the room and alone removes it; null where no unit holds it.
  #[serde(default)]
  pub holder: Option<String>,
}

// A room in an answer that predates the field is listed.
fn on_the_list() -> bool {
  true
}

/// `POST /rooms`: a room to add, on a chat service by its key, as that service numbers it, under a title where one is
/// named.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AddRoom {
  pub provider: String,
  pub room_id: i64,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub title: Option<String>,
  /// The person's account the room is added through, whose messenger account's room it is.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account_id: Option<i64>,
}

/// `POST /rooms`: a conversation a chat service starts, a one-to-one with `contact_id` or a group of
/// `contact_ids` under `title`, in the account `account_id` names, added as the room it comes to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StartRoom {
  pub provider: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub contact_id: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub contact_ids: Option<Vec<i64>>,
  /// The room's title; a group's, which a group needs.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub title: Option<String>,
  /// The account the conversation is started in; unnamed, the service's own.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account_id: Option<i64>,
}

/// `POST /rooms` with no chat service: an agent room on the record alone, answered by `supervisors`, its first
/// member the account `opened_by` names where one opens it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentRoom {
  pub title: String,
  pub supervisors: Vec<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub opened_by: Option<i64>,
  /// Whether the room stands on the console's room list; unnamed, it does.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub listed: Option<bool>,
}

/// The body of `POST /rooms`: a room of a chat service's account, a conversation the service starts, or an agent
/// room on the record alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum RoomAddition {
  Room(AddRoom),
  Start(StartRoom),
  Agent(AgentRoom),
}

/// A room a provider's account is in, as the provider answers it, with whether the receiver holds it and whether it
/// added it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountRoom {
  pub id: i64,
  pub title: Option<String>,
  /// The one person of a one-to-one with the account.
  pub private_to: Option<i64>,
  /// Whether the receiver holds the room: one added, one it keeps a message of, or one kept as an account's private room; a title alone is not held.
  #[serde(default)]
  pub held: bool,
  /// Whether the receiver added the room.
  #[serde(default)]
  pub added: bool,
  /// The room's own keeping choice; null where it follows its service's (docs/receiver.md, 「Keeping a room never
  /// added」).
  #[serde(default)]
  pub keep: Option<bool>,
}

/// Whether a chat service's rooms that stand on no list are kept (docs/receiver.md, 「Keeping a room never added」).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ServiceKeeping {
  pub keep: bool,
}

/// A room's own keeping choice over its service's: null where it follows its service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomKeeping {
  pub keep: Option<bool>,
}

/// Whether a room keeps a program of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnProgram {
  pub own_program: bool,
}

/// Whether a room stands on the console's room list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
  pub listed: bool,
}

/// The unit that holds a room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Holder {
  pub holder: String,
}

/// A room's avatar switch: whether an agent's words may go out in a person's own messenger account there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AvatarMode {
  pub avatar_mode: bool,
}

/// A room's brief: null where it has none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomBrief {
  pub brief: Option<String>,
}

/// A contact of a provider's account, as the provider answers it, with whether the receiver holds the one-to-one
/// the account has with it and whether it added that room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountContact {
  pub id: i64,
  pub name: String,
  /// `person` or `bot`.
  pub kind: String,
  /// The one-to-one the account already has with the contact.
  pub room_id: Option<i64>,
  pub held: bool,
  #[serde(default)]
  pub added: bool,
}

/// A room's name alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomTitle {
  pub title: Option<String>,
}

/// One agent answering a room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Answerer {
  pub agent_name: String,
  /// Whether it is the supervisor the receiver's default answerer setting names.
  pub default_answerer: bool,
  /// Whether the room names it.
  pub named: bool,
  /// Whether one of its accounts is a member of the room.
  pub by_account: bool,
  /// Whether it answers there, or the room turned it off.
  pub on: bool,
  /// The account its words go out in there: `own-account`, `owner-account`, or `record` in a room on the record
  /// alone, where they stand under the agent's own number.
  pub voice: String,
}

/// Why an agent with no account of its own in a room cannot answer it in the owner's account there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnerVoice {
  /// `owner-voice-inactive`: the chat service's `human-avatar` mode does not stand active; `room-read-only`: its
  /// answer for the room states modes without it; `avatar-off`: the service allows it and the room's avatar switch
  /// is off.
  pub code: String,
  /// The chat service's key.
  pub provider: String,
  /// The chat service's label.
  pub label: String,
  /// The service's own reason, where it gave one.
  #[serde(default)]
  pub reason: Option<String>,
}

/// `GET /rooms/{roomId}/answerers`: the room's default answerer, its voice, every agent answering it, and whether an
/// agent with no account of its own in the room can answer it in the owner's account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Answerers {
  pub default: String,
  pub voice: String,
  pub items: Vec<Answerer>,
  pub more: bool,
  /// Null where such an agent answers in the owner's account, else why it cannot.
  #[serde(default)]
  pub owner_voice: Option<OwnerVoice>,
}

/// Every room with its agents answering it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomAnswerers {
  pub room: i64,
  pub agents: Vec<String>,
}

/// A file a message carried, as the record kept it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct KeptFile {
  pub kind: String,
  pub source: String,
  pub stored_path: Option<String>,
  pub summary: Option<String>,
  /// Epoch milliseconds.
  pub collected_at: i64,
}

/// One message, wherever it is answered.
/// A reaction the signed-in person puts on a message, by its emoji.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Reacting {
  pub emoji: String,
  /// The account the act is for where the console acts for one; refused in another account's private room.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account: Option<i64>,
}

/// A pin the signed-in person sets on a message, or takes off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Pinning {
  pub on: bool,
  /// The account the act is for where the console acts for one; refused in another account's private room.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account: Option<i64>,
}

/// The new words of the signed-in person's own message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Editing {
  pub text: String,
  /// The account the act is for where the console acts for one; refused in another account's private room.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account: Option<i64>,
}

/// `PUT /rooms/{roomId}/messages/{messageId}/speaker`: the agent a kept line standing under its own number in the
/// room is to be filed as.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChangeSpeaker {
  pub agent_name: String,
}

/// A sticker of the record's set, by its emoji, as the set lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Sticker {
  pub emoji: String,
}

/// A sticker of the record's set the signed-in person sends, by its emoji.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StickerSend {
  pub emoji: String,
  /// The account the act is for where the console acts for one; refused in another account's private room.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account: Option<i64>,
}

/// The stickers the record keeps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Stickers {
  pub items: Vec<Sticker>,
}

/// The messages of a room carrying a phrase, oldest first, each by its number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MessageHits {
  pub items: Vec<i64>,
}

/// A room's pinned messages, newest pin first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Pins {
  pub items: Vec<Message>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Message {
  pub id: i64,
  pub room: i64,
  pub sender_id: Option<i64>,
  pub sender_name: String,
  /// Epoch milliseconds.
  pub sent_at: i64,
  pub text: String,
  pub image_path: Option<String>,
  /// Every picture the record keeps of the message, its first as `imagePath` names it and an album's later
  /// pictures kept beside it, in their order; empty where it keeps none.
  #[serde(default)]
  pub pictures: Vec<String>,
  /// How many pictures the album the message went out in holds, every picture of every message of it counted;
  /// on a message in no album, how many it holds itself where that is more than one; null on any other.
  #[serde(default)]
  pub album_pictures: Option<i64>,
  pub reply_to_message_id: Option<i64>,
  /// The part of the answered message the reply quotes, where its sender chose it; null for a reply to the whole
  /// message.
  #[serde(default)]
  pub quoted_passage: Option<String>,
  pub answer_seconds: Option<i64>,
  pub round: Option<String>,
  pub album: Option<i64>,
  pub via: Option<String>,
  /// The person's account whose messenger account carried the line in, where a chat service read the room
  /// through that person's own account; null for every line a service read through its own account
  /// (`docs/receiver.md`, 「A room read through a person's account」).
  #[serde(default)]
  pub reader_account: Option<i64>,
  /// The registration name of the agent whose words these are, the one mark of whose a line is: set on every line
  /// the receiver kept as an agent's, whichever road or number carried it, and null on a person's line, even one
  /// under the same number as the agent's (`docs/messages.md`, 「The archive」).
  pub agent_name: Option<String>,
  /// The voice the send went out in (`bot-account`, `human-avatar`, `human-reader`), set beside `agentName` and
  /// null on a message that came in from a provider.
  pub voice: Option<String>,
  /// `sticker` for a sticker kept on the record, `thinking` for a thinking block a record holds as a message,
  /// `fixed-line` for a fixed line the receiver said into the room itself and for a line a chat service handed
  /// over, null for any other message.
  #[serde(default)]
  pub kind: Option<String>,
  /// On a message of kind `fixed-line`, the line it was said from; null on any other.
  #[serde(default)]
  pub line: Option<KeptFixedLine>,
  /// The place the message shares; null where it shares none.
  #[serde(default)]
  pub place: Option<KeptPlace>,
  /// When the record kept an edit of the message, in epoch milliseconds.
  #[serde(default)]
  pub edited_at: Option<i64>,
  /// When the record kept the message's delete, its words cleared, in epoch milliseconds.
  #[serde(default)]
  pub deleted_at: Option<i64>,
  /// When the record kept the message pinned, in epoch milliseconds; null where it stands unpinned.
  #[serde(default)]
  pub pinned_at: Option<i64>,
  /// The reactions the record keeps on the message, in the order they were put there.
  #[serde(default)]
  pub reactions: Vec<Reaction>,
  /// Where a copy the owner forwarded came from: the room, the message and who said it; null on any other message.
  #[serde(default)]
  pub forwarded_from: Option<ForwardedFrom>,
  /// The room's situation note as the round that judged this message read it; null on a message no round judged
  /// under one.
  #[serde(default)]
  pub situation: Option<Situation>,
  /// The words heard in a voice note; null on any other message and on one whose recording could not be heard.
  #[serde(default)]
  pub transcript: Option<String>,
  /// How long a voice note's recording ran, in seconds; null on any other message.
  #[serde(default)]
  pub voice_seconds: Option<f64>,
  /// Whether a voice note was heard (`heard`) or could not be (`failed`); null on any other message.
  #[serde(default)]
  pub voice_state: Option<String>,
  /// Whether the message's file is on its way (`gathering`) or cannot arrive (`failed`); null on any other message.
  #[serde(default)]
  pub file_state: Option<String>,
  pub files: Vec<KeptFile>,
  /// The chat services a message said on this side did not go to, each with why; empty on any other message.
  #[serde(default)]
  pub undelivered: Vec<NotCarried>,
  /// How many people other than its sender have read the message, every read teller of its room counted together —
  /// the chat services that tell reads, or the receiver's own mark where the room is one account's private room;
  /// null where none told a count, as on a room whose tellers tell no reads.
  #[serde(default)]
  pub read_count: Option<i64>,
  /// The chat services that did not carry an act on this message, each a `NotCarried`: it stands on the answer of
  /// an act alone, and where there is nothing to name the field is left out.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub not_carried: Option<Vec<NotCarried>>,
}

/// A fixed line as a message keeps it: its code and the fields it carries, as the receiver's `docs/codes.md`,
/// 「Fixed lines」, names them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KeptFixedLine {
  pub code: String,
  pub fields: serde_json::Map<String, Value>,
}

/// A place a message shares.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KeptPlace {
  pub latitude: f64,
  pub longitude: f64,
  /// The sender shares where they are as they move.
  pub live: bool,
  /// The place's name, where the chat service names it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub title: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub address: Option<String>,
}

/// One chat service that did not carry a message or an act on one: its key, empty where no road of the room carries
/// words, the `reason` it did not go there (`no-copy` where the service holds no number for the message, `no-service`
/// where the room's list names a provider no chat service stands under, `no-voice` where the service has no voice to
/// say the words in, `no-road` where no road carries the room, `refused` where the service turned it down in every
/// voice it has for the room), the refusal's `code`, one of the chat protocol's, `unreached` where the service did
/// not answer or `partly` where it took the message and left files of it out, its own `detail` sentence where it gave
/// one — which is for the log and never shown — and the `files` it did not take, each named and measured.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NotCarried {
  pub provider: String,
  pub reason: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub code: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub detail: Option<String>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub files: Vec<UnsentFile>,
  /// On a message's `undelivered` alone: `waiting` to be tried again, `sending` now, or `held` for its writer.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub state: Option<String>,
  /// The send got no answer, so the service may hold the message all the same.
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub unsure: bool,
  /// Its writer may send it again (`POST /rooms/{roomId}/messages/{messageId}/resends`).
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub resend: bool,
}

/// One file of a message that a chat service did not take: the name the person wrote for it and the file's
/// `bytes` where the receiver has them. A bound a service keeps to itself is never stood here, since no service
/// tells the receiver what it holds a file to: where the reason is a size, the refusal's `code` says so and the
/// screen says the file and what it measured. A screen words these in its own language; the numbers stand as
/// they are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UnsentFile {
  pub name: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub bytes: Option<u64>,
}

/// A room's situation note as one round read it: its text and whether that round wrote it afresh.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Situation {
  pub text: String,
  pub changed: bool,
}

/// A room's situation note as it stands, with when it last changed in epoch milliseconds; both null where the room
/// has no note yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomSituation {
  pub text: Option<String>,
  pub updated_at: Option<i64>,
}

/// The message a forwarded copy stands for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ForwardedFrom {
  pub room: i64,
  pub message_id: i64,
  pub sender_name: String,
}

/// A message forwarded into another room: the room it goes into, and the account that forwards it with the name it
/// is shown by, where the console forwards for one; the owner's where it names none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Forward {
  pub to: i64,
  /// The forwarding account, whose sender the copy stands under; refused into another account's private room.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account: Option<i64>,
  /// The forwarding account's shown name, else the name its identity last went by.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
}

/// A reaction the record keeps on a message: its emoji and who put it there, an agent's name or a person's number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Reaction {
  pub emoji: String,
  pub by: String,
}

/// What a chat service handed over beside a message, opaque to the receiver.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageMetadata {
  pub metadata: Option<Value>,
}

/// One of a message's files, by its place among them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
  pub place: usize,
  pub kind: String,
  pub name: String,
  #[serde(rename = "type")]
  pub content_type: Option<String>,
  pub size: Option<u64>,
  pub kept: bool,
}

/// `POST /rooms/{roomId}/file-fills`: a pass over a room's placeholder rows, asking its chat service for their
/// files again.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FileFill {
  /// How many rows the pass may ask; null for the policy's default, and never more than its ceiling.
  #[serde(default)]
  pub rows: Option<u32>,
  /// List the rows the pass would ask, and ask nothing.
  #[serde(default)]
  pub dry_run: bool,
}

/// `POST /rooms/{roomId}/line-mends`: a pass over the room's lines the record misfiled as an agent's, taken
/// back from the record alone (`docs/messages.md`, 「The archive」).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LineMend {
  /// Print the list the pass would take and write nothing, files included.
  #[serde(default)]
  pub dry_run: bool,
  /// After the mending, ask what the room was left holding nothing of: each mended row that holds no file, by the
  /// number its delivery there was answered under, and every voice note whose hearing the record says failed.
  #[serde(default)]
  pub fetch_files: bool,
}

/// One misfiled line a pass reached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MendedRow {
  pub message: i64,
  /// Epoch milliseconds.
  pub sent_at: i64,
  /// The person's number the line stands under.
  pub sender: Option<i64>,
  /// The agent taken off the row.
  pub agent: String,
  /// The person's name the row takes: the name the room's record last showed that sender by, else the web
  /// unit's user of it, else the number.
  pub name: String,
  /// Files kept for the row by `fetchFiles`, empty without it and on a dry run.
  pub files: Vec<FilledFile>,
  /// What the road answered for the row's files; null where none were asked or the row needed none.
  pub outcome: Option<FillOutcome>,
  /// The road's own sentence, where it gave one.
  pub reason: Option<String>,
  /// Whether the sender no longer stands as that agent's anywhere and the agent's picture came off the number.
  pub unworn: bool,
}

/// One row of the room that held neither words nor file, filled again from the copy its chat service holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Refilled {
  pub message: i64,
  /// Epoch milliseconds.
  pub sent_at: i64,
  /// Files kept for the row, empty on a dry run and where the road answered none.
  pub files: Vec<FilledFile>,
  /// What the road answered for the row's files; null where the asking never reached it.
  pub outcome: Option<FillOutcome>,
  /// The road's own sentence, where it gave one.
  pub reason: Option<String>,
}

/// One voice note of the room whose hearing the record says failed, taken up again by the same pass.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Reheard {
  pub message: i64,
  /// Epoch milliseconds.
  pub sent_at: i64,
  /// What its row says now: `heard` once the tool gave a transcript, `failed` where it still could not be heard;
  /// null on a dry run, which hears nothing.
  pub state: Option<String>,
  /// How long the recording ran, where the tool read it.
  pub seconds: Option<f64>,
  /// Why it still could not be heard, where it could not.
  pub reason: Option<String>,
}

/// `POST /rooms/{roomId}/line-mends`: the misfiled rows a pass reached, oldest first, the rows it filled with
/// what the room's chat service holds of them, and the voice notes of the room it heard again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LineMends {
  pub room: i64,
  pub dry_run: bool,
  pub rows: Vec<MendedRow>,
  /// The room's rows that held neither words nor file, oldest first, filled from the room's chat service when
  /// files are asked: empty without it.
  #[serde(default)]
  pub refilled: Vec<Refilled>,
  /// The room's voice notes whose hearing the record says failed, oldest first, when files are asked: empty
  /// without it.
  #[serde(default)]
  pub reheard: Vec<Reheard>,
  /// Why the room's road could not be reached while files were asked, where that ended the asking; null
  /// otherwise.
  pub unreached: Option<String>,
}

/// What the chat service answered for one row a pass asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FillOutcome {
  /// Files came back and were kept.
  Filled,
  /// The service answered no file.
  None,
  /// The platform would not give the files.
  Unavailable,
  /// The service refused the ask.
  Refused,
}

impl FillOutcome {
  /// The outcome as the store and the wire name it.
  pub fn as_str(self) -> &'static str {
    match self {
      Self::Filled => "filled",
      Self::None => "none",
      Self::Unavailable => "unavailable",
      Self::Refused => "refused",
    }
  }
}

/// One file a filled row kept: its kind and the bytes the store holds of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FilledFile {
  /// `image` for a picture, else the kind its kept row names.
  pub kind: String,
  pub bytes: u64,
}

/// One row a pass reached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FilledRow {
  pub message: i64,
  /// Epoch milliseconds.
  pub sent_at: i64,
  /// What the service answered; null on a dry run.
  pub outcome: Option<FillOutcome>,
  /// The service's own sentence, where it gave one.
  pub reason: Option<String>,
  pub files: Vec<FilledFile>,
}

/// `POST /rooms/{roomId}/file-fills`: the rows a pass reached, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FileFills {
  pub room: i64,
  pub rows: Vec<FilledRow>,
  /// Why the room's road could not be reached, where that ended the pass; null otherwise.
  pub unreached: Option<String>,
}

/// One picture of a room.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Picture {
  pub id: i64,
  pub album: Option<i64>,
  /// How many pictures the message holds, each served by its place among them.
  pub pictures: u32,
  pub sender_name: String,
  /// Epoch milliseconds.
  pub sent_at: i64,
  pub text: String,
  pub file: Option<PictureFile>,
}

/// The file behind a picture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PictureFile {
  pub name: Option<String>,
  pub bytes: u64,
  #[serde(rename = "type")]
  pub content_type: Option<String>,
}

/// A room's pictures, oldest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Pictures {
  pub items: Vec<Picture>,
  pub more: bool,
  /// How many of the room's pictures stand before the first one answered.
  pub before: i64,
  pub total: i64,
}

/// One profile picture the archive keeps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Avatar {
  /// `room` or `person`.
  pub kind: String,
  pub id: i64,
  /// Epoch milliseconds.
  pub taken_at: i64,
  /// Whether the picture standing under this number is the one set with `PUT /avatars/{kind}/{subject}` rather
  /// than one a chat service handed over.
  pub set: bool,
}

/// The profile pictures kept, oldest taken first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Avatars {
  pub items: Vec<Avatar>,
  pub more: bool,
}

/// The page of pictures asked for.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AvatarQuery {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit: Option<i64>,
}

/// One agent's figures in a room.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentFigure {
  pub agent_name: String,
  pub messages: i64,
  pub last_answer_at: Option<i64>,
  pub session: Option<String>,
  pub label: Option<String>,
  pub last_mode: Option<String>,
  pub last_model: Option<String>,
  pub last_effort: Option<Value>,
  pub session_mode: Option<String>,
  pub model: Option<String>,
  pub context_tokens: Option<Value>,
  pub runs: Option<i64>,
  pub last_run_at: Option<i64>,
  pub week_tokens: Option<i64>,
  pub total_tokens: Option<i64>,
}

/// One speaker among the room's most talkative people.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Speaker {
  pub name: String,
  pub messages: i64,
}

/// A room's figures.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Figures {
  pub room: i64,
  pub messages: i64,
  pub from_people: i64,
  pub speakers: i64,
  pub first_at: Option<i64>,
  pub last_at: Option<i64>,
  pub last_answer_at: Option<i64>,
  pub top: Vec<Speaker>,
  pub by_hour: Vec<i64>,
  pub agents: Vec<AgentFigure>,
}

/// How long the default answerer's window in a room has left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Window {
  pub open_for_ms: i64,
  /// Epoch milliseconds; null where the room never opened one.
  pub closes_at: Option<i64>,
}

/// A chat provider a room may be on: its key, what it is called, the verbs it performs, whether it lists the rooms
/// of its account, as it declares.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Provider {
  pub key: String,
  pub label: String,
  /// Every chat verb it declares it performs, by bmo-chat's names: one provider's own, whatever room it is on.
  #[serde(default)]
  pub can: Vec<String>,
  pub lists_rooms: bool,
  #[serde(default)]
  pub lists_contacts: bool,
  /// Whether it finds people on its platform by name, beyond the contacts of its account.
  #[serde(default)]
  pub finds_people: bool,
  /// Whether it starts a one-to-one with a contact.
  #[serde(default)]
  pub starts_chats: bool,
  /// Whether it starts a group of contacts under a title.
  #[serde(default)]
  pub starts_groups: bool,
  /// The largest file it takes, in bytes, as it declares; null where it declares none.
  #[serde(default)]
  pub file_bytes: Option<u64>,
}

/// The chat providers a room is on, by key in order, whether its list was set rather than read off what the room
/// holds, and the largest file the room takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomProviders {
  pub providers: Vec<String>,
  pub chosen: bool,
  /// The smallest limit any chat service on the list declares; null where none declares one and the room takes a
  /// file of any size.
  #[serde(default)]
  pub file_limit: Option<FileLimit>,
}

/// The largest file a room takes, and the chat service that declares it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FileLimit {
  pub provider: String,
  pub bytes: u64,
}

/// One person in a room, as the room's own chat service lists them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomMember {
  /// The sender number the room's messages carry for the person; null where the service gave the person none.
  pub person: Option<i64>,
  /// What the room calls the person.
  pub name: String,
  /// The person's status line, or null where the service gave none.
  pub status_message: Option<String>,
}

/// The people in a room, as the room's own chat service lists them, whole, beside the moment the service last
/// listed them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomMembers {
  pub members: Vec<RoomMember>,
  /// The moment the chat service last listed this, in epoch milliseconds.
  pub listed_at: i64,
}

/// A member of a room by account: who let it in and when, both null for a private room's own account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomAccount {
  pub account: i64,
  pub added_by: Option<i64>,
  pub added_at: Option<i64>,
}

/// `GET /rooms/{roomId}/accounts`: a room's members by account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RoomAccounts {
  pub accounts: Vec<RoomAccount>,
}

/// Whom a room's reference may reach for a supervisor (`docs/receiver.md`, 「Whether someone outside the company
/// sits in a room」): `internal` where everyone in the room stands in the company of the supervisor's owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Audience {
  Internal,
  External,
}

/// `GET /rooms/{roomId}/audience`: a room's audience for a supervisor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomAudience {
  pub room: i64,
  pub agent: String,
  pub audience: Audience,
}

/// `PUT /rooms/{roomId}/accounts/{account}`: the account letting another in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LetIn {
  pub by: i64,
}

/// `POST /rooms/{roomId}/accounts`: the accounts let in, at least one and each once, and the account letting them in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LetInSeveral {
  pub accounts: Vec<i64>,
  pub by: i64,
}

/// `POST /rooms/{roomId}/accounts`: each account asked as a member as it now stands, and those the call let in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LetInAccounts {
  pub accounts: Vec<RoomAccount>,
  pub let_in: Vec<i64>,
}

/// `POST /rooms/{roomId}/unit-accounts`: the organisation unit whose people are let in, by its number in the web
/// unit, and the account letting them in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LetInUnit {
  pub unit: i64,
  pub by: i64,
}

/// `POST /rooms/{roomId}/unit-accounts`: the unit as the web unit named it then, each of its people as a member of
/// the room as it now stands, and those the call let in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LetInUnitAccounts {
  pub unit: i64,
  pub unit_name: String,
  pub accounts: Vec<RoomAccount>,
  pub let_in: Vec<i64>,
}

/// One of a room member's rights over the room's people, named as a grant route words it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum MemberRight {
  LetIn,
  TakeOut,
}

/// `GET /rooms/{roomId}/accounts/{account}/grants`: one member's rights in the room, and whether the asking account
/// may write them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomMemberGrants {
  pub account: i64,
  pub let_in: bool,
  pub take_out: bool,
  pub may_write: bool,
}

/// `PUT /rooms/{roomId}/accounts/{account}/grants`: the account writing and the one right to grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GrantMemberRight {
  pub by: i64,
  pub right: MemberRight,
}

/// A member's rights as they now stand, answered after a grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MemberGrants {
  pub account: i64,
  pub let_in: bool,
  pub take_out: bool,
}

/// `GET /rooms/{roomId}/accounts/{account}/mutes` and `GET /rooms/{roomId}/members/{person}/mutes`: whether one
/// member is muted in the room, whether a mute may stand on them at all (the owner takes none), and whether the
/// asking account may write mutes there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomMemberMute {
  pub muted: bool,
  pub mutable: bool,
  pub may_write: bool,
}

/// A mute's write: the account writing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MuteMember {
  pub by: i64,
}

/// A member's mute as it stands after a write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MemberMute {
  pub muted: bool,
}

/// `PUT /accounts/{account}/identity`'s body: the name the account's record identity goes by from then, the same
/// field an account's words carry; none names nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AccountNaming {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
}

/// `PUT /accounts/{account}/identity`: an account's record identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountIdentity {
  pub account: i64,
  pub sender: i64,
}

/// `GET /accounts/{account}/rooms`: the rooms an account is a member of in the console.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AccountMemberships {
  pub rooms: Vec<i64>,
}

/// `GET /accounts/{account}/linked-rooms`: the rooms an account's linked messenger identities reach, and those
/// identities as the web unit links them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AccountLinkedRooms {
  /// Each room one of the senders has a message in and each sender's one-to-one the receiver holds, another
  /// account's private room and a sealed room left out.
  pub rooms: Vec<i64>,
  /// The senders the web unit links to the account (`GET /users/{account}/senders`).
  pub senders: Vec<i64>,
}

/// One voice saved for an account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountVoice {
  /// The key the voice engine keeps its print under.
  pub key: String,
  /// The name of the person whose voice it is.
  pub name: String,
  /// How much speech the print holds.
  pub seconds: f64,
  /// When the person consented, in epoch milliseconds.
  pub consented_at: i64,
}

/// `GET /accounts/{account}/voices`: the voices claimed in the account's talks and the account's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AccountVoices {
  pub voices: Vec<AccountVoice>,
}

/// `GET /accounts/{account}/removal` and `GET /org-units/{unit}/removal`: what the removal would take now, by
/// kind, every kind named; an organisation unit's names none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RemovalCounts {
  pub counts: BTreeMap<String, i64>,
}

/// `DELETE /accounts/{account}` and `DELETE /org-units/{unit}`: what the removal took, by kind, every kind named;
/// an organisation unit's names none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RemovalTaken {
  pub removed: BTreeMap<String, i64>,
}

/// `POST /rooms/{roomId}/words`: words an account said in the console, with the name it is shown by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountWords {
  pub account: i64,
  pub name: String,
  pub text: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub reply_to: Option<i64>,
}

/// Whether a person is reachable now: online, busy or not; away, signed in but idle; offline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum PresenceState {
  Online,
  Away,
  Offline,
}

/// `PUT /accounts/{account}/presence`: an account's presence as the console draws it from its tabs; a null state
/// takes the console's word back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountPresence {
  pub state: Option<PresenceState>,
  /// Epoch milliseconds: the last moment a visible tab of the account reported.
  pub last_seen_at: Option<i64>,
}

/// `POST /rooms/{roomId}/typing`: an account writing in a room's box in the console, or no longer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountTyping {
  pub account: i64,
  pub on: bool,
}

/// A room's chat providers set whole: at least one, each once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChooseProviders {
  pub providers: Vec<String>,
}

/// `GET /rooms/{roomId}/registration`: what the receiver holds of a room's registration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomRegistration {
  pub room: i64,
  /// Whether the room was added from a chat service.
  #[serde(default)]
  pub added: bool,
  /// The chat providers the room is on, in order.
  pub providers: Vec<String>,
  /// Whether the list was set rather than read off what the room holds.
  pub chosen: bool,
  /// The agents answering the room.
  pub answerers: Answerers,
  /// Whether every chat service on the room's list reads it in the owner's account alone.
  pub read_only: bool,
  /// The chat services on the list that read the room in the owner's account alone, in list order.
  pub read_only_by: Vec<String>,
}

/// `GET /rooms/{roomId}/leaders`: who leads a room, of the supervisors that answer it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomLeaders {
  pub room: i64,
  /// The accounts that own a supervisor answering the room, each once, in order.
  pub leaders: Vec<i64>,
  /// The organisation units a supervisor answering the room is filed under, each once, in order.
  pub units: Vec<i64>,
}

/// `GET /rooms/{roomId}/archive`: whether a room is archived and locked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomArchive {
  pub room: i64,
  /// When the room was archived, in milliseconds; null while it is open.
  pub archived_at: Option<i64>,
  /// Who archived it; null while it is open.
  pub archived_by: Option<String>,
}

/// `PUT /rooms/{roomId}/archive`: whether a room is to stand archived.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChangeRoomArchive {
  pub archived: bool,
}

/// `PUT /rooms/{roomId}/title`: the name a room on the record alone is to stand under.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChangeRoomTitle {
  pub title: String,
}

/// A room's road.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Road {
  /// The sender number of the one person the room is private to; null for a room of several or one whose person
  /// is not known.
  pub private_to: Option<i64>,
  pub one_to_one: bool,
}

/// The sender an agent's own words stand under in a room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnNumber {
  pub number: Option<i64>,
}

/// Whether a person spoke in a room in a span.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Spoke {
  pub spoke: bool,
}

/// Whether the person is the owner, and whether the owner spoke in the span.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnerSpoke {
  pub owner: bool,
  pub spoke: bool,
}

/// Whether a message's sender is the owner in that room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SenderOwner {
  pub owner: bool,
}

/// One person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Person {
  pub id: i64,
  pub name: Option<String>,
}

/// How many of a room's messages an agent has marked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReadMarkCount {
  pub count: i64,
}

/// A room and how many of its messages an agent has not marked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomReadCount {
  pub room: i64,
  pub count: i64,
}

/// What a delete of an agent's marks let go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Forgotten {
  pub forgotten: i64,
}

/// One notice a room was voiced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
  pub id: i64,
  pub kind: Option<String>,
  pub summary: Option<String>,
  pub text: String,
  /// Epoch milliseconds.
  pub created_at: i64,
}

/// The verbs of the road a send naming `via` goes out on in a room; one provider's own are its `can`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SendVerbs {
  pub items: Vec<String>,
  pub more: bool,
}

/// Whether a text waits for something to happen first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PromiseReading {
  pub waits: bool,
}

/// What an instruction hands a session: a fact, or the words of an order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Said {
  #[serde(default)]
  pub fact: Option<Value>,
  #[serde(default)]
  pub order: Option<String>,
}

/// An instruction queued for an agent's session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct InstructionRequest {
  #[serde(default)]
  pub agent_name: Option<String>,
  #[serde(default)]
  pub room: Option<i64>,
  pub said: Said,
  #[serde(default)]
  pub kind: Option<String>,
  pub sort: String,
  #[serde(default)]
  pub summary: Option<String>,
  /// Whether somebody waits on it: a room reply, the default, or housekeeping.
  #[serde(default)]
  pub cause: Option<InstructionCause>,
  #[serde(default)]
  pub events: Vec<String>,
  /// A record the agent reads and no room hears: a round carrying only such rows sends no message.
  #[serde(default)]
  pub agent_only: bool,
  #[serde(default)]
  pub rides_until: Option<i64>,
  /// Whether it rides its room's rounds for good, opening no round of its own.
  #[serde(default)]
  pub rides_for_good: bool,
  #[serde(default)]
  pub via: Option<String>,
  #[serde(default)]
  pub run: Option<i64>,
  /// The unit or source that published the row, kept with it and named in every round it rides; a row naming none
  /// is read by the first word of its kind.
  #[serde(default)]
  pub publisher: Option<String>,
  /// A fixed line the room hears at once as the service's own as the row is written, its `code` and fields
  /// (docs/codes.md, 「Fixed lines」): those a unit may ask for alone, `supply-closed` and `research-failed`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub line: Option<Value>,
}

/// Whether somebody waits on an instruction (docs/wake.md, 「Quiet instructions」).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum InstructionCause {
  /// It answers something a room or the owner asked or set going, and opens the agent's round by itself, on a
  /// session past its cache lifetime too.
  Reply,
  /// A record for the agent alone that nobody waits on, which waits for a round something else opens where the
  /// session is past its cache lifetime.
  Housekeeping,
}

/// How far an instruction has gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum InstructionState {
  Pending,
  Handed,
  Delivered,
}

/// An instruction and how far it has gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Instruction {
  pub id: i64,
  pub state: InstructionState,
}

/// The id a created member answers with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Created {
  pub id: i64,
}

/// A unit declaring what it holds of a room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomHolder {
  pub address: String,
  #[serde(default)]
  pub holdings: Vec<Holding>,
}

/// One thing a unit holds of a room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Holding {
  pub name: String,
  /// `kept` where the rows stay, `warns` where the unit shows what it answers before the removal.
  pub effect: String,
}

/// A send asked of the receiver.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SendRequest {
  pub asker: Asker,
  /// The tool's name: `say`, `photo`, `file`, `voice`, `react`, `pin`, `sticker` or `random_draw`, `speak`, words
  /// said aloud, or a spoken talk asked by its words.
  pub tool: String,
  pub input: Value,
}

/// Who asks a send.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Asker {
  #[serde(default)]
  pub room: Option<i64>,
  #[serde(default)]
  pub via: Option<String>,
  #[serde(default)]
  pub agent_name: Option<String>,
  /// The moment the asking round took its words, in epoch milliseconds: a round begun at or before its
  /// agent's reset point is refused.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub began: Option<i64>,
  #[serde(default)]
  pub by: Option<String>,
  #[serde(default)]
  pub job: bool,
  /// The command or unit the words come through, which words handed to the room's supervisor name.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub from: Option<String>,
}

/// What a send came to: carried, refused, or handed to the room's supervisor as the order `handed` numbers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SendAnswer {
  pub lines: Vec<String>,
  pub refusal: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub handed: Option<i64>,
}

/// A message of a talk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TalkMessage {
  pub owner: bool,
  pub text: String,
}

/// A handoff the agency asks for ahead of a fresh session it opens for an agent that had one: why, and the room
/// whose session is asked where the agent keeps one in each room, and the room the line is told in; the cause that
/// line names, a `HandoverCause` kind, `other` where none is named, and the account key of the person who asked,
/// where one did. `clean` asks the session to consolidate and close with no handoff, so the fresh session opens on
/// no note; `ask` false asks no session at all and tells the room's line alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HandoffAsked {
  pub reason: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub room: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cause: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub by: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub clean: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub ask: Option<bool>,
}

/// The handoff file a standing session wrote: where it stands and how long it is, in bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HandoffWritten {
  pub path: String,
  pub bytes: u64,
}

/// A handover asked for an agent's one session: why, in the asker's words, for the receiver's journal and the room's
/// line; the room that line goes to, and the account key of the person who asked, where the asking names them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HandoverAsked {
  pub reason: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub room: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub by: Option<i64>,
}

/// A handover written for an agent's one session, which its next round carries out: the agent, and the reason the
/// replacement goes by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HandoverPending {
  pub agent_name: String,
  pub session_reason: String,
}

/// A line another unit asks to be kept in an agent's owner's private room, in that room's record alone: the fixed
/// line, its `code` and its fields, which must be one a unit asks to be kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct KeptLineAsked {
  pub line: serde_json::Value,
}

/// Where a kept line stands: the room it was kept in, and its number there, none where no sentence could be made
/// of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct KeptLine {
  pub room: i64,
  pub message_id: Option<i64>,
}

/// The voice briefing's two switches: the whole briefing, and whether a summary plays by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct VoiceBriefing {
  pub on: bool,
  pub autoplay: bool,
}

/// The owner's private chat's two notice switches: the restart's notices, and the rest's line and its lifting's
/// notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NoticeSwitches {
  pub restart: bool,
  pub rest: bool,
}

/// One notice switch moved, the kind named by the path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NoticeSwitch {
  pub on: bool,
}

/// One of the voice briefing's switches moved: exactly one of the two, as a boolean.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct VoiceBriefingSwitch {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub on: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub autoplay: Option<bool>,
}

/// A line's full reading: `making` while the voice engine speaks it, `ready` once it can be heard, and the
/// engine's briefing, whose sound the engine serves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LineReading {
  pub state: String,
  /// The engine's briefing of the line's full reading.
  pub briefing_id: Option<i64>,
}

/// A talk's topic and what the owner says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Talk {
  /// What the talk is about: `kind` names it, `heading` is its head paragraph and `fields` are the values its
  /// head carries; a caller's own kind needs no code in the receiver.
  pub topic: Value,
  #[serde(default)]
  pub messages: Vec<TalkMessage>,
  pub said: String,
}

/// What a talk's message answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TalkAnswer {
  pub answer: Option<String>,
}

/// A supervisor added with a room of the console's own, on its one road: `provider` and `model`, with `effort`,
/// `thinking` and `answerTokens` where it names them, each the provider's own where it does not.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorRequest {
  pub name: String,
  pub label: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  /// The repository its items go to, one the agency holds.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub repository: Option<String>,
  pub room: String,
  /// A level of the reasoning policy the model takes.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub effort: Option<String>,
  /// `on`, `off`, or none for the provider's own.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub thinking: Option<String>,
  /// The answer ceiling, on the registry's provider.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub answer_tokens: Option<i64>,
  /// The account the supervisor belongs to, whose private room its own room is kept as.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub owner_account: Option<i64>,
}

/// The console room the receiver stood up for a supervisor it added: whether it took back one already standing
/// under the name, and what the owner is told of that.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AddedRoom {
  pub id: i64,
  pub taken_back: bool,
  pub said: Option<Value>,
}

/// `POST /supervisors`: the agency's read of the supervisor, what became of its brain, and its room.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorAdded {
  pub supervisor: Value,
  pub brain: Value,
  pub room: AddedRoom,
}

/// A reset asked of a supervisor: its ranges, whether it only counts, and who asks.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorReset {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub conversation: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub person: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub dry_run: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub by: Option<String>,
}

/// An answer watch as it is opened: the room, the sender the awaited person's lines stand under, what was asked,
/// the answer awaited, why it waits and what the supervisor does then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AnswerWatchRequest {
  pub chat: i64,
  pub person: String,
  pub asked: String,
  pub awaited: String,
  pub why: String,
  pub then: String,
}

/// An answer watch that stands, `made_at` in epoch milliseconds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnswerWatch {
  pub id: i64,
  pub agent: String,
  pub chat: i64,
  pub person: String,
  pub asked: String,
  pub awaited: String,
  pub why: String,
  pub then: String,
  pub made_at: i64,
}

/// What closing an answer watch answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AnswerWatchClosed {
  pub closed: bool,
}

/// One room a supervisor answers: whether the room names it, or names none and it is the default answerer, and
/// whether it answers there alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorRoom {
  pub id: i64,
  pub title: Option<String>,
  pub named: bool,
  pub alone: bool,
}

/// The default answerer setting: the supervisor that answers every room naming none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DefaultAnswerer {
  pub supervisor: String,
}

/// `GET /acting-account`: the account the agent verbs of an agent act as, and whether the relation store names it a
/// platform administrator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ActingAccount {
  /// The agent asked for; a call naming none is refused `no-agent`, so an answer always names one.
  pub supervisor: Option<String>,
  /// The account it acts as: the named agent's own owner account.
  pub account: i64,
  /// Whether the relation store names the account a platform administrator.
  pub administrator: bool,
  /// Whether the round the named supervisor carries now answers this account's own words and nobody else's, which a
  /// tool of the person's own data acts on. Absent for a call naming no supervisor, which stands in no round; a
  /// caller finding it absent reads it as false.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub personal_round: Option<bool>,
  /// The folders that are this account's own ground on this machine: its isolation home, the work folder of
  /// every agent it owns, and the kept files, the pictures and the outbox of every room it stands in.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub folders: Option<Vec<String>>,
}

/// `GET /acting-ground`: whose ground the named agent stands on and which folders are that ground: a supervisor's
/// or an agent's owner account, the organisation unit an agent is filed under, or the account the job running on a
/// worker acts as.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ActingGround {
  /// The agent asked for.
  pub supervisor: String,
  /// The relation store's subject the ground is judged as: `user:<account>` or `unit:<unit>`.
  pub subject: String,
  /// The account the agent acts as; none for a unit's agent.
  pub account: Option<i64>,
  /// The organisation unit the agent acts as; none for an account's.
  pub unit: Option<i64>,
  /// The folders that are that ground on this machine.
  pub folders: Vec<String>,
}

/// Which way an entry into a room goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum EntryAct {
  LetIn,
  TakeOut,
}

/// `GET /rooms/{roomId}/accounts/{account}/entry`: whether the web unit's entry check lets `by` let the account in
/// or take it out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomEntry {
  pub room: i64,
  pub account: i64,
  pub by: i64,
  pub act: EntryAct,
  pub allowed: bool,
}

/// A room's whole list of supervisors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomSupervisors {
  pub supervisors: Vec<String>,
}

/// A room's list of supervisors as a change leaves it, and what the change does to a round of the room running now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomSupervisorsSet {
  pub supervisors: Vec<String>,
  /// `run-to-end` where a round of the room is running: it finishes as it started, and the list holds from the
  /// room's next round; absent where none runs.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub running_work: Option<RunningWork>,
}

/// The branch a change takes for the work running under it (docs/api.md, the rooms' supervisors): the work
/// finishes as it started and the change holds from the next round; the work cannot go on and is taken up again
/// from where it stood; or the work is stopped, on an explicit word or for safety.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum RunningWork {
  RunToEnd,
  GracefulResume,
  Stop,
}

/// One supervisor a room is to name, beside those it names already.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomSupervisor {
  pub supervisor: String,
}

/// Whether a supervisor standing in a room answers there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Answering {
  pub on: bool,
}

/// A supervisor turned off or on in a room, as it now stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnsweringSet {
  pub agent_name: String,
  pub on: bool,
}

/// The pinned order as it now stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PinnedRooms {
  pub room_ids: Vec<i64>,
}

/// A room given another number, as the move stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomMoved {
  pub from_room_id: i64,
  pub to_room_id: i64,
  /// The chat service that told it.
  pub via: String,
  pub asked_at: i64,
  /// When the receiver's own rows moved; null while they have not.
  pub moved_at: Option<i64>,
  /// When it was put back, where it was.
  pub undone_at: Option<i64>,
  /// Why the rows have not moved, in a plain sentence, where something stops them.
  pub stopped: Option<String>,
  /// The units not told of it as it stands now.
  pub owed: Vec<String>,
}

/// Where an old number leads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomLead {
  pub from_room_id: i64,
  pub to_room_id: i64,
  /// The number the message asked about carries in the new room; null where none was asked about.
  pub message_id: Option<i64>,
}

/// The pinned order set whole.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PinRooms {
  pub room_ids: Vec<i64>,
  /// The account pinning; refused where the order pins or unpins another account's private room.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account: Option<i64>,
}

/// One room pinned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PinRoom {
  pub room: i64,
  /// The account the act is for where the console acts for one; refused in another account's private room.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account: Option<i64>,
}

/// What a round settled, without the instructions' text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoundOpening {
  pub round: String,
  pub instructions: Vec<Opening>,
}

/// One quiet instruction a round settled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Opening {
  pub id: i64,
  pub sort: Option<String>,
  pub summary: String,
  /// Epoch milliseconds.
  pub created_at: i64,
}

/// One quiet instruction's whole text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OpeningText {
  pub id: i64,
  pub text: String,
}

/// What a round's sends wrote in the round log, row by row (docs/instruction.md, 「The round log」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoundPipeline {
  pub round: String,
  pub rows: Vec<PipelineRound>,
}

/// One send of a round, or its end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PipelineRound {
  pub id: i64,
  pub agent_name: String,
  /// From 1: the round's own send, then the round's end.
  pub number: i64,
  /// The row's name: `message` for the round's own send, empty for its end.
  pub question: String,
  /// `round` (the round's own send) or `end`.
  pub kind: String,
  pub answer_chars: i64,
  pub changed: bool,
  /// `answered` or `failed` for the send, `message` for the end.
  pub outcome: String,
  pub detail: Option<String>,
  pub answer: Option<String>,
  pub ms: i64,
  /// Epoch milliseconds.
  pub at: i64,
  /// On the end, what the round read from the brain; empty on every other row.
  #[serde(default)]
  pub reads: Vec<RoundRead>,
  /// On the end, the agency session the round's send ran on, null where it ran on none; null on every other row.
  #[serde(default)]
  pub session: Option<String>,
  /// On the end, how many pieces the room's earlier rounds of the same session read in full (`attached` or
  /// `read`), 0 for a session's first round in the room or a round on no session; null on every other row.
  #[serde(default)]
  pub loaded: Option<i64>,
  /// On a send's row whose send spanned more than one round of the agent's program, each of those rounds' answers
  /// in order, the row's answer built from them; empty on every other row.
  #[serde(default)]
  pub versions: Vec<RoundVersion>,
}

/// One answer of the program's rounds a send of the process spanned (docs/instruction.md, 「The round log」).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoundVersion {
  /// That round's answer as it wrote it.
  pub text: String,
  /// What opened that round: `handed`, words handed over (the send's own prompt or words pushed into it), or
  /// `program`, the program on its own (a background task's notice).
  pub opened: String,
}

/// One thing a round read from the brain (docs/instruction.md, 「The round log」).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoundRead {
  pub path: String,
  /// What it holds: the index's words for it where the gate's index lists it, else the name it went in with.
  pub holds: Option<String>,
  /// The brain memory it is, where it is one.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub memory_id: Option<i64>,
  /// `attached` (a piece of the send's core that went in full), `held` (one that went as a mark, the session
  /// holding that version, or a piece the agent read again through the index at a version the session already
  /// held) or `read` (a piece the agent read itself through the index during the round at a version new to it).
  pub how: String,
}

/// The live board: the process's rounds, folds and each room's queued message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Live {
  /// Epoch milliseconds.
  pub at: i64,
  pub rounds: Vec<Value>,
  pub compacting: Vec<Compacting>,
  pub queued: Vec<QueuedMessage>,
}

/// A room whose session is folding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Compacting {
  pub room: i64,
  /// Epoch milliseconds.
  pub since: i64,
}

/// The message a room queued for a round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct QueuedMessage {
  pub room: i64,
  pub message_id: i64,
  /// Epoch milliseconds.
  pub since: i64,
}

/// The event a process beside the receiver publishes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PublishedEvent {
  /// `message.created`, `briefing.created` or `avatars.changed`.
  pub kind: String,
  #[serde(default)]
  pub data: Value,
}

/// What the agency reads from a hook the receiver serves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HookAnswer {
  pub answer: Value,
}

/// What a room's removal took.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Removal {
  pub room: i64,
  pub taken: Value,
  pub cleared: Value,
  pub pictures: Value,
  pub settings: Value,
  pub folders: Value,
  pub holders: Value,
  pub units: Value,
  pub could_not: Value,
}

/// The query of a supervisor's read of a group room's messages.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MemberRead {
  /// The cursor message the reader holds: the page ends just before it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub before: Option<i64>,
  /// The cursor message the reader holds: the page begins just past it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit: Option<i64>,
}

/// The query of a room's message page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageQuery {
  /// The cursor message the reader holds: the page ends just before it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub before: Option<i64>,
  /// The cursor message the reader holds: the page begins just past it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit: Option<i64>,
  /// The agent whose read marks are asked of.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub agent_name: Option<String>,
  /// A moment in epoch milliseconds: only messages sent at or after it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub since: Option<i64>,
  /// The messages an agent has marked, after `after`.
  #[serde(default)]
  pub marked: bool,
  /// The messages an agent has not marked, oldest first.
  #[serde(default)]
  pub unread: bool,
  /// `person`, `agent` or `any`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub by: Option<String>,
  /// `media`, `file`, `music`, `voice` or `link`: only the messages holding that kind, walked by `before`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub holding: Option<String>,
}

/// The query of a room's picture page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PictureQuery {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub at: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub before: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit: Option<i64>,
}

/// The query of a room's notices.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NoticeQuery {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub before: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub kind: Option<String>,
  /// Epoch milliseconds.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub from: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub to: Option<i64>,
}

/// The query of the event stream.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EventsQuery {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub after: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub run: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub kinds: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub room_id: Option<i64>,
}

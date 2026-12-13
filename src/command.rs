//! The nouns this repository's unit command declares to `bmo` (bmo-cli's `docs/api.md`, 「The unit command」;
//! docs/boundary-api.md, 「The unit command」): the sends a shell asks the running receiver for through
//! `POST /sends`, the rooms and their messages, the
//! fair draw made or checked, and an agent's one session asked to hand over once the agent is quiet through
//! `POST /handovers/{agentName}`. Every noun runs on the operations machine, since the receiver, its store and the
//! rooms it answers are that machine's.

use std::io::Read;

use clap::{Args, Subcommand};
use receiver_client::{
  FileFill, FileFills, FillOutcome, HandoverAsked, LineMend, LineMends, ReceiverClient, RoomRegistration,
};
use room_calls::additions;
use room_calls::sends::{
  Act, PhotoInput, Picture, PinInput, RandomDrawInput, ReactInput, SayInput, StickerInput,
};
use serde_json::{Map, Value};

use crate::config::Config;
use crate::tool_env::base_address;
use crate::verbs::draws::{self, Claim, Claimed};
use crate::verbs::{VerbError, asked_sends, messages};
use room_calls::verbs::{self as noun_verbs, Noun, Request, Step};

/// The nouns `bmo` dispatches to this command, each marked `home`: the receiver's rooms, the draws its store
/// keeps and the sessions it hands over are the operations machine's.
pub const NOUNS: [&str; 22] = [
  "room say\thome",
  "room registration\thome",
  "room add\thome",
  "room fill-files\thome",
  "room mend-lines\thome",
  "room list\thome",
  "room show\thome",
  "room set\thome",
  "room remove\thome",
  "room member\thome",
  "room answerer\thome",
  "avatar\thome",
  "notice-switch\thome",
  "default-answerer\thome",
  "message\thome",
  "talk\thome",
  "photo\thome",
  "react\thome",
  "pin\thome",
  "sticker\thome",
  "draw\thome",
  "handoff\thome",
];

/// The words of a room or message noun's step (docs/verbs.md, 「The two roads」): the room and the row where the
/// noun takes them, in that order, then the fields a `set` changes, the list members it adds or removes, and the
/// narrowing of a `list`, each `field=value`, the value read as JSON where it reads as JSON and as text otherwise.
#[derive(Args, Debug)]
#[command(allow_negative_numbers = true)]
pub struct VerbArgs {
  /// The room, where the noun lives in a room, then the row: an account, a supervisor, a message, a switch's
  /// kind or a picture's `<kind>/<subject>`; several accounts for a member added.
  pub words: Vec<String>,
  /// A field set, `field=value`; named again for each field.
  #[arg(long = "set", value_name = "field=value")]
  pub set: Vec<String>,
  /// A member added to a list field, `field=member`.
  #[arg(long = "add", value_name = "field=member")]
  pub add: Vec<String>,
  /// A member removed from a list field, `field=member`.
  #[arg(long = "remove", value_name = "field=member")]
  pub remove: Vec<String>,
  /// What a list is narrowed by, `field=value`.
  #[arg(long = "filter", value_name = "field=value")]
  pub filter: Vec<String>,
  /// A room removed for good; without it the removal only previews what it would take.
  #[arg(long)]
  pub confirm: bool,
}

/// The words of `room say`: the room, the words and who set them off.
#[derive(Args, Debug)]
pub struct SayArgs {
  /// The room; the owner's own chat where none is named.
  #[arg(long)]
  pub chat: Option<i64>,
  /// Who set this off: chat:<chatId> for a chat session, told there what became of the line.
  #[arg(long)]
  pub by: Option<String>,
  /// Asks the room for an answer back, which comes to the chat `--by` names.
  #[arg(long)]
  pub reply: bool,
  /// The message this line replies to, by its number in the room.
  #[arg(long = "reply-to")]
  pub reply_to: Option<i64>,
  /// The words; read from standard input where none are given.
  #[arg(long)]
  pub text: Option<String>,
}

/// The words of `room registration`: one room's registration as the administrator named.
#[derive(Args, Debug)]
pub struct RegistrationArgs {
  /// The room.
  #[arg(long)]
  pub room: i64,
  /// The administrator's name, as the web unit knows it.
  #[arg(long)]
  pub by: String,
}

/// The words of `room fill-files`: one room's placeholder rows asked of its chat service again, a bounded pass.
#[derive(Args, Debug)]
pub struct FillArgs {
  /// The room.
  #[arg(long)]
  pub room: i64,
  /// How many rows the pass may ask; the policy's default where none is named, never past its ceiling.
  #[arg(long)]
  pub rows: Option<u32>,
  /// Print the rows the pass would ask, and ask nothing.
  #[arg(long = "dry-run")]
  pub dry_run: bool,
}

/// The words of `room mend-lines`: one room's lines the record misfiled as an agent's, taken back from the
/// record, their files asked again where wanted.
#[derive(Args, Debug)]
#[command(allow_negative_numbers = true)]
pub struct MendArgs {
  /// The room.
  #[arg(long)]
  pub room: i64,
  /// Print the list the pass would take and write nothing.
  #[arg(long = "dry-run")]
  pub dry_run: bool,
  /// Ask what the room was left holding nothing of again: each mended row that kept no file of the room's chat
  /// service, and every voice note whose hearing the record says failed.
  #[arg(long = "fetch-files")]
  pub fetch_files: bool,
}

/// The words of `room add`: a chat-service room added on the owner's word in the turn, or the
/// rooms and contacts the provider lists where the room is not named exactly.
#[derive(Args, Debug)]
pub struct AddArgs {
  /// The chat service's key.
  #[arg(long)]
  pub provider: String,
  /// The room as the service numbers it.
  #[arg(long = "room-id")]
  pub room_id: Option<i64>,
  /// A contact to start a one-to-one with.
  #[arg(long = "contact-id")]
  pub contact_id: Option<i64>,
  /// The contacts to start a group with, under --title, comma separated.
  #[arg(long = "contact-ids", value_delimiter = ',')]
  pub contact_ids: Option<Vec<i64>>,
  /// The room's title; a group's, which a group needs.
  #[arg(long)]
  pub title: Option<String>,
}

/// The words of `talk`: a line said in a room, or spoken in a voice and sent as a voice note with the words
/// as what it says. The mouth group's first-class verb.
#[derive(Args, Debug)]
pub struct TalkArgs {
  #[command(flatten)]
  pub say: SayArgs,
  /// The trained voice the line is spoken in; the line goes as text where none is named.
  #[arg(long)]
  pub voice: Option<String>,
  /// The spoken words the voice synthesises, the line as a Korean reader says it aloud; the voice engine
  /// derives them from the words where none are given. The words stay what the note says either way.
  #[arg(long, requires = "voice")]
  pub spoken: Option<String>,
}

/// The words of `photo`: one picture or an album, each with the word drawn into it.
#[derive(Args, Debug)]
pub struct PhotoArgs {
  /// The room; the owner's own chat where none is named.
  #[arg(long)]
  pub chat: Option<i64>,
  /// A web address or a file this machine keeps, once for each picture.
  #[arg(long = "url", required = true)]
  pub urls: Vec<String>,
  /// The word drawn into the picture of the same place among the `--url`s.
  #[arg(long = "label")]
  pub labels: Vec<String>,
  /// The caption.
  #[arg(long)]
  pub caption: Option<String>,
}

/// The words of `react`: an emoji put on a message, or `none` to clear it.
#[derive(Args, Debug)]
pub struct ReactArgs {
  #[arg(long)]
  pub chat: i64,
  #[arg(long)]
  pub message: i64,
  /// The emoji, or `none` to clear the agent's own.
  #[arg(long)]
  pub emoji: String,
}

/// The words of `pin`: a message pinned, or unpinned with `--unpin`.
#[derive(Args, Debug)]
pub struct PinArgs {
  #[arg(long)]
  pub chat: i64,
  #[arg(long)]
  pub message: i64,
  #[arg(long)]
  pub unpin: bool,
}

/// The words of `sticker`: one of the deployment's stickers, or the set listed with `--list`.
#[derive(Args, Debug)]
pub struct StickerArgs {
  #[arg(long, required_unless_present = "list")]
  pub chat: Option<i64>,
  #[arg(long, required_unless_present = "list")]
  pub emoji: Option<String>,
  #[arg(long, conflicts_with_all = ["chat", "emoji"])]
  pub list: bool,
}

/// The words of `draw draw`: a draw made in a room, as the tool makes it.
#[derive(Args, Debug)]
pub struct DrawArgs {
  #[arg(long)]
  pub chat: Option<String>,
  /// The request, as the tool's own fields in one JSON object.
  #[arg(long)]
  pub spec: Option<String>,
}

/// The words of `draw verify`: a draw checked by its number, or one checked from its room line alone.
#[derive(Args, Debug)]
pub struct VerifyArgs {
  /// The draw's number, in the store.
  pub draw_id: Option<String>,
  #[arg(long)]
  pub seed: Option<String>,
  #[arg(long)]
  pub draw: Option<String>,
  #[arg(long)]
  pub spec: Option<String>,
  #[arg(long)]
  pub commitment: Option<String>,
  #[arg(long)]
  pub result: Option<String>,
}

/// The verbs of `draw`.
#[derive(Subcommand, Debug)]
pub enum DrawWord {
  /// A draw made in a room, as the tool makes it.
  #[command(allow_negative_numbers = true)]
  Draw(DrawArgs),
  /// A draw checked: out of the store by its number, or out of what its room line published alone.
  #[command(allow_negative_numbers = true)]
  Verify(VerifyArgs),
}

/// The words of `handoff`: the agent whose one session hands over at its next turn, and why.
#[derive(Args, Debug)]
pub struct HandoffArgs {
  /// The agent whose session hands over.
  pub agent: String,
  /// Why the session hands over, in a short English sentence for the receiver's journal.
  #[arg(long)]
  pub reason: String,
}

/// The words given, or those on standard input where none are.
pub(crate) fn words(text: Option<String>) -> Result<String, VerbError> {
  match text {
    Some(text) => Ok(text),
    None => {
      let mut read = String::new();

      std::io::stdin().read_to_string(&mut read).map_err(|why| {
        VerbError::Refused(format!("the words could not be read from standard input: {why}"))
      })?;

      Ok(read)
    }
  }
}

/// `room say`: a line said in a room through `POST /sends`, by a run of its own the receiver starts.
pub async fn room_say(
  config: &Config,
  via: Option<String>,
  args: SayArgs,
) -> Result<Vec<String>, VerbError> {
  let chat = args.chat.unwrap_or(config.owner);
  let asker = asked_sends::shell_asker(chat, via, args.by, "room say");
  let input = SayInput {
    chat: None,
    via: None,
    text: words(args.text)?,
    reply: args.reply,
    reply_to: args.reply_to,
  };

  asked_sends::ask(&config.data_root, asker, Act::Say(input)).await
}

// The key a verb's call goes under first: the agency's in an agent's turn, the command line's in a shell standing
// in no turn.
fn turn_key(config: &Config) -> Option<String> {
  match crate::verbs::turn::agent() {
    Some(_) => room_calls::bot::agency_key(&config.data_root),
    None => room_calls::bot::cli_key(&config.data_root),
  }
}

// The running receiver the registration verbs reach, at the address its configuration names.
fn client(config: &Config) -> Result<ReceiverClient, VerbError> {
  let http = reqwest::Client::builder()
    .no_proxy()
    .build()
    .map_err(|why| VerbError::Refused(format!("no client for the receiver: {why}")))?;
  let client =
    ReceiverClient::new(&base_address(&config.listen), config.token.clone()).map_err(VerbError::Refused)?;

  Ok(client.with_http(http).keyed(turn_key(config)))
}

// A room's registration as the verb prints it: whether it was added, its providers, whether it is read-only and why, and its
// answerers.
fn registration_lines(registration: &RoomRegistration) -> Vec<String> {
  let providers = if registration.providers.is_empty() {
    "none".to_owned()
  } else {
    registration.providers.join(", ")
  };
  let mut lines = vec![
    format!("room {}", registration.room),
    format!("added {}", if registration.added { "yes" } else { "no" }),
    format!(
      "providers {providers} ({})",
      if registration.chosen { "chosen" } else { "read off the room" }
    ),
  ];

  if registration.read_only {
    lines.push(format!(
      "read-only yes, read in the owner's account alone by {}",
      registration.read_only_by.join(", ")
    ));
  } else if registration.read_only_by.is_empty() {
    lines.push("read-only no".to_owned());
  } else {
    lines.push(format!(
      "read-only no, though {} reads it in the owner's account alone",
      registration.read_only_by.join(", ")
    ));
  }

  let named: Vec<&str> = registration
    .answerers
    .items
    .iter()
    .map(|answerer| answerer.agent_name.as_str())
    .collect();

  lines.push(format!(
    "answerers default {}, voice {}, named {}",
    registration.answerers.default,
    registration.answerers.voice,
    if named.is_empty() { "none".to_owned() } else { named.join(", ") }
  ));

  lines
}

/// `room registration`: a room's registration read through `GET /rooms/{roomId}/registration`.
pub async fn room_registration(config: &Config, args: RegistrationArgs) -> Result<Vec<String>, VerbError> {
  let client = client(config)?;
  let registration = client
    .room_registration(args.room, args.by.trim())
    .await
    .map_err(|why| VerbError::Refused(why.to_string()))?;

  Ok(registration_lines(&registration))
}

// A pass as the verb prints it: a line for each row it reached, then the rows filled, their files and bytes, and
// where it ended on a road that could not be reached.
fn fill_lines(filled: &FileFills) -> Vec<String> {
  let mut lines: Vec<String> = filled
    .rows
    .iter()
    .map(|row| {
      let outcome = row.outcome.map_or("would ask", |outcome| outcome.as_str());
      let files: Vec<String> =
        row.files.iter().map(|file| format!("{} {} bytes", file.kind, file.bytes)).collect();
      let mut line = format!("message {} sent {}: {outcome}", row.message, row.sent_at);

      if !files.is_empty() {
        line.push_str(&format!(" ({})", files.join(", ")));
      }
      if let Some(reason) = &row.reason {
        line.push_str(&format!(": {reason}"));
      }

      line
    })
    .collect();
  let filled_rows: Vec<_> =
    filled.rows.iter().filter(|row| row.outcome == Some(FillOutcome::Filled)).collect();
  let files: usize = filled_rows.iter().map(|row| row.files.len()).sum();
  let bytes: u64 = filled_rows.iter().flat_map(|row| &row.files).map(|file| file.bytes).sum();

  lines.push(format!(
    "room {}: {} rows reached, {} filled with {files} files, {bytes} bytes",
    filled.room,
    filled.rows.len(),
    filled_rows.len()
  ));
  if let Some(why) = &filled.unreached {
    lines.push(format!("the pass ended on a road it could not reach: {why}"));
  }

  lines
}

/// `room fill-files`: a bounded pass over a room's placeholder rows through `POST /rooms/{roomId}/file-fills`.
pub async fn room_fill_files(config: &Config, args: FillArgs) -> Result<Vec<String>, VerbError> {
  let asked = FileFill {
    rows: args.rows,
    dry_run: args.dry_run,
  };
  let filled = client(config)?
    .fill_files(args.room, &asked)
    .await
    .map_err(|why| VerbError::Refused(why.to_string()))?;

  Ok(fill_lines(&filled))
}

// A mending pass as the verb prints it: a line for each row it reached, then what it took and wrote, and
// where the asking of files ended on a road it could not reach.
fn mend_lines(mends: &LineMends) -> Vec<String> {
  let mut lines: Vec<String> = mends
    .rows
    .iter()
    .map(|row| {
      let mut line =
        format!("message {} sent {}: {} -> {name}", row.message, row.sent_at, row.agent, name = row.name);

      if let Some(outcome) = &row.outcome {
        line.push_str(&format!(": files {outcome}", outcome = outcome.as_str()));
      }
      if !row.files.is_empty() {
        let files: Vec<String> =
          row.files.iter().map(|file| format!("{} {} bytes", file.kind, file.bytes)).collect();

        line.push_str(&format!(" ({})", files.join(", ")));
      }
      if let Some(reason) = &row.reason {
        line.push_str(&format!(": {reason}"));
      }
      if row.unworn {
        line.push_str(": the agent's picture came off the sender");
      }

      line
    })
    .collect();

  for note in &mends.reheard {
    let said = match note.state.as_deref() {
      None => "to be heard".to_owned(),
      Some("heard") => note
        .seconds
        .map(|seconds| format!("heard ({seconds:.1} seconds)"))
        .unwrap_or_else(|| "heard".to_owned()),
      Some(_) => format!("still not heard: {}", note.reason.as_deref().unwrap_or_default()),
    };

    lines.push(format!("message {} sent {}: voice note {said}", note.message, note.sent_at));
  }

  for row in &mends.refilled {
    let said = match &row.outcome {
      None => "to be asked".to_owned(),
      Some(outcome) => format!("files {}", outcome.as_str()),
    };
    let files: Vec<String> =
      row.files.iter().map(|file| format!("{} {} bytes", file.kind, file.bytes)).collect();
    let files = if files.is_empty() { String::new() } else { format!(" ({})", files.join(", ")) };
    let reason = row.reason.as_deref().map_or_else(String::new, |reason| format!(": {reason}"));

    lines.push(format!("message {} sent {}: empty row {said}{files}{reason}", row.message, row.sent_at));
  }

  let written = mends.rows.len();
  let filled = mends.refilled.len();
  let fetched: usize = mends.rows.iter().map(|row| row.files.len()).sum::<usize>()
    + mends.refilled.iter().map(|row| row.files.len()).sum::<usize>();
  let bytes: u64 = mends.rows.iter().flat_map(|row| &row.files).map(|file| file.bytes).sum();
  let notes = mends.reheard.len();
  let heard = mends.reheard.iter().filter(|note| note.state.as_deref() == Some("heard")).count();
  let mut summary = format!(
    "room {}: {} rows {}, {} names written, {filled} empty rows asked, {fetched} files fetched, {bytes} bytes",
    mends.room,
    written,
    if mends.dry_run { "to mend" } else { "mended" },
    written
  );

  if notes > 0 {
    match mends.dry_run {
      true => summary.push_str(&format!(", {notes} voice notes to hear")),
      false => summary.push_str(&format!(", {heard} of {notes} voice notes heard")),
    }
  }

  lines.push(summary);
  if let Some(why) = &mends.unreached {
    lines.push(format!("the asking of files ended on a road it could not reach: {why}"));
  }

  lines
}

/// `room mend-lines`: one room's misfiled lines taken back through `POST /rooms/{roomId}/line-mends`.
pub async fn room_mend_lines(config: &Config, args: MendArgs) -> Result<Vec<String>, VerbError> {
  let asked = LineMend {
    dry_run: args.dry_run,
    fetch_files: args.fetch_files,
  };
  let mends = client(config)?
    .mend_lines(args.room, &asked)
    .await
    .map_err(|why| VerbError::Refused(why.to_string()))?;

  Ok(mend_lines(&mends))
}

/// `room add`: a chat-service room added in record-only mode through the receiver's own `POST /rooms` on the
/// owner's word in the turn; a call naming none of the room, a contact or the contacts lists the provider's rooms
/// and contacts instead, each by its name, so the owner picks.
pub async fn room_add(config: &Config, args: AddArgs) -> Result<Vec<String>, VerbError> {
  additions::admitted(&crate::verbs::turn::variables()).map_err(VerbError::Refused)?;

  let client = client(config)?;
  let chosen = additions::chosen(args.room_id, args.contact_id, args.contact_ids, args.title.as_deref())
    .map_err(VerbError::Refused)?;
  // The rooms and contacts are the acting account's own, the turn's agent's owner account, and the room is added
  // through and by it (docs/receiver.md, 「Adding a room」).
  let account = client
    .acting_account(crate::verbs::turn::agent().as_deref())
    .await
    .map_err(|why| VerbError::Refused(why.to_string()))?
    .account;

  match chosen {
    None => additions::candidates(&client, args.provider.trim(), Some(account))
      .await
      .map(|candidates| additions::lines(&candidates))
      .map_err(VerbError::Refused),
    Some(chosen) => additions::add(&client, args.provider.trim(), &chosen, args.title.as_deref(), account)
      .await
      .map(|room| {
        let title = match room.title.as_deref() {
          Some(title) => format!(" as \"{title}\""),
          None => String::new(),
        };

        vec![format!("room {} added{title}", room.id)]
      })
      .map_err(|why| VerbError::Refused(why.to_string())),
  }
}

/// `talk`: a line into a room as text, or spoken in a voice and sent as a voice note.
pub async fn talk(config: &Config, via: Option<String>, args: TalkArgs) -> Result<Vec<String>, VerbError> {
  crate::verbs::talk::talk(config, via, args.say, args.voice, args.spoken).await
}

/// `photo`: one picture or an album through `POST /sends`.
pub async fn photo(
  config: &Config,
  via: Option<String>,
  args: PhotoArgs,
) -> Result<Vec<String>, VerbError> {
  let chat = args.chat.unwrap_or(config.owner);
  let pictures: Vec<Picture> = args
    .urls
    .into_iter()
    .enumerate()
    .map(|(at, url)| Picture {
      url,
      label: args.labels.get(at).cloned(),
    })
    .collect();
  let input = PhotoInput {
    chat: None,
    via: None,
    pictures,
    caption: args.caption,
    reply_to: None,
  };

  asked_sends::ask(&config.data_root, asked_sends::shell_asker(chat, via, None, "photo"), Act::Photo(input))
    .await
}

/// `react`: an emoji put on a message, or cleared, through `POST /sends`.
pub async fn react(
  config: &Config,
  via: Option<String>,
  args: ReactArgs,
) -> Result<Vec<String>, VerbError> {
  let input = ReactInput {
    chat: None,
    via: None,
    message: args.message,
    emoji: args.emoji,
  };

  asked_sends::ask(
    &config.data_root,
    asked_sends::shell_asker(args.chat, via, None, "react"),
    Act::React(input),
  )
  .await
}

/// `pin`: a message pinned, or unpinned, through `POST /sends`.
pub async fn pin(config: &Config, via: Option<String>, args: PinArgs) -> Result<Vec<String>, VerbError> {
  let input = PinInput {
    chat: None,
    via: None,
    message: args.message,
    unpin: args.unpin,
  };

  asked_sends::ask(
    &config.data_root,
    asked_sends::shell_asker(args.chat, via, None, "pin"),
    Act::Pin(input),
  )
  .await
}

/// `sticker`: one of the deployment's stickers through `POST /sends`, or the set listed.
pub async fn sticker(
  config: &Config,
  via: Option<String>,
  args: StickerArgs,
) -> Result<Vec<String>, VerbError> {
  let (Some(chat), Some(emoji)) = (args.chat, args.emoji) else {
    return messages::sticker_list();
  };
  let input = StickerInput {
    chat: None,
    via: None,
    emoji,
    reply_to: None,
  };

  asked_sends::ask(
    &config.data_root,
    asked_sends::shell_asker(chat, via, None, "sticker"),
    Act::Sticker(input),
  )
  .await
}

/// `draw`: a draw made in a room through `POST /sends`, or one checked against the method and the store.
pub async fn draw(config: &Config, via: Option<String>, word: DrawWord) -> Result<Vec<String>, VerbError> {
  match word {
    DrawWord::Draw(args) => draw_made(config, via, args).await,
    DrawWord::Verify(args) => draw_checked(config, args).await,
  }
}

/// `handoff`: the agent's one session asked to hand over through `POST /handovers/{agentName}`, answered at once
/// with no turn run, so an agent may run it on itself inside its own turn. At its next turn the session writes its
/// handoff note and a fresh session opens on it; nothing of a room's conversation, its logs or its runs is changed.
pub async fn handoff(config: &Config, args: HandoffArgs) -> Result<Vec<String>, VerbError> {
  let agent = args.agent.trim();
  let reason = args.reason.trim();

  if agent.is_empty() {
    return Err(VerbError::Refused("handoff: an agent name is required".to_owned()));
  }

  let asked = HandoverAsked {
    reason: reason.to_owned(),
    room: None,
    by: None,
  };
  let pending = client(config)?
    .hand_over(agent, &asked)
    .await
    .map_err(|why| VerbError::Refused(why.to_string()))?;

  Ok(vec![format!(
    "handoff {}: handover asked ({reason}); it happens once the agent is quiet",
    pending.agent_name
  )])
}

/// `draw draw`: the request read and the send asked of `POST /sends`.
async fn draw_made(config: &Config, via: Option<String>, args: DrawArgs) -> Result<Vec<String>, VerbError> {
  let chat =
    draws::whole(args.chat.as_deref()).ok_or_else(|| VerbError::Refused(draws::USAGE.to_owned()))?;
  let fields: Map<String, Value> = draws::spec_argument(args.spec.as_deref())?;
  let input: RandomDrawInput = serde_json::from_value(Value::Object(fields))
    .map_err(|why| VerbError::Refused(format!("--spec does not name a draw: {why}")))?;
  let asker = asked_sends::shell_asker(chat, via, None, "draw draw");

  asked_sends::ask(&config.data_root, asker, Act::RandomDraw(input)).await
}

/// `draw verify`: one recorded draw checked by its number, or a published claim checked from its room line.
async fn draw_checked(config: &Config, args: VerifyArgs) -> Result<Vec<String>, VerbError> {
  if args.seed.is_none() {
    let draw_id =
      draws::whole(args.draw_id.as_deref()).ok_or_else(|| VerbError::Refused(draws::USAGE.to_owned()))?;
    let db = config.connect().await.map_err(VerbError::Refused)?;

    return draws::judged(draws::verify_recorded(&db, draw_id).await?);
  }

  let draw_id =
    draws::whole(args.draw.as_deref()).ok_or_else(|| VerbError::Refused(draws::USAGE.to_owned()))?;
  let claim = Claim {
    seed: args.seed.unwrap_or_default(),
    draw_id,
    spec: draws::spec_argument(args.spec.as_deref())?,
    method: None,
    commitment: args.commitment,
    result: args.result.map(Claimed::Text),
  };

  draws::judged(draws::verify_published(&claim))
}

// One `field=value` word, its value read as JSON where it reads as JSON and as text otherwise.
fn field(word: &str) -> Result<(String, Value), VerbError> {
  let Some((name, value)) = word.split_once('=') else {
    return Err(VerbError::Refused(format!("{word} is not field=value")));
  };
  let value = serde_json::from_str(value).unwrap_or_else(|_| Value::String(value.to_owned()));

  Ok((name.trim().to_owned(), value))
}

// The `field=value` words as one object; a field named twice under --add or --remove holds every member.
fn fields(words: &[String], gathering: bool) -> Result<Map<String, Value>, VerbError> {
  let mut fields = Map::new();

  for word in words {
    let (name, value) = field(word)?;

    match fields.get_mut(&name) {
      Some(Value::Array(members)) if gathering => members.push(value),
      Some(one) if gathering => *one = Value::Array(vec![one.clone(), value]),
      _ => {
        fields.insert(name, value);
      }
    }
  }

  Ok(fields)
}

// A row's key as a word gives it: a number where it reads as one, its text otherwise.
fn key_word(word: &str) -> Value {
  word.parse::<i64>().map(Value::from).unwrap_or_else(|_| Value::String(word.to_owned()))
}

/// The request a noun's words make: the room first where the noun lives in a room, then the row, several rows
/// held as a list.
pub fn request(noun: Noun, step: Step, args: VerbArgs) -> Result<Request, VerbError> {
  let mut words = args.words.iter();
  let room = match noun.in_room() {
    true => match words.next() {
      Some(word) => Some(word.parse::<i64>().map_err(|_| {
        VerbError::Refused(format!("{} {}: {word} is no room's number", noun.command(), step.word()))
      })?),
      None => None,
    },
    false => None,
  };
  let rows: Vec<Value> = words.map(|word| key_word(word)).collect();
  let key = match rows.len() {
    0 => None,
    1 => rows.into_iter().next(),
    _ => Some(Value::Array(rows)),
  };

  Ok(Request {
    step,
    room,
    key,
    set: fields(&args.set, false)?,
    add: fields(&args.add, true)?,
    remove: fields(&args.remove, true)?,
    filter: fields(&args.filter, false)?,
    dry_run: args.confirm.then_some(false),
  })
}

/// A room or message noun's step, worked through the running receiver's own routes as the account the shell's
/// agent acts as, the administrator's where the shell stands in no agent's turn; the answer printed as JSON.
pub async fn noun_step(
  config: &Config,
  noun: Noun,
  step: Step,
  args: VerbArgs,
) -> Result<Vec<String>, VerbError> {
  let asked = request(noun, step, args)?;
  let http = reqwest::Client::builder()
    .no_proxy()
    .build()
    .map_err(|why| VerbError::Refused(format!("no client for the receiver: {why}")))?;
  let receiver = noun_verbs::Receiver::new(&base_address(&config.listen), config.token.clone())
    .map_err(VerbError::Refused)?
    .with_http(http);
  let agent = crate::verbs::turn::agent();
  let receiver = receiver.keyed(turn_key(config));
  let actor = receiver
    .actor(agent.as_deref())
    .await
    .map_err(|why| VerbError::Refused(why.to_string()))?;
  let answer = noun
    .run(&receiver, &actor, &asked)
    .await
    .map_err(|why| VerbError::Refused(why.to_string()))?;

  Ok(vec![serde_json::to_string_pretty(&answer).unwrap_or_default()])
}

/// The step a noun's first word names, refused where it names none.
pub fn step_of(noun: Noun, words: &mut VerbArgs) -> Result<Step, VerbError> {
  let first = if words.words.is_empty() { String::new() } else { words.words.remove(0) };

  Step::of(&first).ok_or_else(|| {
    VerbError::Refused(format!(
      "{} names no step {first:?}; name list, show, add, set or remove",
      noun.command()
    ))
  })
}

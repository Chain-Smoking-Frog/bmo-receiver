//! The receiver's own routes (docs/api.md, 「The wire」): what the console, the send
//! tool and the `bmo` command line reach the receiver on. Every one answers only a request carrying the
//! receiver's token or the console relay's, or the key of a unit the web unit says holds the relation the
//! route needs (`keys`), the routes that file a person's words the console relay's alone or the key of a unit
//! that holds that (docs/receiver.md, 「Who may call the receiver」), and a refusal with its code and the
//! English sentence naming it.

mod account_removal;
mod accounts;
mod answer_watches;
mod avatars;
mod brain;
mod briefing;
mod console;
mod events;
mod federated_rooms;
mod federation;
mod figures;
mod file_fills;
mod grants;
mod handoffs;
mod handovers;
mod hooks;
mod instructions;
pub mod keys;
mod line_mends;
mod lines;
mod live_talks;
mod message_acts;
mod message_files;
mod mutes;
mod notice_switches;
mod openings;
mod presence;
mod program_room;
mod room_clear;
mod room_moves;
mod room_removal;
mod rooms;
mod say;
mod sends;
mod speakers;
mod speaking;
mod supervisors;
mod talks;
mod voices;
mod writable;

use std::sync::Arc;

use axum::{
  Router,
  body::Bytes,
  extract::{DefaultBodyLimit, RawQuery, Request, State},
  http::StatusCode,
  middleware::{Next, from_fn, from_fn_with_state},
  response::{IntoResponse, Json, Response},
  routing::MethodRouter,
  routing::{delete, get, patch, post, put},
};
use headers::authorization::Bearer;
use headers::{Authorization, HeaderMapExt};
use serde_json::json;
use tower::Layer;

use receiver_codes::Refused;
use receiver_ports::http::PortFailure;

use crate::Fault;
use crate::receiver::Receiver;
use crate::routes::sends::sends;
use crate::routes::talks::talk;

// The readings a route's own tests hold, kept beside the handler that uses them.
pub use crate::routes::events::{TYPES, leading_whole};
pub use crate::routes::openings::{SUMMARY_CHARS, rounds_of, summary_of};

/// What every route stands on: the receiver and the bearers it answers behind.
#[derive(Clone)]
struct Served {
  receiver: Arc<Receiver>,
  token: Arc<str>,
  console: Option<Arc<str>>,
}

/// The bearers the receiver answers behind: its own token, and the console relay's own credential where the
/// configuration names one (docs/boundary-api.md, 「Configuration」).
#[derive(Clone, Debug)]
pub struct Bearers {
  token: String,
  console: Option<String>,
}

impl Bearers {
  /// The receiver's own token alone, under which no route that files a person's words is answered.
  pub fn new(token: impl Into<String>) -> Self {
    Self {
      token: token.into(),
      console: None,
    }
  }

  /// The bearers with the console relay's credential beside the receiver's token; an empty one, or one that is the
  /// receiver's own token, names none.
  pub fn console(mut self, console: Option<impl Into<String>>) -> Self {
    self.console = console.map(Into::into).filter(|token| !token.is_empty() && *token != self.token);

    self
  }
}

impl From<&str> for Bearers {
  fn from(token: &str) -> Self {
    Self::new(token)
  }
}

/// Which credential a request was let in under, which the bearer check leaves on the request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Credential {
  /// The receiver's own token, which every unit and every shell of the machine holds.
  Receiver,
  /// The console relay's own credential.
  Console,
  /// A unit's key, which the web unit said holds the relation the route's kind of object needs.
  Key(keys::Kind),
}

impl Credential {
  /// Whether the credential is the console relay's for a route of `kind`: the relay's own credential, or the key of
  /// a unit the web unit said holds that kind's relation.
  fn console_for(self, kind: keys::Kind) -> bool {
    self == Self::Console || self == Self::Key(kind)
  }
}

/// A refusal: its status beside its code and the sentence naming it.
struct Refusal {
  status: StatusCode,
  code: String,
  error: String,
}

fn refused(status: StatusCode, code: &str, error: &str) -> Refusal {
  Refusal {
    status,
    code: code.to_owned(),
    error: error.to_owned(),
  }
}

// A yes or no the relation store answers: any failure, a 4xx among them (a route not served, an object kind the
// store does not know), is 502 `upstream-failed`, never read as no, so a store not ready says so.
fn store_says(answer: Result<bool, PortFailure>) -> Result<bool, Refusal> {
  answer.map_err(unit)
}

/// Whether the web unit's relation store says the named console user is a platform administrator
/// (`crate::relations`): the one place that standing is read, never off a header the caller sets. A call naming no
/// one is no administrator, and the store is not asked.
async fn is_administrator(receiver: &Receiver, by: &str) -> Result<bool, Refusal> {
  store_says(crate::relations::platform_admin(receiver, by).await)
}

/// Whether the relation store says the named account governs an object, holding `admin` on it
/// (`crate::relations::governs`): a supervisor, an agent or a person, each by the owner tuples written for it and
/// the store's own rules. A call naming no account governs nothing.
async fn governs(receiver: &Receiver, by: &str, object: &str) -> Result<bool, Refusal> {
  store_says(crate::relations::governs(receiver, by, object).await)
}

/// Whether the named account may change an object (`crate::relations::edits`), a store that does not answer refused
/// as a call that did not reach.
async fn edits(receiver: &Receiver, by: &str, object: &str) -> Result<bool, Refusal> {
  store_says(crate::relations::edits(receiver, by, object).await)
}

/// Whether the named account governs a room, which is who may lock it, write a member's rights in it, delete
/// another's message in it, set its picture, read its registration and remove it: the relation store's answer on
/// `admin` over the room, by the owner tuples the receiver writes as a room's registration and lead change
/// (`crate::relations::room_synced`) and the store's own rules (`docs/receiver.md`, 「Who governs a room」). Asking
/// writes nothing.
async fn governs_room(receiver: &Receiver, by: &str, room: i64) -> Result<bool, Refusal> {
  governs(receiver, by, &crate::relations::room(room)).await
}

/// The refusal of an act on a room by an account that does not govern it, the act named as a clause.
fn not_room_leader(act: &str) -> Refusal {
  refused(
    StatusCode::FORBIDDEN,
    "not-room-leader",
    &format!(
      "{act} by whoever governs the room: its leader, a head of a unit that leads it, or the administrator in a room no account or unit leads"
    ),
  )
}

impl IntoResponse for Refusal {
  fn into_response(self) -> Response {
    let body = Json(json!({ "code": self.code, "error": self.error }));

    (self.status, body).into_response()
  }
}

/// An answer with a body, or the refusal.
type Answered = Result<Json<serde_json::Value>, Refusal>;

/// An answer with its status beside the body, for the routes that answer 201 or 204.
type Accepted = Result<(StatusCode, Json<serde_json::Value>), Refusal>;

fn answered(body: serde_json::Value) -> Answered {
  Ok(Json(body))
}

/// A route that takes files, reading its form under no ceiling of the receiver's own rather than the framework's
/// default: the largest file a room takes is its chat providers' to declare (docs/api.md, 「Sends」).
fn taking_files(router: MethodRouter<Served>) -> MethodRouter<Served> {
  router.layer(DefaultBodyLimit::disable())
}

/// A route that files a person's words in a room or to a room's session: answered under the console relay's
/// credential alone, or the key of a unit that holds the relation on words, and refused under the receiver's own token
/// before anything is read (docs/receiver.md, 「Who may call the receiver」).
fn persons_words(router: MethodRouter<Served>) -> MethodRouter<Served> {
  router.layer(from_fn(console_only))
}

async fn console_only(request: Request, next: Next) -> Response {
  match request.extensions().get::<Credential>() {
    Some(credential) if credential.console_for(keys::Kind::Words) => next.run(request).await,
    _ => refused(
      StatusCode::FORBIDDEN,
      "forbidden",
      "A person's words are taken under the console relay's credential or a key that holds them, never under the \
       receiver's token.",
    )
    .into_response(),
  }
}

/// Every route the receiver answers behind its token: its method, its path and the handler standing at it.
/// The table is what the `routes` command prints, so the router is built from it rather than beside it.
fn table() -> Vec<(String, String, MethodRouter<Served>)> {
  [
    ("GET", "/health", get(events::health)),
    ("GET", "/owner", get(rooms::owner)),
    ("GET", "/accounts/{account}/private-room", get(rooms::private_room)),
    ("GET", "/senders/{sender}/private-room", get(rooms::sender_private_room)),
    ("GET", "/rooms", get(console::rooms)),
    ("POST", "/rooms", post(rooms::add_room)),
    ("GET", "/rooms/{roomId}", get(rooms::room)),
    ("GET", "/rooms/{roomId}/registration", get(rooms::room_registration)),
    ("GET", "/rooms/{roomId}/archive", get(rooms::room_archive)),
    ("GET", "/rooms/{roomId}/leaders", get(rooms::room_leaders)),
    ("GET", "/rooms/{roomId}/own-room", get(room_clear::own_room)),
    ("DELETE", "/rooms/{roomId}/messages", delete(room_clear::clear)),
    ("PUT", "/rooms/{roomId}/archive", put(rooms::change_room_archive)),
    ("GET", "/rooms/{roomId}/title", get(console::title)),
    ("PUT", "/rooms/{roomId}/title", put(rooms::change_room_title)),
    ("GET", "/answerers", get(brain::all_answerers)),
    ("GET", "/rooms/{roomId}/answerers", get(rooms::answerers)),
    ("GET", "/rooms/{roomId}/messages", get(console::messages)),
    ("GET", "/rooms/{roomId}/messages/{messageId}", get(rooms::message)),
    ("GET", "/rooms/{roomId}/messages/{messageId}/metadata", get(console::metadata)),
    (
      "GET",
      "/rooms/{roomId}/messages/{messageId}/sender-is-owner",
      get(brain::sender_is_owner),
    ),
    ("GET", "/rooms/{roomId}/messages/{messageId}/files", get(message_files::files)),
    ("GET", "/rooms/{roomId}/messages/{messageId}/files/{place}", get(message_files::file)),
    ("GET", "/rooms/{roomId}/messages/{messageId}/picture", get(message_files::picture)),
    ("POST", "/rooms/{roomId}/file-fills", post(file_fills::fill)),
    ("POST", "/rooms/{roomId}/line-mends", post(line_mends::mend)),
    ("GET", "/rooms/{roomId}/day-start", get(console::day_start)),
    ("GET", "/rooms/{roomId}/message-hits", get(console::message_hits)),
    ("GET", "/rooms/{roomId}/pictures", get(console::pictures)),
    ("GET", "/avatars", get(message_files::avatars)),
    ("GET", "/rooms/{roomId}/avatar", get(message_files::room_avatar)),
    ("GET", "/people/{personId}/avatar", get(message_files::person_avatar)),
    ("PUT", "/avatars/{kind}/{subject}", taking_files(put(avatars::set))),
    (
      "POST",
      "/rooms/{roomId}/messages/{messageId}/forwards",
      persons_words(post(say::forward)),
    ),
    ("GET", "/rooms/{roomId}/pins", get(message_acts::pins)),
    ("PUT", "/rooms/{roomId}/messages/{messageId}/reactions/mine", put(message_acts::react)),
    (
      "DELETE",
      "/rooms/{roomId}/messages/{messageId}/reactions/mine",
      delete(message_acts::unreact),
    ),
    ("PUT", "/rooms/{roomId}/messages/{messageId}/pin", put(message_acts::pin)),
    (
      "PATCH",
      "/rooms/{roomId}/messages/{messageId}",
      persons_words(patch(message_acts::edit)),
    ),
    ("PUT", "/rooms/{roomId}/messages/{messageId}/speaker", put(speakers::change_speaker)),
    ("DELETE", "/rooms/{roomId}/messages/{messageId}", delete(message_acts::delete)),
    ("POST", "/rooms/{roomId}/messages/{messageId}/resends", post(message_acts::resend)),
    ("GET", "/stickers", get(message_acts::stickers)),
    ("POST", "/rooms/{roomId}/stickers", post(message_acts::sticker)),
    ("DELETE", "/avatars/{kind}/{subject}", delete(avatars::unset)),
    ("GET", "/rooms/{roomId}/figures", get(figures::figures)),
    ("GET", "/rooms/{roomId}/window", get(console::room_window)),
    ("GET", "/rooms/{roomId}/situation", get(console::room_situation)),
    ("GET", "/providers", get(rooms::providers)),
    ("GET", "/providers/{key}/rooms", get(rooms::account_rooms)),
    ("GET", "/providers/{key}/keeping", get(rooms::service_keeping)),
    ("PUT", "/providers/{key}/keeping", put(rooms::set_service_keeping)),
    ("PUT", "/rooms/{roomId}/keeping", put(rooms::set_room_keeping)),
    ("PUT", "/rooms/{roomId}/own-program", put(rooms::set_own_program)),
    ("PUT", "/rooms/{roomId}/listed", put(rooms::set_listed)),
    ("PUT", "/rooms/{roomId}/holder", put(rooms::set_holder)),
    ("PUT", "/rooms/{roomId}/avatar-mode", put(rooms::set_avatar_mode)),
    ("PUT", "/rooms/{roomId}/brief", put(rooms::set_brief)),
    ("GET", "/rooms/{roomId}/program-room", get(program_room::linked)),
    ("PUT", "/rooms/{roomId}/program-room", put(program_room::link)),
    ("DELETE", "/rooms/{roomId}/program-room", delete(program_room::unlink)),
    ("GET", "/rooms/{roomId}/program-rooms", get(program_room::linking)),
    ("GET", "/program-rooms", get(program_room::linkable)),
    ("GET", "/rooms/{roomId}/speaking", get(speaking::speaking)),
    ("GET", "/providers/{key}/contacts", get(rooms::contacts)),
    ("GET", "/providers/{key}/people", get(rooms::people)),
    ("GET", "/rooms/{roomId}/providers", get(rooms::room_providers)),
    ("PUT", "/rooms/{roomId}/providers", put(rooms::choose_providers)),
    ("GET", "/rooms/{roomId}/members", get(rooms::room_members)),
    ("GET", "/rooms/{roomId}/accounts", get(accounts::members)),
    ("GET", "/rooms/{roomId}/audience", get(accounts::audience)),
    ("PUT", "/rooms/{roomId}/accounts/{account}", put(accounts::let_in)),
    ("POST", "/rooms/{roomId}/accounts", post(accounts::let_in_several)),
    ("POST", "/rooms/{roomId}/unit-accounts", post(accounts::let_in_unit)),
    ("DELETE", "/rooms/{roomId}/accounts/{account}", delete(accounts::take_out)),
    ("GET", "/rooms/{roomId}/accounts/{account}/entry", get(accounts::entry)),
    ("GET", "/rooms/{roomId}/accounts/{account}/grants", get(grants::read_grants)),
    ("PUT", "/rooms/{roomId}/accounts/{account}/grants", put(grants::grant_right)),
    ("DELETE", "/rooms/{roomId}/accounts/{account}/grants", delete(grants::take_back)),
    ("GET", "/rooms/{roomId}/accounts/{account}/mutes", get(mutes::read_account_mute)),
    ("PUT", "/rooms/{roomId}/accounts/{account}/mutes", put(mutes::mute_account)),
    ("DELETE", "/rooms/{roomId}/accounts/{account}/mutes", delete(mutes::unmute_account)),
    ("GET", "/rooms/{roomId}/members/{person}/mutes", get(mutes::read_person_mute)),
    ("PUT", "/rooms/{roomId}/members/{person}/mutes", put(mutes::mute_person)),
    ("DELETE", "/rooms/{roomId}/members/{person}/mutes", delete(mutes::unmute_person)),
    ("PUT", "/accounts/{account}/identity", put(accounts::identity)),
    ("GET", "/accounts/{account}/rooms", get(accounts::rooms)),
    ("GET", "/accounts/{account}/linked-rooms", get(accounts::linked_rooms)),
    ("GET", "/accounts/{account}/removal", get(account_removal::counted)),
    ("DELETE", "/accounts/{account}", delete(account_removal::remove)),
    ("GET", "/org-units/{unit}/removal", get(account_removal::unit_counted)),
    ("DELETE", "/org-units/{unit}", delete(account_removal::unit_remove)),
    ("PUT", "/accounts/{account}/presence", put(presence::account_presence)),
    ("GET", "/accounts/{account}/voices", get(voices::list)),
    ("DELETE", "/accounts/{account}/voices/{key}", delete(voices::delete)),
    ("POST", "/rooms/{roomId}/typing", post(presence::account_typing)),
    ("GET", "/rooms/{roomId}/roads", get(brain::roads)),
    ("GET", "/rooms/{roomId}/own-number", get(brain::own_number)),
    ("GET", "/rooms/{roomId}/spoke-between", get(brain::spoke_between)),
    ("GET", "/rooms/{roomId}/people", get(brain::spoken_in)),
    ("GET", "/rooms/{roomId}/owner-spoke", get(brain::owner_spoke)),
    ("GET", "/rooms/{roomId}/read-marks", get(brain::read_count)),
    ("POST", "/rooms/{roomId}/read-marks", post(brain::keep)),
    ("DELETE", "/rooms/{roomId}/read-marks", delete(brain::forget)),
    ("POST", "/read-mark-counts", post(brain::unread_counts)),
    ("GET", "/rooms/{roomId}/notices", get(instructions::notices)),
    ("POST", "/rooms/{roomId}/notices", post(instructions::notice)),
    ("GET", "/rooms/{roomId}/send-verbs", get(sends::can)),
    ("GET", "/people", get(brain::names)),
    ("POST", "/promise-readings", post(brain::waits)),
    ("POST", "/instructions", post(instructions::queue_instruction)),
    ("GET", "/instructions/{instructionId}", get(instructions::instruction_state)),
    ("DELETE", "/instructions/{instructionId}", delete(instructions::withdraw)),
    ("PUT", "/room-holders/{holderName}", put(instructions::declare)),
    ("POST", "/sends", post(sends)),
    ("POST", "/rooms/{roomId}/words", persons_words(post(accounts::words))),
    ("POST", "/federation/rooms", persons_words(post(federated_rooms::create))),
    ("POST", "/federation/joins", persons_words(post(federated_rooms::join))),
    (
      "POST",
      "/rooms/{roomId}/federation/invites",
      persons_words(post(federated_rooms::invite)),
    ),
    ("GET", "/rooms/{roomId}/federation", get(federated_rooms::view)),
    (
      "PUT",
      "/rooms/{roomId}/federation/settings",
      persons_words(put(federated_rooms::settings)),
    ),
    (
      "PUT",
      "/rooms/{roomId}/federation/admins/{user}",
      persons_words(put(federated_rooms::appoint)),
    ),
    (
      "DELETE",
      "/rooms/{roomId}/federation/admins/{user}",
      persons_words(delete(federated_rooms::dismiss)),
    ),
    (
      "PUT",
      "/rooms/{roomId}/federation/grants/{user}",
      persons_words(put(federated_rooms::grants)),
    ),
    ("POST", "/rooms/{roomId}/federation/kicks", persons_words(post(federated_rooms::kick))),
    ("POST", "/rooms/{roomId}/federation/leave", persons_words(post(federated_rooms::leave))),
    (
      "DELETE",
      "/rooms/{roomId}/federation/invites/{tokenId}",
      persons_words(delete(federated_rooms::revoke_invite)),
    ),
    (
      "POST",
      "/rooms/{roomId}/federation/ownership",
      persons_words(post(federated_rooms::transfer)),
    ),
    (
      "POST",
      "/rooms/{roomId}/federation/ownership/accept",
      persons_words(post(federated_rooms::accept)),
    ),
    ("POST", "/rooms/{roomId}/federation/votes", persons_words(post(federated_rooms::vote))),
    (
      "POST",
      "/rooms/{roomId}/word-files",
      persons_words(taking_files(post(accounts::word_files))),
    ),
    ("POST", "/rooms/{roomId}/live-talks", persons_words(post(live_talks::open))),
    ("DELETE", "/rooms/{roomId}/live-talks", persons_words(delete(live_talks::close))),
    (
      "POST",
      "/rooms/{roomId}/live-parts",
      persons_words(taking_files(post(live_talks::part))),
    ),
    ("PUT", "/rooms/{roomId}/live-parts/{messageId}/claim", put(live_talks::claim)),
    (
      "POST",
      "/rooms/{roomId}/live-sounds",
      persons_words(taking_files(post(live_talks::sound))),
    ),
    ("PUT", "/rooms/{roomId}/live-hearing", persons_words(put(live_talks::hearing))),
    ("POST", "/rooms/{roomId}/live-rests", persons_words(post(live_talks::rest))),
    (
      "PUT",
      "/rooms/{roomId}/live-lines/{messageId}/sounded",
      persons_words(put(live_talks::sounded)),
    ),
    ("POST", "/rooms/{roomId}/talk-reports", post(live_talks::talk_report)),
    ("POST", "/talks", post(talk)),
    ("POST", "/handoffs/{sessionId}", post(handoffs::hand_off)),
    ("POST", "/handovers/{agentName}", post(handovers::hand_over)),
    ("GET", "/notice-switches", get(notice_switches::switches)),
    ("PUT", "/notice-switches/{kind}", put(notice_switches::switch)),
    ("POST", "/lines/{agentName}", post(lines::keep)),
    ("GET", "/voice-briefing", get(briefing::switches)),
    ("PUT", "/voice-briefing", put(briefing::switch)),
    ("POST", "/rooms/{roomId}/messages/{messageId}/reading", post(briefing::reading)),
    ("POST", "/events", post(events::told)),
    ("GET", "/events", get(events::stream)),
    ("GET", "/live", get(events::live)),
    ("POST", "/hooks/{point}", post(hooks::hook)),
    ("DELETE", "/rooms/{roomId}", delete(room_removal::remove)),
    ("GET", "/room-moves", get(room_moves::list)),
    ("GET", "/room-moves/{roomId}", get(room_moves::one)),
    ("DELETE", "/room-moves/{roomId}", delete(room_moves::remove)),
    ("GET", "/rounds/openings", get(openings::openings)),
    ("GET", "/rounds/openings/{instructionId}", get(openings::instruction)),
    ("POST", "/supervisors", post(supervisors::add)),
    ("DELETE", "/supervisors/{supervisorName}", delete(supervisors::remove)),
    ("POST", "/supervisors/{supervisorName}/resets", post(supervisors::reset)),
    ("GET", "/supervisors/{supervisorName}/rooms", get(supervisors::rooms)),
    ("GET", "/supervisors/{supervisorName}/watches", get(answer_watches::list)),
    ("POST", "/supervisors/{supervisorName}/watches", post(answer_watches::open)),
    (
      "DELETE",
      "/supervisors/{supervisorName}/watches/{watchId}",
      delete(answer_watches::close),
    ),
    (
      "GET",
      "/supervisors/{supervisorName}/rooms/{roomId}/messages",
      get(supervisors::member_messages),
    ),
    ("GET", "/acting-account", get(supervisors::acting_account)),
    ("GET", "/acting-ground", get(supervisors::acting_ground)),
    ("GET", "/default-answerer", get(supervisors::default_answerer)),
    ("PUT", "/rooms/{roomId}/supervisors", put(supervisors::name_room)),
    ("POST", "/rooms/{roomId}/supervisors", post(supervisors::name_one_in_room)),
    (
      "DELETE",
      "/rooms/{roomId}/supervisors/{supervisorName}",
      delete(supervisors::unname_one_in_room),
    ),
    (
      "PUT",
      "/rooms/{roomId}/supervisors/{supervisorName}/answering",
      put(supervisors::turn_in_room),
    ),
    (
      "PUT",
      "/rooms/{roomId}/supervisors/{supervisorName}/own-program",
      put(supervisors::keep_own_program),
    ),
    ("PUT", "/pinned-rooms", put(console::pin)),
    ("POST", "/pinned-rooms", post(console::pin_one)),
    ("DELETE", "/pinned-rooms/{room}", delete(console::unpin)),
    ("POST", "/messenger-changed", post(messenger_changed)),
  ]
  .into_iter()
  .map(|(method, path, router)| (method.to_owned(), path.to_owned(), router))
  .collect()
}

/// Every route the receiver answers, one method and path to a name: its own table, the chat services' hand-overs
/// served by the base library, and the warmer's hook, which stands outside the bearer check.
pub fn served() -> Vec<String> {
  let names = table()
    .iter()
    .map(|(method, path, _)| format!("{method} {path}"))
    .collect::<Vec<String>>();

  let mut printed = names
    .into_iter()
    .chain(
      [
        "GET /chat/rooms",
        "GET /chat/rooms/{room_id}",
        "GET /chat/accounts",
        "GET /chat/accounts/{account_id}",
        "GET /chat/accounts/{account_id}/own-node",
        "PUT /chat/rooms/{room_id}/messages/{message_id}",
        "PATCH /chat/rooms/{room_id}/messages/{message_id}",
        "POST /chat/avatar-changes",
        "POST /chat/reaction-changes",
        "POST /chat/deletions",
        "POST /chat/room-moves",
        "POST /chat/typing-marks",
        "POST /chat/presence-changes",
        "POST /chat/read-changes",
        "POST /warmer/ping",
        "GET /federation/v1/server",
        "PUT /federation/v1/events",
        "POST /federation/v1/rooms/{room}/missing",
        "POST /federation/v1/rooms/{room}/join",
        "GET /federation/v1/media/{hash}",
      ]
      .into_iter()
      .map(|name| name.to_owned()),
    )
    .collect::<Vec<String>>();

  printed.sort();

  printed
}

/// The receiver's routes, merged.
pub fn routes(receiver: Receiver, bearers: impl Into<Bearers>) -> Router {
  let bearers: Bearers = bearers.into();
  let served = Served {
    receiver: Arc::new(receiver.clone()),
    token: bearers.token.into(),
    console: bearers.console.map(Into::into),
  };

  let served_routes = table()
    .into_iter()
    .fold(Router::new(), |app, (_, path, router)| app.route(path.as_str(), router))
    .fallback(no_route)
    .method_not_allowed_fallback(no_route)
    .layer(from_fn_with_state(served.clone(), authorized))
    .with_state(served.clone());

  // The warmer's hook: it sends no header at all, so the token stands in the URL the receiver registered and
  // this route alone reads it, outside the bearer check every other route answers behind.
  let hook = Router::new().route("/warmer/ping", post(hooks::ping)).with_state(served);

  // Other servers of a federated room sign each request with their key in place of a bearer.
  let others = federation::routes(receiver.clone());

  let led = from_fn_with_state(receiver, room_moves::lead).layer(served_routes.merge(hook).merge(others));

  // The number a request names its room by is read before its route is found, so an old one finds the new room's.
  Router::new().fallback_service(led)
}

/// A request that carries neither the receiver's token nor the console relay's is answered with `unauthorized`;
/// one that does is let in with the credential it carried left on it. An empty token is no credential, so a receiver
/// configured with none lets nothing in under it.
async fn authorized(State(served): State<Served>, mut request: Request, next: Next) -> Response {
  let bearer = request.headers().typed_get::<Authorization<Bearer>>();
  let carried = bearer.as_ref().map(|Authorization(bearer)| bearer.token());
  let credential = match carried {
    Some(token) if served.console.as_deref() == Some(token) => Some(Credential::Console),
    Some(token) if !token.is_empty() && token == &*served.token => Some(Credential::Receiver),
    _ => None,
  };

  if let Some(credential) = credential {
    request.extensions_mut().insert(credential);

    return next.run(request).await;
  }

  // Any other bearer is a unit's key, which the web unit judges.
  if let Some(key) = carried.filter(|key| !key.is_empty()) {
    let key = key.to_owned();

    return match keys::admit(&served.receiver, &key, &mut request).await {
      Ok(()) => next.run(request).await,
      Err(refusal) => refusal.into_response(),
    };
  }

  refused(StatusCode::UNAUTHORIZED, "unauthorized", "The bearer token is missing or wrong.").into_response()
}

async fn no_route(request: Request) -> Answered {
  let where_none = format!("There is no route at {} {}.", request.method(), request.uri().path());

  Err(refused(StatusCode::NOT_FOUND, "no-route", &where_none))
}

/// The query read as the shape the route takes; a query naming nothing reads as the shape's defaults.
fn query<T: serde::de::DeserializeOwned>(raw: RawQuery) -> Result<T, Refusal> {
  let text = raw.0.unwrap_or_default();

  serde_urlencoded::from_str(&text).map_err(|error| {
    let why = format!("The query is not the shape this route takes: {error}.");

    refused(StatusCode::BAD_REQUEST, "bad-request", &why)
  })
}

/// The body read as the shape the route takes.
fn read<T: serde::de::DeserializeOwned>(body: &Bytes) -> Result<T, Refusal> {
  serde_json::from_slice(body).map_err(|error| {
    let why = format!("The body is not the shape this route takes: {error}.");

    refused(StatusCode::BAD_REQUEST, "bad-request", &why)
  })
}

/// A refusal the receiver's own codes give, at its status and under its code.
fn code<T: Refused>(why: &T) -> Refusal {
  let sentence = why.to_string();

  refused(why.status(), why.code(), &sentence)
}

/// A call on another unit that did not answer.
fn unit(why: PortFailure) -> Refusal {
  let sentence = why.to_string();

  refused(StatusCode::BAD_GATEWAY, "upstream-failed", &sentence)
}

/// The store failed while answering.
fn store(why: Fault) -> Refusal {
  refused(StatusCode::INTERNAL_SERVER_ERROR, "failed", &why.detail)
}

/// A room's providers could not be read, which names the room and the cause.
fn room_unread(why: String) -> Refusal {
  refused(StatusCode::INTERNAL_SERVER_ERROR, "failed", &why)
}

/// The receiver is up but a part it needs does not stand yet.
fn ready(what: &str) -> Refusal {
  let why = format!("{} are not standing.", what);

  refused(StatusCode::SERVICE_UNAVAILABLE, "not-ready", &why)
}

/// The body of `POST /messenger-changed`: the chat service whose people's messenger accounts changed.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct MessengerChanged {
  service: String,
}

/// `POST /messenger-changed`: the web unit tells the receiver at the moment a person sets or removes a messenger
/// account or moves its node, and the receiver tells the chat service `service` names, so it re-reads the
/// accounts list and applies it at once. Answered 204 where the service took the word.
async fn messenger_changed(State(served): State<Served>, body: Bytes) -> Result<StatusCode, Refusal> {
  let asked = read::<MessengerChanged>(&body)?;
  let receiver: Receiver = (*served.receiver).clone();

  receiver
    .roads()
    .accounts_changed(&asked.service)
    .await
    .map_err(|why| refused(StatusCode::BAD_GATEWAY, "upstream-failed", &why))?;

  Ok(StatusCode::NO_CONTENT)
}

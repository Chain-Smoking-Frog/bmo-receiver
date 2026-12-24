//! The units that call the receiver under a key of their own (docs/receiver.md, 「Who may call the receiver」): the
//! bearer of a call that is neither the receiver's token nor the console relay's is taken as a unit's key, and the web
//! unit is asked whether the unit it belongs to holds the relation the route's kind of object needs. A key it does
//! not know, or does not hold the relation for, is refused 403, and a web unit that does not answer refuses the call
//! 503: nothing is let in unasked. Where the call names the account it acts for, the web unit is asked besides
//! whether the unit acts for that account and the account holds the relation on what is its own.

use std::sync::Arc;

use axum::{
  extract::Request,
  http::{HeaderMap, Method, StatusCode},
};

use super::{Credential, Refusal, refused};
use crate::receiver::Receiver;
use crate::relations;

/// What a route's call is about, which names the object of the receiver's the calling unit needs a relation on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
  /// The service's own health.
  Health,
  /// Rooms, their messages, members, rights and the rest the console and the units' reads reach.
  Room,
  /// The accounts the receiver knows and the account a holder acts for.
  Person,
  /// An agent's sends, talks, handoffs, handovers and lines.
  Send,
  /// A quiet instruction or a notice queued into a room.
  Instruction,
  /// A unit declaring itself the holder of rows naming a room.
  Holder,
  /// The news the receiver relays and takes.
  Event,
  /// The hooks the agency and the cache warmer call.
  Hook,
  /// The read marks the brain keeps.
  Mark,
  /// The supervisors a room names and their instruction chains.
  Supervisor,
  /// A person's words filed in a room, which the console relay files for the person.
  Words,
  /// An account's or a unit's removal.
  Removal,
  /// Linking a room to another room's program.
  ProgramRoom,
}

impl Kind {
  /// The object a unit holds a relation on to make the call: every object of the kind, the health route's one.
  pub fn object(self) -> &'static str {
    match self {
      Self::Health => "receiver/health:root",
      Self::Room => "receiver/room:*",
      Self::Person => "receiver/person:*",
      Self::Send => "receiver/send:*",
      Self::Instruction => "receiver/instruction:*",
      Self::Holder => "receiver/holder:*",
      Self::Event => "receiver/event:*",
      Self::Hook => "receiver/hook:*",
      Self::Mark => "receiver/mark:*",
      Self::Supervisor => "receiver/supervisor:*",
      Self::Words => "receiver/words:*",
      Self::Removal => "receiver/removal:*",
      Self::ProgramRoom => "receiver/program-room:*",
    }
  }
}

/// The object every chat service's receiving-side calls need a relation on.
pub const CHAT: &str = "receiver/chat:*";

/// The relation a call needs: `viewer` for a read, `editor` for anything that changes.
pub fn relation_of(method: &Method) -> &'static str {
  if matches!(*method, Method::GET | Method::HEAD) { "viewer" } else { "editor" }
}

/// The kind of object a call is about, read off its method and path alone.
pub fn kind_of(method: &Method, path: &str) -> Kind {
  let segments: Vec<&str> = path.trim_matches('/').split('/').collect();

  match segments.as_slice() {
    ["health"] => Kind::Health,
    ["instructions", ..] | ["rooms", _, "notices"] => Kind::Instruction,
    ["room-holders", ..] => Kind::Holder,
    ["events"] | ["live"] => Kind::Event,
    ["hooks", ..] | ["warmer", ..] => Kind::Hook,
    ["rooms", _, "read-marks"] | ["read-mark-counts"] => Kind::Mark,
    ["rooms", _, "program-room"] if *method == Method::PUT => Kind::ProgramRoom,
    ["sends"] | ["talks"] | ["handoffs", ..] | ["handovers", ..] | ["lines", ..] => Kind::Send,
    ["rooms", _, "live-parts", _, "claim"] | ["rooms", _, "talk-reports"] => Kind::Send,
    ["rooms", _, "words" | "word-files" | "live-talks" | "live-parts" | "live-sounds"]
    | ["rooms", _, "live-hearing" | "live-rests"]
    | ["rooms", _, "live-lines", _, "sounded"]
    | ["rooms", _, "messages", _, "forwards"] => Kind::Words,
    ["rooms", _, "messages", _] if *method == Method::PATCH => Kind::Words,
    ["accounts", _, "private-room"] | ["senders", _, "private-room"] => Kind::Room,
    ["accounts", _, "removal"] | ["org-units", ..] => Kind::Removal,
    ["accounts", _] if *method == Method::DELETE => Kind::Removal,
    ["accounts", ..] | ["acting-account"] | ["acting-ground"] | ["people"] | ["default-answerer"] => {
      Kind::Person
    }
    ["supervisors", ..] | ["instruction-stages", ..] | ["instruction-texts", ..] => Kind::Supervisor,
    _ => Kind::Room,
  }
}

/// The unit's key a call was let in under, left on the request beside the credential.
#[derive(Clone, Debug)]
pub struct Key(pub Arc<str>);

/// The account the call was checked to act for as it was let in, where the header or the query named one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActedFor(pub Option<i64>);

/// An account as the call names it in its `Owner-Key` header or its `account` or `by` query field; none where it
/// names none, and none where it names one that is no account's number, which the route refuses as it reads it.
fn named(headers: &HeaderMap, query: Option<&str>) -> Option<i64> {
  let fields: std::collections::HashMap<String, String> =
    serde_urlencoded::from_str(query.unwrap_or_default()).unwrap_or_default();
  let header = headers.get("owner-key").and_then(|value| value.to_str().ok()).map(str::to_owned);

  header
    .into_iter()
    .chain(fields.get("account").cloned())
    .chain(fields.get("by").cloned())
    .find_map(|text| text.trim().parse::<i64>().ok())
}

fn forbidden(why: &str) -> Refusal {
  refused(StatusCode::FORBIDDEN, "forbidden", why)
}

fn unjudged() -> Refusal {
  refused(
    StatusCode::SERVICE_UNAVAILABLE,
    "not-ready",
    "The web unit did not answer, so the key was not judged.",
  )
}

/// Whether the unit the key belongs to holds the relation on the object, alone or acting for the account named: a
/// refusal 403 where it does not, or the key is none the web unit knows, and 503 where it is not asked.
pub(super) async fn holds(
  receiver: &Receiver,
  key: &str,
  relation: &str,
  object: &str,
  acting_for: Option<i64>,
) -> Result<(), Refusal> {
  let person = acting_for.map(relations::user);
  let verdict = receiver
    .units()
    .web
    .caller_verdict(key, relation, object, person.as_deref())
    .await
    .map_err(|_| unjudged())?;

  match (verdict.caller, verdict.holds) {
    (Some(_), true) => Ok(()),
    (None, _) => Err(forbidden("The key is none the web unit knows.")),
    (Some(_), false) => Err(forbidden(match acting_for {
      Some(_) => "The unit behind the key does not act for that account here.",
      None => "The unit behind the key holds no relation for this call.",
    })),
  }
}

/// The account a key's call acts for, asked of the web unit: the unit acts for the account and the account holds the
/// relation on what is its own.
pub(super) async fn acts_for(
  receiver: &Receiver,
  key: &str,
  relation: &str,
  account: i64,
) -> Result<(), Refusal> {
  holds(receiver, key, relation, &relations::person(account), Some(account)).await
}

/// A request let in under a key, judged: the credential it stands under and what it was checked for, left on the
/// request. Only where the platform judges by the web unit's relation store is a key anything but an unknown bearer.
pub(super) async fn admit(receiver: &Receiver, key: &str, request: &mut Request) -> Result<(), Refusal> {
  let unknown =
    || refused(StatusCode::UNAUTHORIZED, "unauthorized", "The bearer token is missing or wrong.");

  if !receiver.platform_mode().judges() {
    return Err(unknown());
  }

  let kind = kind_of(request.method(), request.uri().path());
  let relation = relation_of(request.method());

  holds(receiver, key, relation, kind.object(), None).await?;

  let acting = named(request.headers(), request.uri().query());

  if let Some(account) = acting {
    acts_for(receiver, key, relation, account).await?;
  }

  let extensions = request.extensions_mut();

  extensions.insert(Credential::Key(kind));
  extensions.insert(Key(key.into()));
  extensions.insert(ActedFor(acting));

  Ok(())
}

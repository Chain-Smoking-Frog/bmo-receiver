//! The one way a write route reaches a room (docs/receiver.md, 「Console rooms and accounts」; docs/api.md, 「Rooms」):
//! every route that changes a room, a message in it or what is kept of it is handed the room through the guard here,
//! which reads who the write acts for off the request and refuses another account's private room before the handler
//! holds anything. Who acts is the account the call names, as `account` or `by` in its query or body or as the relay's
//! `Owner-Key`, all of them one account where several are named; the owner on his own road; or no one, the
//! deployment's own platform grant: a unit acting as itself under the receiver's token (docs/receiver.md, 「Who
//! governs a room」). A call under a unit's key has no platform grant: with no account named it acts as the unit, which
//! must hold the `editor` relation on the room, and with one the unit must act for that account.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use axum::{
  body::{Body, Bytes},
  extract::{FromRequest, FromRequestParts, Multipart, Path, Request, rejection::BytesRejection},
  http::{Extensions, HeaderMap, HeaderValue, StatusCode, header::CONTENT_TYPE},
};
use receiver_codes::RoomAccountRefusal;
use serde_json::Value;

use super::keys::{self, ActedFor, Key};
use super::{Refusal, Served, code, refused, store, unit};
use crate::accounts::{self, Privacy};
use crate::receiver::{NotReceived, Receiver};

/// Who a write acts for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Actor {
  /// An account the console acts for.
  Account(i64),
  /// No account named: the deployment's own platform grant, a unit acting as itself, refused in no room.
  Platform,
}

/// Who a write acts for and what it carries: the one way a write route reads its body, so no route that changes a
/// room reads one without the guard. A body of words is read whole; a multipart form is left unread, for its route to
/// read as it arrives (docs/api.md, 「Sends」).
pub(super) struct Writer {
  actor: Actor,
  body: Bytes,
  /// The form left unread, held so the writer is shared across the handler's waits.
  form: Mutex<Option<Body>>,
  kind: Option<HeaderValue>,
  /// The request's extensions, the ceiling the route reads its body under among them.
  extensions: Extensions,
  /// The key of the unit the call was let in under, where it was let in under a key.
  key: Option<Arc<str>>,
  /// The account the call was checked to act for as it was let in, where it named one in its header or its query.
  checked: Option<i64>,
}

/// Whether the account may change the room as far as its privacy goes: a shared room, or the account's own private
/// one. A store that does not answer refuses.
pub(super) async fn open_to(receiver: &Receiver, account: i64, room: i64) -> Result<bool, Refusal> {
  Ok(match accounts::privacy(receiver, room).await.map_err(reached)? {
    Privacy::Shared => true,
    Privacy::Of(own) if own == account => {
      crate::relations::owns_room(receiver, account, room).await.map_err(unit)?
    }
    Privacy::Of(_) | Privacy::Sealed => false,
  })
}

/// A room a write may change, refused before the handler holds it where it is another account's private room: the
/// one way a write route on `/rooms/{roomId}` reaches its room.
pub(super) struct WritableRoom {
  pub room: i64,
  pub writer: Writer,
}

fn bad(why: &str) -> Refusal {
  refused(StatusCode::BAD_REQUEST, "bad-request", why)
}

// A body the framework could not read: past the ceiling the route reads its body under is 413 `too-large`
// (docs/api.md, 「Sends」), anything else not the shape the route takes.
fn unread(why: &BytesRejection) -> Refusal {
  match why.status() {
    StatusCode::PAYLOAD_TOO_LARGE => refused(StatusCode::PAYLOAD_TOO_LARGE, "too-large", &why.body_text()),
    _ => bad(&why.body_text()),
  }
}

fn reached(why: NotReceived) -> Refusal {
  match why {
    NotReceived::Store(why) => store(why),
    why => refused(StatusCode::BAD_GATEWAY, "upstream-failed", &why.to_string()),
  }
}

// An account as one field of a request names it: a whole number, or one written as decimal text. A field absent,
// null or blank names none; any other value is refused, so a field that names something is never read as no one.
fn account_of(field: &str, named: Option<&Value>) -> Result<Option<i64>, Refusal> {
  let refusal = || bad(&format!("{field} names an account by its number"));

  match named {
    None | Some(Value::Null) => Ok(None),
    Some(Value::String(text)) if text.trim().is_empty() => Ok(None),
    Some(Value::String(text)) => text.trim().parse::<i64>().map(Some).map_err(|_| refusal()),
    Some(Value::Number(number)) => number.as_i64().map(Some).ok_or_else(refusal),
    Some(_) => Err(refusal()),
  }
}

/// The account a field of a read's query names, as a write's is read: none where it is blank, refused 400 where it
/// holds anything but an account's number.
pub(super) fn queried_account(field: &str, text: &str) -> Result<Option<i64>, Refusal> {
  account_of(field, Some(&Value::String(text.to_owned())))
}

/// The account the relay's `Owner-Key` names: none where the header is absent or blank, refused 400 where it holds
/// anything but an account's number.
pub(super) fn keyed_account(headers: &HeaderMap) -> Result<Option<i64>, Refusal> {
  let Some(value) = headers.get("owner-key") else {
    return Ok(None);
  };
  let text = value.to_str().map_err(|_| bad("Owner-Key names an account by its number"))?;

  account_of("Owner-Key", Some(&Value::String(text.to_owned())))
}

// Whether a request carries a multipart form, which its route reads as it arrives.
fn is_form(headers: &HeaderMap) -> bool {
  headers
    .get(CONTENT_TYPE)
    .and_then(|kind| kind.to_str().ok())
    .is_some_and(|kind| kind.trim_start().to_ascii_lowercase().starts_with("multipart/form-data"))
}

// The account the request names in its query, its body and the relay's `Owner-Key`: refused where one of them
// names something that is no account's number, and where they name different ones.
fn named_in(headers: &HeaderMap, query: Option<&str>, body: &Bytes) -> Result<Option<i64>, Refusal> {
  let queried: HashMap<String, String> =
    serde_urlencoded::from_str(query.unwrap_or_default()).unwrap_or_default();
  let bodied: Value = if body.is_empty() {
    Value::Null
  } else {
    serde_json::from_slice(body).unwrap_or(Value::Null)
  };
  let mut named = vec![];

  for field in ["account", "by"] {
    named.push(account_of(field, queried.get(field).map(|text| Value::String(text.clone())).as_ref())?);
    named.push(account_of(field, bodied.get(field))?);
  }

  named.push(keyed_account(headers)?);

  let named = named.into_iter().flatten().collect::<Vec<i64>>();

  match named.split_first() {
    None => Ok(None),
    Some((first, rest)) if rest.iter().all(|other| other == first) => Ok(Some(*first)),
    Some(_) => Err(bad("a write names one account, in its query, its body or Owner-Key alike")),
  }
}

impl Writer {
  /// The account the write acts for, where it names one.
  pub fn account(&self) -> Option<i64> {
    match self.actor {
      Actor::Account(account) => Some(account),
      Actor::Platform => None,
    }
  }

  /// The body of words the write carries; empty for a form.
  pub fn body(&self) -> &Bytes {
    &self.body
  }

  /// The write for the account a form names where the request named none, refused where it named another.
  pub fn for_account(mut self, account: Option<i64>) -> Result<Self, Refusal> {
    match (self.actor, account) {
      (_, None) => Ok(self),
      (Actor::Account(named), Some(account)) if named != account => {
        Err(bad("a write names one account, in its query, its body or Owner-Key alike"))
      }
      (_, Some(account)) => {
        self.actor = Actor::Account(account);
        Ok(self)
      }
    }
  }

  /// A room the write changes, refused 403 `private-room` where it is another account's private room, or a sealed
  /// one, for any account; the platform grant is refused nowhere. A private room is the account's own where the
  /// record keeps it private to that account and the relation store holds the account its owner, the tuple the
  /// receiver writes as it keeps the room private (`crate::relations::room_synced`); a store that does not answer
  /// refuses 502 `upstream-failed`.
  pub async fn room(&self, receiver: &Receiver, room: i64) -> Result<(), Refusal> {
    let Actor::Account(account) = self.actor else {
      return self.unit_holds(receiver, room).await;
    };

    if let Some(key) = self.key.as_deref().filter(|_| self.checked != Some(account)) {
      keys::acts_for(receiver, key, "editor", account).await?;
    }

    match open_to(receiver, account, room).await? {
      true => Ok(()),
      false => Err(code(&RoomAccountRefusal::PrivateRoom { room, account })),
    }
  }

  // A call that names no account, under a unit's key: the unit acts as itself, and does so in the room where the
  // web unit says it holds `editor` on it. A call under the receiver's token or the console relay's names no
  // key and is refused in no room.
  async fn unit_holds(&self, receiver: &Receiver, room: i64) -> Result<(), Refusal> {
    match self.key.as_deref() {
      Some(key) => keys::holds(receiver, key, "editor", &crate::relations::room(room), None).await,
      None => Ok(()),
    }
  }

  /// The multipart form the write carries, to be read as it arrives under the ceiling its route sets; a body of
  /// words is no form, and a form is read once.
  pub async fn form(&mut self) -> Result<Multipart, Refusal> {
    let body = self
      .form
      .get_mut()
      .unwrap_or_else(PoisonError::into_inner)
      .take()
      .ok_or_else(|| bad("the request carries no multipart form"))?;
    let mut request = Request::new(body);

    *request.extensions_mut() = self.extensions.clone();

    if let Some(kind) = self.kind.clone() {
      request.headers_mut().insert(CONTENT_TYPE, kind);
    }

    Multipart::from_request(request, &()).await.map_err(|why| bad(&why.body_text()))
  }
}

impl FromRequest<Served> for Writer {
  type Rejection = Refusal;

  async fn from_request(request: Request, served: &Served) -> Result<Self, Refusal> {
    let headers = request.headers().clone();
    let query = request.uri().query().map(str::to_owned);
    let extensions = request.extensions().clone();
    let key = extensions.get::<Key>().map(|key| key.0.clone());
    let checked = extensions.get::<ActedFor>().and_then(|acted| acted.0);
    let (body, form) = if is_form(&headers) {
      (Bytes::new(), Some(request.into_body()))
    } else {
      (Bytes::from_request(request, served).await.map_err(|why| unread(&why))?, None)
    };
    let actor = match named_in(&headers, query.as_deref(), &body)? {
      Some(account) => Actor::Account(account),
      None => Actor::Platform,
    };

    Ok(Self {
      actor,
      body,
      form: Mutex::new(form),
      kind: headers.get(CONTENT_TYPE).cloned(),
      extensions,
      key,
      checked,
    })
  }
}

impl FromRequest<Served> for WritableRoom {
  type Rejection = Refusal;

  async fn from_request(request: Request, served: &Served) -> Result<Self, Refusal> {
    let (mut parts, body) = request.into_parts();
    let Path(params) = Path::<HashMap<String, String>>::from_request_parts(&mut parts, served)
      .await
      .map_err(|why| bad(&why.body_text()))?;
    let room = params
      .get("roomId")
      .and_then(|room| room.trim().parse::<i64>().ok())
      .ok_or_else(|| bad("a room is named by its number"))?;
    let writer = Writer::from_request(Request::from_parts(parts, body), served).await?;

    writer.room(&served.receiver, room).await?;

    Ok(Self { room, writer })
  }
}

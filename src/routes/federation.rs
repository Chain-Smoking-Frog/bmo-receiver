//! The routes another server of a federated room reaches (docs/federation.md). They stand outside the bearer
//! check: each but the key document is answered only to a request signed with the asking server's key.

use std::collections::BTreeMap;

use ::federation::events::Event;
use ::federation::ids::{EventId, RoomId, ServerName};
use ::federation::keys::{KeyDocument, PublicKey};
use ::federation::resolve::{Resolution, resolve};
use ::federation::tokens::{InviteToken, Request, RequestSignature};
use axum::{
  Router,
  body::{Body, Bytes},
  extract::{DefaultBodyLimit, Path, State},
  http::{HeaderMap, Method, Uri, header},
  response::{IntoResponse, Json, Response},
  routing::{get, post, put},
};
use receiver_codes::FederationRefusal;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Refusal, code, read, store as failed};
use crate::federation::intake::{self, NotTaken};
use crate::federation::{Federation, store};
use crate::now_ms;
use crate::receiver::Receiver;

// The most bytes a request's body holds: a full batch of the largest events.
const BODY_BYTES: usize = 8 * 1024 * 1024;
// What one server may ask in a minute, and how often key documents are fetched for all and for one.
const REQUESTS: u32 = 600;
const FETCHES: u32 = 60;
const FETCHES_OF_ONE: u32 = 6;

pub fn routes(receiver: Receiver) -> Router {
  Router::new()
    .route("/federation/v1/server", get(server))
    .route("/federation/v1/events", put(events))
    .route("/federation/v1/rooms/{room}/missing", post(missing))
    .route("/federation/v1/rooms/{room}/join", post(join))
    .route("/federation/v1/media/{hash}", get(media))
    .layer(DefaultBodyLimit::max(BODY_BYTES))
    .with_state(receiver)
}

fn federation(receiver: &Receiver) -> Result<&Federation, Refusal> {
  receiver
    .federation()
    .map(|federation| &**federation)
    .ok_or_else(|| code(&FederationRefusal::FederationOff))
}

fn unsigned(why: impl std::fmt::Display) -> Refusal {
  code(&FederationRefusal::FederationUnsigned {
    why: why.to_string(),
  })
}

fn not_taken(why: NotTaken) -> Refusal {
  match why {
    NotTaken::Store(fault) => failed(fault),
    NotTaken::NoRoom => code(&FederationRefusal::FederationUnknown),
    why => code(&FederationRefusal::FederationDenied {
      why: why.to_string(),
    }),
  }
}

/// The server a request is from and the key it was verified with.
struct Asker {
  server: ServerName,
  key: PublicKey,
}

// The origin's key document, read again where the one held is over or names another key.
async fn document(
  receiver: &Receiver,
  federation: &Federation,
  origin: &ServerName,
  key: &PublicKey,
) -> Result<KeyDocument, Refusal> {
  let now = now_ms();
  let held = store::document(receiver.db(), origin).await.map_err(failed)?;
  if let Some(held) = held.filter(|held| held.body.keys.signing == *key && held.verify(origin, now).is_ok())
  {
    return Ok(held);
  }
  let allowed = federation.rates.take(&format!("fetch:{origin}"), FETCHES_OF_ONE, now)
    && federation.rates.take("fetch", FETCHES, now);
  if !allowed {
    let server = origin.to_string();

    return Err(code(&FederationRefusal::FederationRate { server }));
  }
  let fetched = federation.client.key_document(origin).await.map_err(unsigned)?;
  fetched.verify(origin, now).map_err(unsigned)?;
  store::keep_document(receiver.db(), &fetched).await.map_err(failed)?;

  Ok(fetched)
}

async fn signed(
  receiver: &Receiver,
  method: &Method,
  uri: &Uri,
  headers: &HeaderMap,
  content: Option<&Value>,
) -> Result<Asker, Refusal> {
  let federation = federation(receiver)?;
  let written = headers
    .get(header::AUTHORIZATION)
    .and_then(|value| value.to_str().ok())
    .ok_or_else(|| unsigned("it carries no signature"))?;
  let signature = RequestSignature::parse(written).map_err(unsigned)?;
  if signature.destination != federation.name {
    return Err(unsigned("it is signed for another server"));
  }
  let document = document(receiver, federation, &signature.origin, &signature.key).await?;
  let request = Request {
    method: method.as_str(),
    path: uri.path(),
    content,
  };
  signature
    .verify(request, &federation.name, &document.body.keys.signing)
    .map_err(unsigned)?;
  if !federation.rates.take(signature.origin.as_str(), REQUESTS, now_ms()) {
    let server = signature.origin.to_string();

    return Err(code(&FederationRefusal::FederationRate { server }));
  }

  Ok(Asker {
    server: signature.origin,
    key: signature.key,
  })
}

async fn server(State(receiver): State<Receiver>) -> Result<Response, Refusal> {
  let document = federation(&receiver)?.key_document(now_ms()).map_err(failed)?;

  Ok(Json(document).into_response())
}

// A room this server holds, as it stands.
async fn held(receiver: &Receiver, room: RoomId) -> Result<(Vec<Event>, Resolution), Refusal> {
  if !store::holds(receiver.db(), room).await.map_err(failed)? {
    return Err(code(&FederationRefusal::FederationUnknown));
  }
  let events = store::events(receiver.db(), room).await.map_err(failed)?;
  let resolution = resolve(room, &events).map_err(|why| not_taken(why.into()))?;

  Ok((events, resolution))
}

fn member(room: &Resolution, server: &ServerName) -> Result<(), Refusal> {
  if room.state.current_servers().contains(server) {
    return Ok(());
  }

  Err(code(&FederationRefusal::FederationNotMember {
    server: server.to_string(),
  }))
}

#[derive(Deserialize)]
struct Sent {
  events: Vec<Event>,
}

/// Events another server sends, those of a room this one holds taken in. Each event is judged by its own
/// signature, not by who sends it: one may arrive before the join that brought its server in.
async fn events(
  State(receiver): State<Receiver>,
  method: Method,
  uri: Uri,
  headers: HeaderMap,
  body: Bytes,
) -> Result<Response, Refusal> {
  let content = read::<Value>(&body)?;
  let asker = signed(&receiver, &method, &uri, &headers, Some(&content)).await?;
  let sent = read::<Sent>(&body)?;
  let mut rooms: BTreeMap<RoomId, Vec<Event>> = BTreeMap::new();
  for event in sent.events {
    if let Ok(room) = event.room_id() {
      rooms.entry(room).or_default().push(event);
    }
  }

  let mut kept = 0;
  for (room, events) in rooms {
    if !store::holds(receiver.db(), room).await.map_err(failed)? {
      continue;
    }
    let taken = intake::take(&receiver, room, events, Some(&asker.server)).await.map_err(not_taken)?;
    kept += taken.kept.len();
  }

  Ok(Json(json!({ "kept": kept })).into_response())
}

#[derive(Deserialize)]
struct Have {
  have: Vec<EventId>,
}

/// The events of a room that are not among or before those the asking server has, oldest first.
async fn missing(
  State(receiver): State<Receiver>,
  Path(room): Path<String>,
  method: Method,
  uri: Uri,
  headers: HeaderMap,
  body: Bytes,
) -> Result<Response, Refusal> {
  let content = read::<Value>(&body)?;
  let asker = signed(&receiver, &method, &uri, &headers, Some(&content)).await?;
  let asked = read::<Have>(&body)?;
  let room: RoomId = room.parse().map_err(|_| code(&FederationRefusal::FederationUnknown))?;
  let (events, known) = held(&receiver, room).await?;
  member(&known, &asker.server)?;

  Ok(Json(intake::page(&events, &known, asked.have)).into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Joining {
  /// The invite to be shown where a join on it would follow.
  Token(InviteToken),
  /// The join written there, signed by the joining server.
  Join(Event),
}

/// A server's way in: it asks with its invite where its join follows, then sends the join and is answered every
/// event of the room.
async fn join(
  State(receiver): State<Receiver>,
  Path(room): Path<String>,
  method: Method,
  uri: Uri,
  headers: HeaderMap,
  body: Bytes,
) -> Result<Response, Refusal> {
  let content = read::<Value>(&body)?;
  let asker = signed(&receiver, &method, &uri, &headers, Some(&content)).await?;
  let room: RoomId = room.parse().map_err(|_| code(&FederationRefusal::FederationUnknown))?;
  match read::<Joining>(&body)? {
    Joining::Token(token) => {
      let (prev, depth) = intake::join_place(&receiver, room, &token).await.map_err(not_taken)?;

      Ok(Json(json!({ "prev": prev, "depth": depth })).into_response())
    }
    Joining::Join(join) => {
      if join.body.origin != asker.server {
        let why = "a server joins its own people alone".to_owned();

        return Err(code(&FederationRefusal::FederationDenied { why }));
      }
      let events = intake::accept_join(&receiver, room, join, &asker.key).await.map_err(not_taken)?;

      Ok(Json(events).into_response())
    }
  }
}

/// An encrypted file of a room the asking server is in.
async fn media(
  State(receiver): State<Receiver>,
  Path(hash): Path<String>,
  method: Method,
  uri: Uri,
  headers: HeaderMap,
) -> Result<Response, Refusal> {
  let asker = signed(&receiver, &method, &uri, &headers, None).await?;
  let unknown = || code(&FederationRefusal::FederationUnknown);
  // Read as the digest it is before it names a file.
  let hash: ::federation::crypto::BlobId = hash.parse().map_err(|_| unknown())?;
  let rooms = store::media_rooms(receiver.db(), &hash.to_string()).await.map_err(failed)?;
  let mut served = false;
  for room in rooms {
    served |= member(&held(&receiver, room).await?.1, &asker.server).is_ok();
  }
  if !served {
    return Err(unknown());
  }
  let path = federation(&receiver)?.folder.join("media").join(hash.to_string());
  let bytes = tokio::fs::read(path).await.map_err(|_| unknown())?;

  Ok(([(header::CONTENT_TYPE, "application/octet-stream")], Body::from(bytes)).into_response())
}

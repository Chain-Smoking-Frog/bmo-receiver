//! A room as the receiver holds it (`docs/api.md`, 「Rooms」): a person's private room, one room, the agents
//! answering it, one message, the chat providers it is on, and a room added on a chat service in a mode. Any chat
//! reads as a room; one never registered reads as one whose registration is gone, and the work filed from it
//! reaches the owner's private chat instead. What a provider offers a room added on it, the rooms and the contacts
//! of its account and the conversations it starts, is read off its declaration, never off its name.

use std::collections::BTreeSet;

use axum::{
  body::Bytes,
  extract::{Path, RawQuery, State},
  http::{HeaderMap, StatusCode},
};
use bmo_chat_client::{
  AccountRoomsQuery, ChatCapability, ChatContactKind, ChatDeclaration, ChatMessengerAccount, ChatStart,
  ChatStartRequest, ClientFailure, ContactsQuery, ErrorCode, PeopleQuery, ProviderRoom,
};
use receiver_codes::{RoomAdditionRefusal, RoomMembersRefusal, SupervisorRefusal};
use receiver_policy::kept::KEPT;
use receiver_ports::chat::Chat;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
  Accepted, Answered, Refusal, Served, answered, code, query, read, refused, room_unread, store,
};
use crate::Fault;
use crate::accounts;
use crate::listings::Read;
use crate::receiver::wake::agents;
use crate::receiver::{NotReceived, Receiver, reads, rows};
use crate::roads::{Road, providers};
use crate::roads::{added, avatar, brief, held, keeping, listed, own_program, program_room};
use crate::routes::say::known;
use crate::routes::writable::{WritableRoom, queried_account};

// The routes whose readings of a room the journal names, so a listing asked for a screen says which screen asked.
const ANSWERERS: &str = "the route /rooms/{roomId}/answerers";
const AVATAR_MODE: &str = "the route /rooms/{roomId}/avatar-mode";
const LEADERS: &str = "the route /rooms/{roomId}/leaders";
const MEMBERS: &str = "the route /rooms/{roomId}/members";
const ROOM_PAGES: &str = "the route /providers/{key}/rooms";
const ROOM_PAGE: u32 = 100;
const CONTACT_PAGES: &str = "the route /providers/{key}/contacts";

// A read of the room that could not be made because a unit it reaches did not answer.
fn reached(why: NotReceived) -> Refusal {
  refused(StatusCode::BAD_GATEWAY, "upstream-failed", &why.to_string())
}

// The refusal of a private room not found: the record keeps none for the account, or no account is linked to the
// sender; never another person's room in its place.
// A private room not found because a unit the finding asks did not answer.
fn unfound(why: String) -> Refusal {
  refused(StatusCode::BAD_GATEWAY, "upstream-failed", &why)
}

pub fn no_private_room(what: &str) -> Refusal {
  refused(StatusCode::NOT_FOUND, "private-room-missing", &format!("{what} has no private room"))
}

/// An account's private room, found the same way for everyone (`docs/api.md`, 「Private rooms」).
pub async fn private_room(State(served): State<Served>, Path(account): Path<i64>) -> Answered {
  let receiver: Receiver = (*served.receiver).clone();
  let room = accounts::private_room_found(&receiver, account).await.map_err(unfound)?;
  let room = room.ok_or_else(|| no_private_room(&format!("account {account}")))?;

  answered(json!({ "account": account, "room": room }))
}

/// The owner as a sender: the number every road knows him by, which a line of words names him by, and every sender
/// of his account beside it (`docs/api.md`, 「Private rooms」).
pub async fn owner(State(served): State<Served>) -> Answered {
  let receiver = &served.receiver;
  let senders = accounts::owner_senders(receiver).await;

  answered(json!({ "sender": receiver.owner_id(), "senders": senders }))
}

/// A sender's private room: the private room of the account the web unit links the sender to, the owner's sender as
/// anyone's (`docs/api.md`, 「Private rooms」).
pub async fn sender_private_room(State(served): State<Served>, Path(sender): Path<i64>) -> Answered {
  let receiver: Receiver = (*served.receiver).clone();
  let account = accounts::account_of_sender(&receiver, sender).await.map_err(reached)?;
  let Some(account) = account else {
    return Err(no_private_room(&format!("sender {sender}")));
  };
  let room = accounts::private_room_found(&receiver, account).await.map_err(unfound)?;
  let room = room.ok_or_else(|| no_private_room(&format!("account {account}")))?;

  answered(json!({ "account": account, "room": room }))
}

/// What a room is to the deployment, in the shape the room list answers.
pub async fn room(State(served): State<Served>, Path(room): Path<i64>) -> Answered {
  let receiver: Receiver = (*served.receiver).clone();

  room_read(&receiver, room).await.and_then(answered)
}

// A room as `GET /rooms/{roomId}` answers it.
async fn room_read(receiver: &Receiver, room: i64) -> Result<Value, Refusal> {
  let db = receiver.db();
  let listened = receiver.listens(room).await.map_err(store)?;
  let line = reads::line(db, room).await.map_err(store)?;
  let pinned = crate::receiver::pinned::pinned(db).await.map_err(store)?;
  let supervisors = crate::receiver::figures::answerers(db, room).await.map_err(store)?;
  let added = added::is_added(db, room).await.map_err(store)?;
  let privacy = accounts::privacy(receiver, room).await.map_err(reached)?;
  let known = Known {
    title: line.title,
    message_count: line.message_count,
    last_message_at: line.last_message_at,
    pinned: pinned.contains(&room),
    supervisors,
    listened,
    added,
    privacy,
  };

  room_view(receiver, room, known).await
}

// What a caller of `room_view` has already read of a room.
pub(super) struct Known {
  pub title: Option<String>,
  pub message_count: i64,
  pub last_message_at: Option<i64>,
  pub pinned: bool,
  pub supervisors: Vec<String>,
  pub listened: bool,
  pub added: bool,
  pub privacy: accounts::Privacy,
}

// A room in the shape the room list and `GET /rooms/{roomId}` answer it.
pub(super) async fn room_view(receiver: &Receiver, room: i64, known: Known) -> Result<Value, Refusal> {
  let db = receiver.db();
  let registered = rows::is_registered(db, room).await.map_err(store)?;
  let work = rows::KeptWorkRoom::of(room, None, registered);
  let senders = reads::senders(db, room).await.map_err(store)?;
  let person_and_supervisor =
    accounts::person_and_supervisor(receiver, room, known.privacy).await.map_err(store)?;
  let own_program = own_program::own_program(db, room).await.map_err(store)?;
  let on_list = listed::listed(db, room).await.map_err(store)?;
  let holder = held::holder(db, room).await.map_err(store)?;
  let avatar_mode = receiver.roads().avatar_on(room).await;
  let brief = brief::brief(db, room).await.map_err(store)?;
  let program_room = program_room::link_of(db, room).await.map_err(store)?.map(|link| link.home);
  let federated = receiver.roads().federated(room).await.map_err(room_unread)?;
  let pair = crate::receiver::wake::agents::kept_pair(receiver, room).await.map_err(room_unread)?;

  Ok(json!({
    "id": room,
    "title": known.title,
    "messageCount": known.message_count,
    "lastMessageAt": known.last_message_at,
    "pinned": known.pinned,
    "senders": senders,
    "supervisors": known.supervisors,
    "registered": registered,
    "listened": known.listened,
    "workRoom": work.chat_id,
    "added": known.added,
    "privateOf": known.privacy.account(),
    "sealed": known.privacy.sealed(),
    "personAndSupervisor": person_and_supervisor,
    "ownProgram": own_program,
    "listed": on_list,
    "avatarMode": avatar_mode,
    "brief": brief,
    "programRoom": program_room,
    "pair": pair,
    "federated": federated,
    "holder": holder,
  }))
}

/// The agents answering a room: the default answerer, the voice of the room, and every agent named to answer
/// there that is not resting.
pub async fn answerers(State(served): State<Served>, Path(room): Path<i64>) -> Answered {
  let receiver: Receiver = (*served.receiver).clone();

  answered(answerers_json(&receiver, room).await?)
}

// The answerers of a room, as `GET /rooms/{roomId}/answerers` and a room's registration answer them.
async fn answerers_json(receiver: &Receiver, room: i64) -> Result<Value, Refusal> {
  let default = agents::default_designated(receiver).await.map_err(reached)?;
  let voice = agents::voice_of(receiver, room, crate::listings::Asked::By(ANSWERERS))
    .await
    .map_err(reached)?;
  // Every supervisor standing in the room, named or by its account there, the ones turned off among them, each
  // with how it stands and the account its words go out in (docs/wake.md, 「Who reaches the session」).
  let awake = agents::awake(receiver).await.map_err(reached)?;
  let named = agents::named_among(receiver.db(), room, &awake).await.map_err(reached)?;
  let accounted = agents::accounted_in(receiver, room, &awake, crate::listings::Asked::By(ANSWERERS))
    .await
    .map_err(room_unread)?;
  let off = agents::turned_off(receiver.db(), room).await.map_err(reached)?;
  let owner_voice = added::owner_voice(receiver.db(), receiver.roads(), room).await.map_err(store)?;
  // The account each one's words go out in, by the one rule a send reads (docs/receiver.md, 「A room's chat
  // providers」); on the record alone no chat account carries them: each agent's words stand under its own number.
  let service = match receiver.roads().own(room).await.map_err(room_unread)? {
    Some(Road::Service(key)) => Some(key),
    _ => None,
  };
  let mut standing: Vec<&agents::Designated> = named.iter().collect();

  for agent in &accounted {
    if !standing.iter().any(|one| one.name == agent.name) {
      standing.push(agent);
    }
  }

  let mut listed: Vec<Value> = Vec::with_capacity(standing.len());

  for agent in &standing {
    let by_account = accounted.iter().any(|one| one.name == agent.name);
    let speaking = match &service {
      Some(key) => Some(
        crate::chat::reply::speaking(
          receiver,
          key,
          &agent.name,
          room,
          crate::listings::Asked::By(ANSWERERS),
        )
        .await
        .map_err(room_unread)?,
      ),
      None => None,
    };
    let voice = match speaking {
      Some(crate::chat::reply::Speaking::Voiceless(_)) => "none",
      Some(speaking) if speaking.own_account() => "own-account",
      Some(_) => "owner-account",
      None => "record",
    };
    let voiceless = match speaking {
      Some(crate::chat::reply::Speaking::Voiceless(why)) => Some(why.code()),
      _ => None,
    };

    let own_program = own_program::supervisor_own_program(receiver.db(), &agent.name, room)
      .await
      .map_err(store)?;

    listed.push(json!({
      "agentName": agent.name,
      "defaultAnswerer": agent.default_answerer,
      "named": named.iter().any(|one| one.name == agent.name),
      "byAccount": by_account,
      "on": !off.contains(&agent.name),
      "voice": voice,
      "voiceless": voiceless,
      "ownProgram": own_program,
    }));
  }

  Ok(json!({
    "default": default.name,
    "voice": voice,
    "items": listed,
    "more": false,
    "ownerVoice": owner_voice.map(|blocked| json!({
      "code": blocked.code,
      "provider": blocked.provider,
      "label": blocked.label,
      "reason": blocked.reason,
    })),
  }))
}

/// A message said in a room; nothing found where the receiver does not keep it.
pub async fn message(State(served): State<Served>, Path((room, message)): Path<(i64, i64)>) -> Answered {
  let receiver: Receiver = (*served.receiver).clone();
  let Some(shaped) = message_shape(&receiver, room, message).await.map_err(store)? else {
    return Err(refused(
      StatusCode::NOT_FOUND,
      "not-found",
      &format!("The receiver keeps no message {message} in room {room}."),
    ));
  };

  answered(shaped)
}

/// One message in the one message shape; none where the room keeps no such message.
pub async fn message_shape(receiver: &Receiver, room: i64, message: i64) -> Result<Option<Value>, Fault> {
  let Some(kept) = reads::message_of(receiver.db(), room, message).await? else {
    return Ok(None);
  };

  super::console::message_shape(receiver, room, &kept).await.map(Some)
}

/// Every chat provider a room may be on, each by its key and what it is called (docs/receiver.md, 「A room's chat
/// providers」).
pub async fn providers(State(served): State<Served>) -> Answered {
  let receiver: Receiver = (*served.receiver).clone();
  let items: Vec<Value> = providers::every(receiver.roads())
    .await
    .into_iter()
    .map(|provider| {
      json!({
        "key": provider.key,
        "label": provider.label,
        "can": provider.can,
        "listsRooms": provider.lists_rooms,
        "listsContacts": provider.lists_contacts,
        "findsPeople": provider.finds_people,
        "startsChats": provider.starts_chats,
        "startsGroups": provider.starts_groups,
        "fileBytes": provider.file_bytes,
        "registration": provider.registration,
        "nodeProbe": provider.node_probe,
        "signIn": provider.sign_in,
        "accountWays": provider.account_ways,
      })
    })
    .collect();

  answered(json!({ "items": items, "more": false }))
}

// A call on a chat service that did not answer.
fn unanswered(key: &str, why: impl std::fmt::Display) -> Refusal {
  refused(
    StatusCode::BAD_GATEWAY,
    "upstream-failed",
    &format!("The {key} road did not answer: {why}"),
  )
}

// The messenger account the person a listing or a start is for set on the chat service (docs/receiver.md, 「A person's
// messenger account」): none for a call for the service's own account or a person who set none, and the call refused
// where it could not be read.
async fn messenger_of(
  receiver: &Receiver,
  account: Option<i64>,
  key: &str,
) -> Result<Option<ChatMessengerAccount>, Refusal> {
  let Some(account) = account else { return Ok(None) };

  receiver.roads().messenger_of(account, key).await.map_err(|why| unanswered(key, why))
}

// What a chat service declares of itself now; a service that does not answer is no service to add a room on.
async fn declared_now(receiver: &Receiver, key: &str) -> Result<ChatDeclaration, Refusal> {
  receiver
    .roads()
    .declaration_now(key)
    .await
    .ok_or_else(|| unanswered(key, "its declaration"))
}

// Whether the receiver holds a room: one added, one the record keeps a message of, or one kept as an account's
// private room. A title alone is not held: a service's answer can leave one for a room never added or since
// removed. The receiver's own record answers it, never the provider.
async fn holds(receiver: &Receiver, room: i64, added: &BTreeSet<i64>) -> Result<bool, Refusal> {
  if added.contains(&room) || reads::spoken(receiver.db(), room).await.map_err(store)? {
    return Ok(true);
  }

  let kept = accounts::kept_privacy(receiver.db(), room).await.map_err(store)?;

  Ok(matches!(kept, Some(accounts::Privacy::Of(_))))
}

// A screen's list that stands kept nowhere and is being read now: the plain sentence that says so, while the
// reading goes on beside the answer (`docs/receiver.md`, 「A listing is read beside the call」). The screen reads
// it again once the list comes in.
fn unread(key: &str, span: std::time::Duration) -> Refusal {
  refused(
    StatusCode::SERVICE_UNAVAILABLE,
    "not-ready",
    &format!(
      "The {key} road is still reading the list: nothing has come within {} s. Read it again in a moment.",
      span.as_secs()
    ),
  )
}

// The page a listing brought, or the refusal of a reading that brought none: `unlisted` where the service says it
// lists no such thing.
fn listed_page<T>(
  receiver: &Receiver,
  key: &str,
  listed: Read<T>,
  unlisted: impl FnOnce() -> Refusal,
) -> Result<(T, i64), Refusal> {
  match listed {
    Read::Listed(page, listed_at) => Ok((page, listed_at)),
    Read::Failed(denial)
      if matches!(denial.coded(), Some(ErrorCode::UnsupportedCapability | ErrorCode::NoRoute)) =>
    {
      Err(unlisted())
    }
    Read::Failed(denial) => Err(unanswered(key, &denial.said)),
    Read::Pending | Read::Aged => Err(unread(key, receiver.listings().spans().wait)),
  }
}

// What the road a room stands on calls itself, the chat service's own label.
async fn road_label(receiver: &Receiver, key: &str) -> String {
  receiver.roads().facts(&Road::Service(key.to_owned())).await.label
}

// The page of an account's list a screen asked for, as the journal names it and as much of the listing's key as
// the journal may carry: the messenger account the page is read through stands in the key beside it, and not here.
fn page_of(account: Option<i64>, after: Option<i64>, limit: Option<u32>) -> String {
  let mut subject =
    account.map_or_else(|| "its own account".to_owned(), |account| format!("account {account}"));

  if let Some(after) = after {
    subject.push_str(&format!(" after {after}"));
  }

  if let Some(limit) = limit {
    subject.push_str(&format!(" of {limit}"));
  }

  subject
}

/// The rooms a provider's account is in, or the account the query names through the messenger account its person
/// set, relayed from its own list page by page, each with whether the receiver holds it and whether the receiver
/// added it. Refused where no provider stands under the key, and where the
/// provider does not declare that it lists them.
pub async fn account_rooms(
  State(served): State<Served>,
  Path(key): Path<String>,
  raw: RawQuery,
) -> Answered {
  let asked = query::<AccountRoomsQuery>(raw)?;
  let receiver: Receiver = (*served.receiver).clone();

  if !providers::stands(receiver.roads(), &key) {
    return Err(refused(StatusCode::NOT_FOUND, "not-found", &format!("No provider stands under {key}.")));
  }

  let Some(service) = receiver.roads().chats().road(&key) else {
    let label = receiver.roads().facts(&Road::Record).await.label;

    return Err(code(&RoomAdditionRefusal::RoomsUnlisted { label }));
  };
  let declared = declared_now(&receiver, &key).await?;

  if !added::lists_rooms(&declared) {
    return Err(code(&RoomAdditionRefusal::RoomsUnlisted {
      label: declared.label,
    }));
  }

  // The messenger account the listing goes through is the one its person set, never one the caller names.
  let messenger = messenger_of(&receiver, asked.account_id, &key).await?;
  let asked = asked.through(messenger.as_ref());
  let subject = page_of(asked.account_id, asked.after, asked.limit);
  let spans = receiver.listings().spans().clone();
  let listed = receiver
    .listings()
    .read(
      crate::listings::Asking {
        key: "rooms",
        said: "the rooms",
        road: &key,
        subject: &subject,
        // The page stands per the messenger account it was read through: a person setting another one is not
        // shown the rooms the old account stood on.
        through: messenger.as_ref(),
        room: None,
        asked: crate::listings::Asked::Screen(ROOM_PAGES),
        span: spans.pages,
        wait: spans.wait,
      },
      service.clone(),
      move |service| Box::pin(async move { service.account_rooms(&asked).await }),
    )
    .await;
  let (page, listed_at) = listed_page(&receiver, &key, listed, || {
    code(&RoomAdditionRefusal::RoomsUnlisted {
      label: declared.label,
    })
  })?;
  let added = added::every(receiver.db()).await.map_err(store)?;
  let choices = keeping::room_choices(receiver.db()).await.map_err(store)?;
  let mut items: Vec<Value> = Vec::with_capacity(page.items.len());

  for room in &page.items {
    items.push(json!({
      "id": room.id,
      "title": room.title,
      "privateTo": room.private_to,
      "held": holds(&receiver, room.id, &added).await?,
      "added": added.contains(&room.id),
      "keep": choices.get(&room.id),
    }));
  }

  answered(json!({ "items": items, "more": page.more, "listedAt": listed_at }))
}

/// The contacts of a provider's account, relayed from its own list page by page, each with the one-to-one the
/// account has with it, whether the receiver holds that room and whether it added it. Refused where no
/// provider stands under the key, and where the provider does not declare that it lists them.
pub async fn contacts(State(served): State<Served>, Path(key): Path<String>, raw: RawQuery) -> Answered {
  let asked = query::<ContactsQuery>(raw)?;
  let receiver: Receiver = (*served.receiver).clone();

  if !providers::stands(receiver.roads(), &key) {
    return Err(refused(StatusCode::NOT_FOUND, "not-found", &format!("No provider stands under {key}.")));
  }

  let Some(service) = receiver.roads().chats().road(&key) else {
    let label = receiver.roads().facts(&Road::Record).await.label;

    return Err(code(&RoomAdditionRefusal::ContactsUnlisted { label }));
  };
  let declared = declared_now(&receiver, &key).await?;

  if !added::can(&declared, ChatCapability::ContactList) {
    return Err(code(&RoomAdditionRefusal::ContactsUnlisted {
      label: declared.label,
    }));
  }

  // The messenger account the listing goes through is the one its person set, never one the caller names.
  let messenger = messenger_of(&receiver, asked.account_id, &key).await?;
  let asked = asked.through(messenger.as_ref());
  let subject = page_of(asked.account_id, asked.after, asked.limit);
  let spans = receiver.listings().spans().clone();
  let listed = receiver
    .listings()
    .read(
      crate::listings::Asking {
        key: "contacts",
        said: "the contacts",
        road: &key,
        subject: &subject,
        // The page stands per the messenger account it was read through, as the rooms of an account do.
        through: messenger.as_ref(),
        room: None,
        asked: crate::listings::Asked::Screen(CONTACT_PAGES),
        span: spans.pages,
        wait: spans.wait,
      },
      service.clone(),
      move |service| Box::pin(async move { service.contacts(&asked).await }),
    )
    .await;
  let (page, listed_at) = listed_page(&receiver, &key, listed, || {
    code(&RoomAdditionRefusal::ContactsUnlisted {
      label: declared.label,
    })
  })?;
  let added = added::every(receiver.db()).await.map_err(store)?;
  let mut items: Vec<Value> = Vec::with_capacity(page.items.len());

  for contact in &page.items {
    let held = match contact.room_id {
      Some(room) => holds(&receiver, room, &added).await?,
      None => false,
    };

    items.push(json!({
      "id": contact.id,
      "name": contact.name,
      "kind": match contact.kind {
        ChatContactKind::Person => "person",
        ChatContactKind::Bot => "bot",
      },
      "roomId": contact.room_id,
      "held": held,
      "added": contact.room_id.is_some_and(|room| added.contains(&room)),
    }));
  }

  answered(json!({ "items": items, "more": page.more, "listedAt": listed_at }))
}

/// The people a provider finds on its platform by name, beyond the contacts of the account, asked now in that
/// account alone, through the messenger account its person set, and waited on within the search's bound. Each is a
/// contact a one-to-one start takes, with whether the receiver holds that one-to-one and whether it added it; an
/// empty page found nobody. Nothing is opened and nothing is kept: the person chooses one and starts it. Refused
/// where no provider stands under the key, where the provider does not declare that it finds people, and for a
/// blank name.
pub async fn people(State(served): State<Served>, Path(key): Path<String>, raw: RawQuery) -> Answered {
  let asked = query::<PeopleQuery>(raw)?;
  let receiver: Receiver = (*served.receiver).clone();

  if asked.name.trim().is_empty() {
    return Err(refused(
      StatusCode::BAD_REQUEST,
      "bad-request",
      "A search for people names no one to find.",
    ));
  }

  if !providers::stands(receiver.roads(), &key) {
    return Err(refused(StatusCode::NOT_FOUND, "not-found", &format!("No provider stands under {key}.")));
  }

  let Some(service) = receiver.roads().chats().road(&key) else {
    let label = receiver.roads().facts(&Road::Record).await.label;

    return Err(code(&RoomAdditionRefusal::PeopleUnsearched { label }));
  };
  let declared = declared_now(&receiver, &key).await?;

  if !added::can(&declared, ChatCapability::FindPeople) {
    return Err(code(&RoomAdditionRefusal::PeopleUnsearched {
      label: declared.label,
    }));
  }

  // The search goes through the messenger account its person set, never one the caller names.
  let messenger = messenger_of(&receiver, asked.account_id, &key).await?;
  let asked = PeopleQuery {
    name: asked.name.trim().to_owned(),
    ..asked
  }
  .through(messenger.as_ref());
  let bound = std::time::Duration::from_secs(KEPT.people_search_seconds);
  let found = match tokio::time::timeout(bound, service.people(&asked)).await {
    Ok(Ok(page)) => page,
    Ok(Err(failure)) => {
      return Err(match failure.code() {
        Some(ErrorCode::UnsupportedCapability | ErrorCode::NoRoute) => {
          code(&RoomAdditionRefusal::PeopleUnsearched {
            label: declared.label,
          })
        }
        _ => unanswered(&key, failure),
      });
    }
    Err(_) => return Err(unanswered(&key, format!("no answer came within {} s", bound.as_secs()))),
  };
  let added = added::every(receiver.db()).await.map_err(store)?;
  let mut items: Vec<Value> = Vec::with_capacity(found.items.len());

  for person in &found.items {
    let held = match person.room_id {
      Some(room) => holds(&receiver, room, &added).await?,
      None => false,
    };

    items.push(json!({
      "id": person.id,
      "name": person.name,
      "kind": match person.kind {
        ChatContactKind::Person => "person",
        ChatContactKind::Bot => "bot",
      },
      "roomId": person.room_id,
      "held": held,
      "added": person.room_id.is_some_and(|room| added.contains(&room)),
    }));
  }

  answered(json!({ "items": items, "more": false }))
}

/// A room to add: the chat service it is chosen on, and one of the room as that service numbers it, a
/// contact to start a one-to-one with, or the contacts to start a group with; and its title where the caller names
/// one, which a group needs.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Adding {
  #[serde(default)]
  provider: Option<String>,
  #[serde(default)]
  room_id: Option<i64>,
  #[serde(default)]
  contact_id: Option<i64>,
  #[serde(default)]
  contact_ids: Option<Vec<i64>>,
  #[serde(default)]
  title: Option<String>,
  /// The person's account the room is added through: a room of their messenger account, or a conversation started
  /// in it.
  #[serde(default)]
  account_id: Option<i64>,
  /// The supervisors an agent room answers: a room created on the record alone, with no chat service.
  #[serde(default)]
  supervisors: Option<Vec<String>>,
  /// The account that opens an agent room, its first member.
  #[serde(default)]
  opened_by: Option<i64>,
  /// Whether an agent room stands on the console's room list; unnamed, it does.
  #[serde(default)]
  listed: Option<bool>,
  /// The supervisors of an agent room that keep a program of their own there from its start.
  #[serde(default)]
  own_programs: Option<Vec<String>>,
}

/// What a room to add is chosen as: a room of the account, or a conversation to start.
enum Chosen {
  Room(i64),
  Start(ChatStartRequest),
}

impl Adding {
  // The one choice the body makes; a body naming none, or more than one, is no addition.
  fn chosen(&self) -> Result<Chosen, Refusal> {
    let bad = |why: &str| refused(StatusCode::BAD_REQUEST, "bad-request", why);

    let start = |start| {
      Chosen::Start(ChatStartRequest {
        start,
        account_id: self.account_id,
        messenger_account: None,
      })
    };

    match (self.room_id, self.contact_id, &self.contact_ids) {
      (Some(room), None, None) => Ok(Chosen::Room(room)),
      (None, Some(contact_id), None) => Ok(start(ChatStart::OneToOne { contact_id })),
      (None, None, Some(contact_ids)) => match self.title.as_deref().map(str::trim) {
        Some(title) if !title.is_empty() => Ok(start(ChatStart::Group {
          title: title.to_owned(),
          contact_ids: contact_ids.clone(),
        })),
        _ => Err(bad("A group to start needs a title.")),
      },
      _ => Err(bad("A room to add names one of roomId, contactId or contactIds.")),
    }
  }
}

// The room a conversation started on a service came to; refused where the service does not start one of that
// shape, does not know a contact named, or will not start it.
async fn started(
  service: &dyn Chat,
  declared: &ChatDeclaration,
  key: &str,
  start: &ChatStartRequest,
) -> Result<ProviderRoom, Refusal> {
  let label = || declared.label.clone();
  let capability = match start.start {
    ChatStart::OneToOne { .. } => ChatCapability::StartChat,
    ChatStart::Group { .. } => ChatCapability::StartGroup,
  };

  if !added::can(declared, capability) {
    return Err(code(&RoomAdditionRefusal::ChatsUnstarted { label: label() }));
  }

  let failure = match service.start_chat(start).await {
    Ok(room) => return Ok(room),
    Err(failure) => failure,
  };
  let said = match &failure {
    ClientFailure::Answered {
      answer: Some(answer),
      ..
    } => answer.error.clone(),
    other => other.to_string(),
  };

  Err(match failure.code() {
    Some(ErrorCode::UnsupportedCapability) => code(&RoomAdditionRefusal::ChatsUnstarted { label: label() }),
    Some(ErrorCode::NotFound) => code(&RoomAdditionRefusal::ContactUnknown { label: label() }),
    Some(ErrorCode::BadRequest) => refused(StatusCode::BAD_REQUEST, "bad-request", &said),
    Some(
      ErrorCode::Platform
      | ErrorCode::Gone
      | ErrorCode::AccountUnavailable
      | ErrorCode::AccountRequired
      | ErrorCode::ReadOnly,
    ) => code(&RoomAdditionRefusal::StartRefused {
      label: label(),
      detail: said,
    }),
    _ => unanswered(key, failure),
  })
}

/// A room added on a chat service in a mode: one of its account's rooms, or the room a conversation the service
/// starts comes to; kept with its title and its list of providers set to that service and the record, and
/// answered with the room as it now stands. A mode the service does not offer is refused before anything is
/// started; a room added before, one the service does not say is its own and a mode the room does not take are
/// refused, and nothing is written. The account the console relay names as `Owner-Key` is the room's adder, written
/// its owner in the relation store; an addition naming none is refused before anything is asked of the service.
pub async fn add_room(State(served): State<Served>, headers: HeaderMap, body: Bytes) -> Accepted {
  let asked = read::<Adding>(&body)?;

  if asked.provider.is_none() {
    return agent_room(served, asked).await;
  }

  if asked.listed.is_some() {
    return Err(refused(
      StatusCode::BAD_REQUEST,
      "bad-request",
      "Only an agent room is added with `listed`.",
    ));
  }

  if asked.own_programs.is_some() {
    return Err(refused(
      StatusCode::BAD_REQUEST,
      "bad-request",
      "Only an agent room is added with `ownPrograms`.",
    ));
  }

  let chosen = asked.chosen()?;
  // The account adding it, which the relation store holds as an owner of the room; a room no one is named as adding
  // would stand owned by no one, so it is not added.
  let Some(adder) = super::writable::keyed_account(&headers)? else {
    return Err(refused(
      StatusCode::BAD_REQUEST,
      "bad-request",
      "Owner-Key names the account adding the room.",
    ));
  };
  let receiver: Receiver = (*served.receiver).clone();
  let key = asked.provider.as_deref().unwrap_or_default();
  let Some(service) = receiver.roads().chats().road(key) else {
    return Err(refused(
      StatusCode::BAD_REQUEST,
      "bad-request",
      &format!("No chat service stands under {key}."),
    ));
  };

  if let Chosen::Room(room) = chosen
    && added::is_added(receiver.db(), room).await.map_err(store)?
    && accounts::member(receiver.db(), room, adder).await.map_err(store)?.is_some()
  {
    return Err(code(&RoomAdditionRefusal::RoomAdded { room }));
  }

  let declared = declared_now(&receiver, key).await?;

  let held = match &chosen {
    Chosen::Room(room) => match service.room(*room).await {
      Ok(held) => held,
      Err(ClientFailure::Answered { status: 404, .. }) => {
        return Err(code(&RoomAdditionRefusal::RoomUnknown {
          label: declared.label.clone(),
          room: *room,
        }));
      }
      Err(why) => return Err(unanswered(key, why)),
    },
    Chosen::Start(start) => {
      let mut start = start.clone();

      start.messenger_account = messenger_of(&receiver, start.account_id, key).await?;
      started(service.as_ref(), &declared, key, &start).await?
    }
  };
  let room = held.id;

  if !held.owns {
    return Err(code(&RoomAdditionRefusal::RoomUnknown {
      label: declared.label.clone(),
      room,
    }));
  }

  let title = asked.title.filter(|title| !title.trim().is_empty()).or(held.title);
  let made = added::add(receiver.db(), room, key, title.as_deref(), asked.account_id, adder)
    .await
    .map_err(store)?;

  let shared = accounts::privacy(&receiver, room).await.map_err(reached)? == accounts::Privacy::Shared;

  if !made && !(shared && may_rejoin(&receiver, service.as_ref(), key, &chosen, room, adder).await?) {
    return Err(code(&RoomAdditionRefusal::RoomAdded { room }));
  }

  // The account that added it is a member of it, let in by itself, and no line is said of it.
  if shared {
    accounts::let_in(receiver.db(), room, adder, adder).await.map_err(store)?;
  }

  // The service has just said what it holds; what was kept of the room before is read again.
  receiver.roads().forget_room(room);
  crate::relations::room_changed(&receiver, room).await;

  Ok((StatusCode::CREATED, axum::Json(room_read(&receiver, room).await?)))
}

// Whether an account that is no member of a room already added may add it again: its owner, or the account whose own
// messenger account the room stands on, which is asked of the service and never taken from the body.
async fn may_rejoin(
  receiver: &Receiver,
  service: &dyn Chat,
  key: &str,
  chosen: &Chosen,
  room: i64,
  adder: i64,
) -> Result<bool, Refusal> {
  if accounts::member(receiver.db(), room, adder).await.map_err(store)?.is_some() {
    return Ok(false);
  }

  if crate::relations::owns_room(receiver, adder, room)
    .await
    .map_err(|why| unanswered(key, why))?
  {
    return Ok(true);
  }

  let Some(messenger) = messenger_of(receiver, Some(adder), key).await? else {
    return Ok(false);
  };

  match chosen {
    Chosen::Start(start) => Ok(start.account_id == Some(adder)),
    Chosen::Room(_) => {
      let mut after = None;

      loop {
        let asked = AccountRoomsQuery {
          after,
          limit: Some(ROOM_PAGE),
          account_id: Some(adder),
          ..AccountRoomsQuery::default()
        }
        .through(Some(&messenger));
        let page = service.account_rooms(&asked).await.map_err(|why| unanswered(key, why))?;

        if page.items.iter().any(|listed| listed.id == room) {
          return Ok(true);
        }

        match page.items.last() {
          Some(last) if page.more && after.is_none_or(|before| last.id > before) => after = Some(last.id),
          _ => return Ok(false),
        }
      }
    }
  }
}

/// A room on the record alone: an agent room with its answering agents, and no chat service behind it, its first
/// member the account that opened it where one did. The room API creates it as any other, so an agent room is not a
/// messenger's concern: its members wake by a call by name or a reply to their words, and the owner reads it as any
/// room.
async fn agent_room(served: Served, asked: Adding) -> Accepted {
  let bad = |why: &str| refused(StatusCode::BAD_REQUEST, "bad-request", why);

  if asked.room_id.is_some() || asked.contact_id.is_some() || asked.contact_ids.is_some() {
    return Err(bad("An agent room names no messenger room and no contact."));
  }

  let title = asked
    .title
    .as_deref()
    .map(str::trim)
    .filter(|title| !title.is_empty())
    .ok_or_else(|| bad("An agent room needs a title."))?
    .to_owned();
  let members = asked.supervisors.unwrap_or_default();

  if members.is_empty() {
    return Err(bad("An agent room names the agents that answer it."));
  }

  let own_programs = asked.own_programs.unwrap_or_default();

  if own_programs.iter().any(|name| !members.contains(name)) {
    return Err(bad("`ownPrograms` names only agents of `supervisors`."));
  }

  let receiver: Receiver = (*served.receiver).clone();

  for name in &members {
    let agent = super::supervisors::registered(&receiver, name).await?;

    // The room being made is nobody's own yet, so a supervisor of one room stands in none of them.
    if let Some(own) = agents::Designated::of(&agent, "").bound_room {
      return Err(code(&SupervisorRefusal::RoomBound {
        supervisor: name.clone(),
        room: own,
      }));
    }
  }

  let room = crate::roads::record::next_room(receiver.db()).await.map_err(store)?;
  let record = Road::Record.key().to_owned();

  crate::run(
    receiver.db(),
    r#"INSERT INTO "provider_rooms" ("provider", "room_id", "chat_id", "title") VALUES ($1, $2, $3, $4)"#,
    vec![record.clone().into(), room.to_string().into(), room.into(), title.clone().into()],
  )
  .await
  .map_err(store)?;
  providers::choose(receiver.db(), room, std::slice::from_ref(&record))
    .await
    .map_err(store)?;
  crate::run(
    receiver.db(),
    r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES ($1, $2) ON CONFLICT ("chat_id") DO UPDATE SET "title" = excluded."title""#,
    vec![room.into(), title.into()],
  )
  .await
  .map_err(store)?;

  // Kept before the room names anyone, so its first round goes on the session chosen.
  for name in &own_programs {
    own_program::set_supervisor(receiver.db(), room, name, true, crate::now_ms())
      .await
      .map_err(store)?;
  }

  for name in members {
    rows::add_supervisor(receiver.db(), room, &name).await.map_err(store)?;
  }

  // The account that opened it is its first member, let in by itself, and no line is said of it.
  if let Some(opener) = asked.opened_by {
    crate::accounts::let_in(receiver.db(), room, opener, opener).await.map_err(store)?;
  }

  if let Some(on_list) = asked.listed {
    listed::set(receiver.db(), room, on_list, crate::now_ms()).await.map_err(store)?;
  }

  // The room is registered now, so its owners and members are written.
  crate::relations::room_changed(&receiver, room).await;

  Ok((StatusCode::CREATED, axum::Json(room_read(&receiver, room).await?)))
}

/// The administrator a registration read is asked by, as the console names him.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ByAdministrator {
  #[serde(default)]
  by: String,
}

// A registration read is the administrator's alone, answered as the account `by` names; a `by`
// that is no account's number is refused 400 before the web unit is asked.
async fn administrator(receiver: &Receiver, asked: &ByAdministrator) -> Result<String, Refusal> {
  let by = queried_account("by", &asked.by)?.map(|account| account.to_string()).unwrap_or_default();

  if super::is_administrator(receiver, &by).await? {
    return Ok(by);
  }

  Err(refused(
    StatusCode::FORBIDDEN,
    "not-administrator",
    "only the administrator reads a room's registration",
  ))
}

// A room the receiver holds has a registration to read: one added, or one its record keeps.
async fn held_registration(receiver: &Receiver, room: i64) -> Result<(), Refusal> {
  if added::is_added(receiver.db(), room).await.map_err(store)? || known(receiver, room).await? {
    return Ok(());
  }

  Err(refused(
    StatusCode::NOT_FOUND,
    "not-found",
    &format!("The receiver holds no room {room}."),
  ))
}

// A room's registration as the read answers it: whether it was added, its providers, its answerers, and
// whether the chat services on its list read it in the owner's account alone.
async fn registration(receiver: &Receiver, room: i64) -> Result<Value, Refusal> {
  let db = receiver.db();
  let added = added::is_added(db, room).await.map_err(store)?;
  let listed = providers::listed(db, receiver.roads(), room).await.map_err(store)?;
  let answerers = answerers_json(receiver, room).await?;
  let mut read_only_by: Vec<String> = vec![];
  let mut services = 0;

  for key in &listed.providers {
    if receiver.roads().chats().road(key).is_none() {
      continue;
    }

    services += 1;

    if receiver.roads().reads_only(key, room).await.map_err(room_unread)? {
      read_only_by.push(key.clone());
    }
  }

  Ok(json!({
    "room": room,
    "added": added,
    "providers": listed.providers,
    "chosen": listed.chosen,
    "answerers": answerers,
    "readOnly": services > 0 && read_only_by.len() == services,
    "readOnlyBy": read_only_by,
  }))
}

/// A room's registration, read by the administrator in a room he governs: whether it was added, the chat providers it is on,
/// the agents answering it, and whether it is read-only and by which chat services.
pub async fn room_registration(
  State(served): State<Served>,
  Path(room): Path<i64>,
  raw: RawQuery,
) -> Answered {
  let asked = query::<ByAdministrator>(raw)?;
  let receiver: Receiver = (*served.receiver).clone();
  let by = administrator(&receiver, &asked).await?;

  held_registration(&receiver, room).await?;

  if !super::governs_room(&receiver, &by, room).await? {
    return Err(super::not_room_leader("a room's registration is read"));
  }

  answered(registration(&receiver, room).await?)
}

/// The list of providers a room is to be on, set whole.
#[derive(Deserialize)]
struct Choosing {
  providers: Vec<String>,
}

// A room the receiver does not hold is no room whose providers can be read or set.
async fn held(receiver: &Receiver, room: i64) -> Result<(), Refusal> {
  if known(receiver, room).await? {
    return Ok(());
  }

  Err(refused(
    StatusCode::NOT_FOUND,
    "not-found",
    &format!("The receiver holds no room {room}."),
  ))
}

// The room's providers as they stand, and the largest file the room takes.
async fn standing(receiver: &Receiver, room: i64) -> Answered {
  let listed = providers::listed(receiver.db(), receiver.roads(), room).await.map_err(store)?;
  let limit = providers::file_limit(receiver.db(), receiver.roads(), room).await.map_err(store)?;
  let file_limit = limit.map(|limit| json!({ "provider": limit.provider, "bytes": limit.bytes }));

  answered(json!({ "providers": listed.providers, "chosen": listed.chosen, "fileLimit": file_limit }))
}

/// The providers a room is on, and whether its list was set.
pub async fn room_providers(State(served): State<Served>, Path(room): Path<i64>) -> Answered {
  let receiver: Receiver = (*served.receiver).clone();

  held(&receiver, room).await?;
  standing(&receiver, room).await
}

/// A room's members as its own chat service lists them (docs/api.md, 「Rooms」): what it last listed answers at
/// once, beside the moment it was listed, and the list is read again beside the call. Refused with the service's
/// own sentence where it gives one, and with the sentence that the list is being read where nothing stands kept.
pub async fn room_members(State(served): State<Served>, Path(room): Path<i64>) -> Answered {
  use crate::receiver::wake::agents;

  let receiver: Receiver = (*served.receiver).clone();

  held(&receiver, room).await?;

  let Some((key, listed)) = agents::members_of(
    &receiver,
    room,
    crate::listings::Asked::Screen(MEMBERS),
    receiver.listings().spans().wait,
  )
  .await
  .map_err(room_unread)?
  else {
    return Err(code(&RoomMembersRefusal::RecordOnlyRoom { room }));
  };

  match listed {
    Read::Listed(listed, listed_at) => {
      answered(json!({ "members": listed.members, "listedAt": listed_at }))
    }
    // A service built before the protocol carried the route answers that no route stands there, which says the
    // same as a service that does not declare the capability.
    Read::Failed(denial)
      if matches!(denial.coded(), Some(ErrorCode::UnsupportedCapability | ErrorCode::NoRoute)) =>
    {
      Err(code(&RoomMembersRefusal::MembersUnlisted {
        label: road_label(&receiver, &key).await,
      }))
    }
    Read::Failed(denial) if denial.status.is_some_and(|status| status < 500) => {
      Err(code(&RoomMembersRefusal::MembersUnheld {
        label: road_label(&receiver, &key).await,
        detail: denial.said,
      }))
    }
    Read::Failed(denial) => Err(unanswered(&key, &denial.said)),
    Read::Pending | Read::Aged => Err(unread(&key, receiver.listings().spans().wait)),
  }
}

/// A room's providers set whole: a list of providers that stand, each once, and at least one. An added room's list
/// is the one its addition set and is refused.
pub async fn choose_providers(State(served): State<Served>, writable: WritableRoom) -> Answered {
  let room = writable.room;
  let asked = read::<Choosing>(writable.writer.body())?;
  let receiver: Receiver = (*served.receiver).clone();

  held(&receiver, room).await?;

  // A federated room's road is its own, and no other room is put on it.
  let federation = Road::Federation.key();
  let chosen = receiver.roads().chosen(room).await.map_err(room_unread)?;
  if chosen.iter().flatten().chain(&asked.providers).any(|key| key == federation) {
    return Err(code(&RoomAdditionRefusal::ProvidersFixed { room }));
  }

  // An added room's chat service was chosen as it was added, and stays (docs/receiver.md, 「A room's chat
  // providers」).
  if added::is_added(receiver.db(), room).await.map_err(store)? {
    return Err(code(&RoomAdditionRefusal::ProvidersFixed { room }));
  }

  if asked.providers.is_empty() {
    return Err(refused(StatusCode::BAD_REQUEST, "bad-request", "A room is on one provider at least."));
  }

  for (at, key) in asked.providers.iter().enumerate() {
    if !providers::stands(receiver.roads(), key) {
      return Err(refused(
        StatusCode::BAD_REQUEST,
        "bad-request",
        &format!("No provider stands under {key}."),
      ));
    }

    if asked.providers[..at].contains(key) {
      return Err(refused(StatusCode::BAD_REQUEST, "bad-request", &format!("{key} is named twice.")));
    }
  }

  providers::choose(receiver.db(), room, &asked.providers).await.map_err(store)?;
  crate::chat::loops::withdraw(&receiver, room).judge_again(&receiver);
  standing(&receiver, room).await
}

/// Whether a room is to stand archived.
#[derive(Deserialize)]
struct Archiving {
  archived: bool,
}

/// A room's archive as it stands: when it was locked and by whom, both null while it is open.
async fn archive_view(receiver: &Receiver, room: i64) -> Result<Value, Refusal> {
  let standing = crate::roads::archived::archived(receiver.db(), room).await.map_err(store)?;

  Ok(json!({
    "room": room,
    "archivedAt": standing.as_ref().map(|(at, _)| *at),
    "archivedBy": standing.map(|(_, by)| by),
  }))
}

/// `GET /rooms/{roomId}/archive`: whether a room is archived and locked.
pub async fn room_archive(State(served): State<Served>, Path(room): Path<i64>) -> Answered {
  let receiver: Receiver = (*served.receiver).clone();

  answered(archive_view(&receiver, room).await?)
}

/// `GET /rooms/{roomId}/leaders`: who leads a room, read of the same supervisors governing it reads
/// (docs/receiver.md, 「Who governs a room」): the accounts that own one and the organisation units one is filed
/// under.
pub async fn room_leaders(State(served): State<Served>, Path(room): Path<i64>) -> Answered {
  use crate::receiver::wake::agents;

  let receiver: Receiver = (*served.receiver).clone();
  let named = agents::named_designated(&receiver, room, crate::listings::Asked::By(LEADERS))
    .await
    .map_err(|why| refused(StatusCode::BAD_GATEWAY, "upstream-failed", &why.to_string()))?;

  answered(
    json!({ "room": room, "leaders": agents::leaders_of(&named), "units": agents::leading_units(&named) }),
  )
}

/// `PUT /rooms/{roomId}/archive?by=`: a room archived and locked, or opened again, by an account that governs it
/// (docs/receiver.md, 「Who governs a room」 and 「An archived room」).
pub async fn change_room_archive(
  State(served): State<Served>,
  raw: RawQuery,
  writable: WritableRoom,
) -> Answered {
  let room = writable.room;
  let asked = query::<ByAdministrator>(raw)?;
  let changing = read::<Archiving>(writable.writer.body())?;
  let receiver: Receiver = (*served.receiver).clone();
  let by = asked.by.trim().to_owned();

  if !known(&receiver, room).await? && !added::is_added(receiver.db(), room).await.map_err(store)? {
    return Err(refused(StatusCode::NOT_FOUND, "not-found", &format!("no chat {room} is held")));
  }

  if !super::governs_room(&receiver, &by, room).await? {
    return Err(super::not_room_leader("a room is archived"));
  }

  crate::roads::archived::set(receiver.db(), room, &by, changing.archived, crate::now_ms())
    .await
    .map_err(store)?;
  program_room::forget_linked_sessions(receiver.db(), room).await.map_err(store)?;
  let linked = program_room::linked_to(receiver.db(), room).await.map_err(store)?;
  super::program_room::talks_start_again(&receiver, &linked);

  answered(archive_view(&receiver, room).await?)
}

/// The name a room on the record alone is to stand under.
#[derive(Deserialize)]
struct Retitling {
  title: String,
}

/// `PUT /rooms/{roomId}/title`: a room on the record alone retitled (docs/receiver.md, 「A room's title」). A room a
/// chat service carries is refused, since its service's title would replace any other the next time it is read.
pub async fn change_room_title(State(served): State<Served>, writable: WritableRoom) -> Answered {
  let room = writable.room;
  let asked = read::<Retitling>(writable.writer.body())?;
  let receiver: Receiver = (*served.receiver).clone();
  let title = asked.title.trim();

  if title.is_empty() {
    return Err(refused(StatusCode::BAD_REQUEST, "bad-request", "a room's title is not empty"));
  }

  if !known(&receiver, room).await? && !added::is_added(receiver.db(), room).await.map_err(store)? {
    return Err(refused(StatusCode::NOT_FOUND, "not-found", &format!("no chat {room} is held")));
  }

  if !receiver.roads().record_alone(room).await.map_err(room_unread)? {
    return Err(refused(
      StatusCode::CONFLICT,
      "titled-by-service",
      &format!(
        "chat {room} is carried by a chat service, whose title it stands under; rename it in that chat service"
      ),
    ));
  }

  rows::set_chat_title(receiver.db(), room, title).await.map_err(store)?;

  answered(json!({ "title": title }))
}

/// A keeping choice as a write carries it.
#[derive(Deserialize)]
struct ServiceKeepingBody {
  keep: bool,
}

/// A room's keeping choice as a write carries it: null takes it away, so the room follows its service.
#[derive(Deserialize)]
struct RoomKeepingBody {
  keep: Option<bool>,
}

/// Whether a room keeps a program of its own, as a write carries it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OwnProgramBody {
  own_program: bool,
}

/// Whether a room stands on the console's room list, as a write carries it.
#[derive(Deserialize)]
struct ListedBody {
  listed: bool,
}

/// The unit that holds a room, as a write carries it.
#[derive(Deserialize)]
struct HolderBody {
  holder: String,
}

/// A room's avatar switch as a write carries it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AvatarModeBody {
  avatar_mode: bool,
}

/// A room's brief as a write carries it: null takes it away.
#[derive(Deserialize)]
struct BriefBody {
  brief: Option<String>,
}

/// The person a keeping choice is read or set for, where it is one person's own rather than the service's.
#[derive(Deserialize)]
struct KeepingFor {
  account: Option<i64>,
}

/// Whether a chat service's rooms that stand on no list are kept (docs/receiver.md, 「Keeping a room never
/// added」): the service's choice, or, where `account` names a person, the one the rooms their messenger account
/// reads there follow, their own else the service's; refused where no chat service stands under the key.
pub async fn service_keeping(
  State(served): State<Served>,
  Path(key): Path<String>,
  raw: RawQuery,
) -> Answered {
  let asked = query::<KeepingFor>(raw)?;
  let receiver: Receiver = (*served.receiver).clone();

  keeping_service(&receiver, &key)?;

  let keep = match asked.account {
    Some(account) => keeping::account_keeps(receiver.db(), account, &key).await,
    None => keeping::service_keeps(receiver.db(), &key).await,
  }
  .map_err(store)?;

  answered(json!({ "keep": keep }))
}

/// Sets whether a chat service's rooms that stand on no list are kept: the service's choice, or the person's own
/// where `account` names one.
pub async fn set_service_keeping(
  State(served): State<Served>,
  Path(key): Path<String>,
  raw: RawQuery,
  body: Bytes,
) -> Answered {
  let whose = query::<KeepingFor>(raw)?;
  let asked = read::<ServiceKeepingBody>(&body)?;
  let receiver: Receiver = (*served.receiver).clone();

  keeping_service(&receiver, &key)?;
  match whose.account {
    Some(account) => keeping::set_account(receiver.db(), account, &key, asked.keep).await,
    None => keeping::set_service(receiver.db(), &key, asked.keep).await,
  }
  .map_err(store)?;

  answered(json!({ "keep": asked.keep }))
}

/// Sets one room's keeping choice over its service's, or takes it away.
pub async fn set_room_keeping(State(served): State<Served>, writable: WritableRoom) -> Answered {
  let room = writable.room;
  let asked = read::<RoomKeepingBody>(writable.writer.body())?;
  let receiver: Receiver = (*served.receiver).clone();

  keeping::set_room(receiver.db(), room, asked.keep).await.map_err(store)?;

  answered(json!({ "keep": asked.keep }))
}

/// `PUT /rooms/{roomId}/own-program`: whether the room keeps a program of its own, its supervisors' rounds there
/// going on a lane and a session of the room's own from its next round (docs/unified-bmo.md, 「A room with a
/// program of its own」).
pub async fn set_own_program(State(served): State<Served>, writable: WritableRoom) -> Answered {
  let room = writable.room;
  let asked = read::<OwnProgramBody>(writable.writer.body())?;
  let receiver: Receiver = (*served.receiver).clone();

  own_program::set(receiver.db(), room, asked.own_program, crate::now_ms())
    .await
    .map_err(store)?;

  answered(json!({ "ownProgram": asked.own_program }))
}

/// `PUT /rooms/{roomId}/listed`: whether the room stands on the console's room list; a room left off it belongs to
/// another unit's screen (docs/api.md, 「Rooms」).
pub async fn set_listed(State(served): State<Served>, writable: WritableRoom) -> Answered {
  let room = writable.room;
  let asked = read::<ListedBody>(writable.writer.body())?;
  let receiver: Receiver = (*served.receiver).clone();

  listed::set(receiver.db(), room, asked.listed, crate::now_ms()).await.map_err(store)?;

  answered(json!({ "listed": asked.listed }))
}

/// `PUT /rooms/{roomId}/holder`: the unit that holds the room, which alone removes it from then on (docs/api.md,
/// 「Rooms」). A unit's own call: one that names an account is refused.
pub async fn set_holder(State(served): State<Served>, writable: WritableRoom) -> Answered {
  let room = writable.room;

  if writable.writer.account().is_some() {
    return Err(refused(
      StatusCode::BAD_REQUEST,
      "bad-request",
      "a unit holds a room as itself, for no account",
    ));
  }

  let asked = read::<HolderBody>(writable.writer.body())?;
  let holder = asked.holder.trim();
  let receiver: Receiver = (*served.receiver).clone();

  if holder.is_empty() {
    return Err(refused(StatusCode::BAD_REQUEST, "bad-request", "a holder is named"));
  }

  held::set(receiver.db(), room, holder, crate::now_ms()).await.map_err(store)?;

  answered(json!({ "holder": holder }))
}

/// `PUT /rooms/{roomId}/avatar-mode?by=`: a room's avatar switch, whether an agent's words may go out in a
/// person's own messenger account there, set by an account that governs the room (docs/receiver.md, 「A room's
/// avatar switch」). Turning it on where a chat service takes the owner's account also makes the room listened to,
/// naming a supervisor to a room none answers. What the room's chat services said of it is let go, so the next
/// send reads it afresh.
pub async fn set_avatar_mode(
  State(served): State<Served>,
  raw: RawQuery,
  writable: WritableRoom,
) -> Answered {
  let room = writable.room;
  let asked = query::<ByAdministrator>(raw)?;
  let changing = read::<AvatarModeBody>(writable.writer.body())?;
  let receiver: Receiver = (*served.receiver).clone();
  let by = asked.by.trim().to_owned();

  if !known(&receiver, room).await? && !added::is_added(receiver.db(), room).await.map_err(store)? {
    return Err(refused(StatusCode::NOT_FOUND, "not-found", &format!("no chat {room} is held")));
  }

  if !super::governs_room(&receiver, &by, room).await? {
    return Err(super::not_room_leader("a room's avatar switch is set"));
  }

  let seating = match changing.avatar_mode {
    true => avatar_seating(&receiver, room, &by).await?,
    false => None,
  };
  let supervisor = seating.as_ref().and_then(|seating| seating.supervisor.as_deref());

  if let Some(name) = supervisor {
    rows::add_supervisor(receiver.db(), room, name).await.map_err(store)?;
  }

  if seating.is_some() {
    rows::allow_chat(receiver.db(), room).await.map_err(store)?;
  }

  // Written last, so a failure before it leaves the switch off to be turned on again.
  avatar::set(receiver.db(), room, changing.avatar_mode, crate::now_ms())
    .await
    .map_err(store)?;

  if supervisor.is_some() {
    crate::relations::room_changed(&receiver, room).await;
  }

  answered(json!({ "avatarMode": changing.avatar_mode }))
}

// What turning a room's avatar switch on writes beside the switch, and the supervisor it names where none answers.
struct AvatarSeating {
  supervisor: Option<String>,
}

// None for a room on no chat service, or on one that itself keeps the owner's account out. The supervisor named is
// one owned by the account the room was added through, else by `by`, since the answers go out in its owner's account.
async fn avatar_seating(
  receiver: &Receiver,
  room: i64,
  by: &str,
) -> Result<Option<AvatarSeating>, Refusal> {
  if !agents::on_chat_service(receiver, room).await.map_err(room_unread)? {
    return Ok(None);
  }

  let blocked = added::owner_voice(receiver.db(), receiver.roads(), room).await.map_err(store)?;

  if blocked.is_some_and(|blocked| blocked.code != "avatar-off") {
    return Ok(None);
  }

  let unseated = Ok(Some(AvatarSeating { supervisor: None }));

  if !crate::receiver::figures::answerers(receiver.db(), room)
    .await
    .map_err(store)?
    .is_empty()
  {
    return unseated;
  }

  let awake = agents::awake(receiver).await.map_err(reached)?;
  let accounted = agents::accounted_in(receiver, room, &awake, crate::listings::Asked::By(AVATAR_MODE))
    .await
    .map_err(room_unread)?;

  if !accounted.is_empty() {
    return unseated;
  }

  let through = added::added_through(receiver.db(), room).await.map_err(store)?;
  let Some(account) = through.or_else(|| by.parse().ok()) else {
    return unseated;
  };
  let default = agents::default_designated(receiver).await.map_err(reached)?;
  let supervisor = if default.owner_account == Some(account) {
    Some(default)
  } else {
    agents::owned_by(receiver, &account.to_string()).await.map_err(reached)?
  };

  Ok(Some(AvatarSeating {
    supervisor: supervisor.map(|agent| agent.name),
  }))
}

/// `PUT /rooms/{roomId}/brief`: the room's brief, or none where it is null or blank (docs/bmo-window.md, 「What
/// every round carries」).
pub async fn set_brief(State(served): State<Served>, writable: WritableRoom) -> Answered {
  let room = writable.room;
  let asked = read::<BriefBody>(writable.writer.body())?;
  let receiver: Receiver = (*served.receiver).clone();
  let standing = brief::set(receiver.db(), room, asked.brief.as_deref(), crate::now_ms())
    .await
    .map_err(store)?;

  answered(json!({ "brief": standing }))
}

// A key a keeping choice may name: a chat service the configuration lists, never the record's own road, which
// keeps everything.
fn keeping_service(receiver: &Receiver, key: &str) -> Result<(), Refusal> {
  if receiver.roads().chats().road(key).is_none() {
    return Err(refused(
      StatusCode::NOT_FOUND,
      "not-found",
      &format!("No chat service stands under {key}."),
    ));
  }

  Ok(())
}

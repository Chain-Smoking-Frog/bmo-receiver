//! Two servers of a federated room (docs/federation.md), each a receiver on a database of its own, answering the
//! other over HTTP: a request is taken only when signed by its server, a join comes in on an invite, events
//! travel both ways and reach a server that was away, and new keys are told to the room.

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::atomic::Ordering;

use bmo_receiver::federation::client::{Unreached, is_public};
use bmo_receiver::federation::intake::{self, Events};
use bmo_receiver::federation::rate::Rates;
use bmo_receiver::federation::{outbox, store};
use bmo_receiver::now_ms;
use federation::events::{Body, Event, JoinContent, Kind};
use federation::ids::{EventId, RoomId};
use federation::permissions::INVITED;
use federation::resolve::{Resolution, resolve};
use federation::tokens::{InviteClaims, InviteToken, TokenId};
use serde_json::{Value, json};

use crate::integration::common::federation::{Server, server};

trait Speaking {
  async fn events(&self, room: RoomId) -> Vec<Event>;
  async fn room(&self, room: RoomId) -> Resolution;
  async fn texts(&self, room: RoomId) -> BTreeSet<String>;
  async fn say(&self, room: RoomId, text: &str) -> EventId;
  async fn made(&self) -> RoomId;
  fn invite(&self, room: RoomId) -> InviteToken;
  async fn ask(&self, of: &Server, path: &str, content: Value) -> Result<Value, Unreached>;
  async fn joins(&self, host: &Server, room: RoomId);
}

impl Speaking for Server {
  async fn events(&self, room: RoomId) -> Vec<Event> {
    store::events(self.receiver.db(), room).await.unwrap()
  }

  async fn room(&self, room: RoomId) -> Resolution {
    resolve(room, &self.events(room).await).unwrap()
  }

  async fn texts(&self, room: RoomId) -> BTreeSet<String> {
    let resolution = self.room(room).await;
    let events = self.events(room).await;

    events
      .iter()
      .filter(|event| event.body.kind == Kind::Message && resolution.is_valid(&event.id().unwrap()))
      .map(|event| event.body.content["text"].as_str().unwrap().to_owned())
      .collect()
  }

  async fn say(&self, room: RoomId, text: &str) -> EventId {
    let content = json!({ "text": text });

    intake::emit(self.receiver.db(), self.federation(), room, self.account(1), Kind::Message, content)
      .await
      .unwrap()
  }

  /// A room made on this server, its person the owner.
  async fn made(&self) -> RoomId {
    let secret = self.federation().keys().unwrap().current();
    let create = Body {
      room: None,
      kind: Kind::Create,
      sender: self.account(1),
      origin: self.name.clone(),
      prev: Vec::new(),
      auth: Vec::new(),
      depth: 0,
      content: json!({ "keys": secret.public() }),
      origin_ts: now_ms(),
    }
    .sign(&secret)
    .unwrap();
    let room = create.room_id().unwrap();
    store::keep_room(self.receiver.db(), room, None, now_ms()).await.unwrap();
    store::keep_event(self.receiver.db(), room, &create, now_ms()).await.unwrap();

    room
  }

  fn invite(&self, room: RoomId) -> InviteToken {
    let claims = InviteClaims {
      token_id: TokenId([7; 16]),
      room,
      issuer: self.account(1),
      issuer_server: self.name.clone(),
      grants: INVITED.into(),
      expires_at: now_ms() + 60_000,
    };

    InviteToken::signed(claims, &self.federation().keys().unwrap().current()).unwrap()
  }

  async fn ask(&self, of: &Server, path: &str, content: Value) -> Result<Value, Unreached> {
    let secret = self.federation().keys().unwrap().current();

    self
      .federation()
      .client
      .ask(&of.name, reqwest::Method::POST, path, &content, &secret)
      .await
  }

  /// Comes into `host`'s room on an invite, as a joining server does.
  async fn joins(&self, host: &Server, room: RoomId) {
    let token = host.invite(room);
    let path = format!("/federation/v1/rooms/{room}/join");
    let place = self.ask(host, &path, json!({ "token": token })).await.unwrap();
    let secret = self.federation().keys().unwrap().current();
    let content = JoinContent {
      keys: secret.public(),
      token: Some(token),
      owner: None,
    };
    let join = Body {
      room: Some(room),
      kind: Kind::Join,
      sender: self.account(1),
      origin: self.name.clone(),
      prev: serde_json::from_value(place["prev"].clone()).unwrap(),
      auth: Vec::new(),
      depth: place["depth"].as_u64().unwrap(),
      content: serde_json::to_value(content).unwrap(),
      origin_ts: now_ms(),
    }
    .sign(&secret)
    .unwrap();
    let answer = self.ask(host, &path, json!({ "join": join })).await.unwrap();
    let answer: Events = serde_json::from_value(answer).unwrap();
    store::keep_room(self.receiver.db(), room, None, now_ms()).await.unwrap();
    intake::take(&self.receiver, room, answer.events, Some(&host.name)).await.unwrap();
  }
}

#[tokio::test]
async fn a_request_is_taken_only_when_its_server_signed_it_for_this_one() {
  let (host, guest) = (server().await, server().await);
  let room = host.made().await;
  let url = |path: &str| format!("http://{}/api/federation/v1{path}", host.name);
  let http = reqwest::Client::new();

  let document = http.get(url("/server")).send().await.unwrap();
  assert_eq!(document.status(), 200);
  let unsigned = http.put(url("/events")).body(r#"{"events":[]}"#).send().await.unwrap();
  assert_eq!(unsigned.status(), 401);
  assert_eq!(unsigned.json::<Value>().await.unwrap()["code"], "federation-unsigned");

  // A third server's key does not sign for the guest.
  let stranger = server().await;
  let secret = stranger.federation().keys().unwrap().current();
  let content = json!({ "events": [] });
  let path = "/federation/v1/events";
  let forged =
    guest
      .federation()
      .client
      .send(&host.name, reqwest::Method::PUT, path, Some(&content), &secret);
  assert!(matches!(forged.await, Err(Unreached::Refused { status: 401, .. })));
  let secret = guest.federation().keys().unwrap().current();
  let signed =
    guest
      .federation()
      .client
      .send(&host.name, reqwest::Method::PUT, path, Some(&content), &secret);
  assert!(signed.await.is_ok());

  // A server with no member reads nothing of a room.
  let missing = format!("/federation/v1/rooms/{room}/missing");
  let refused = guest.ask(&host, &missing, json!({ "have": [] })).await;
  assert!(matches!(refused, Err(Unreached::Refused { status: 403, .. })));
}

#[tokio::test]
async fn events_travel_both_ways_and_reach_a_server_that_was_away() {
  let (host, guest) = (server().await, server().await);
  let room = host.made().await;
  guest.joins(&host, room).await;
  assert_eq!(guest.room(room).await.state.members.len(), 2);

  host.say(room, "welcome").await;
  host.sends(now_ms()).await;
  guest.say(room, "hello").await;
  guest.sends(now_ms()).await;
  let both = BTreeSet::from(["hello".to_owned(), "welcome".to_owned()]);
  assert_eq!(host.texts(room).await, both);
  assert_eq!(guest.texts(room).await, both);

  guest.away.store(true, Ordering::SeqCst);
  host.say(room, "while you were away").await;
  let failed = now_ms();
  host.sends(failed).await;
  host.say(room, "and after").await;
  host.sends(failed + 1).await;
  assert_eq!(host.waiting(&guest).await, 2, "left alone until its turn comes");

  guest.away.store(false, Ordering::SeqCst);
  host.sends(failed + outbox::next_delay(0)).await;
  assert_eq!(host.waiting(&guest).await, 0);
  assert_eq!(guest.texts(room).await, host.texts(room).await);
  assert_eq!(guest.texts(room).await.len(), 4);
}

#[tokio::test]
async fn a_server_is_asked_for_what_never_arrived() {
  let (host, guest) = (server().await, server().await);
  let room = host.made().await;
  guest.joins(&host, room).await;

  // The first is lost on the way; the second names it, so it is asked for.
  let lost = host.say(room, "lost").await;
  store::sent(host.receiver.db(), &guest.name, room, lost).await.unwrap();
  host.say(room, "names the lost one").await;
  host.sends(now_ms()).await;
  assert_eq!(guest.texts(room).await.len(), 2);

  let unsent = host.say(room, "never sent").await;
  store::sent(host.receiver.db(), &guest.name, room, unsent).await.unwrap();
  // The asking server's newest event is one the other has not seen.
  guest.say(room, "not sent yet").await;
  outbox::catch_up(&guest.receiver, None).await;
  assert!(guest.room(room).await.is_valid(&unsent));
}

#[tokio::test]
async fn new_keys_are_told_to_the_room_and_sign_what_follows() {
  let (host, guest) = (server().await, server().await);
  let room = host.made().await;
  guest.joins(&host, room).await;
  let before = host.federation().keys().unwrap().current().public();

  assert_eq!(intake::rotate_keys(&host.receiver).await.unwrap(), 1);
  let after = host.federation().keys().unwrap();
  assert_ne!(after.current().public(), before);
  assert!(after.signing_as(&before.signing).is_some(), "the replaced key is kept");
  host.say(room, "under the new key").await;
  host.sends(now_ms()).await;
  assert_eq!(guest.texts(room).await.len(), 1);

  let document = host.federation().key_document(now_ms()).unwrap();
  assert_eq!(document.body.former.iter().map(|key| key.signing).collect::<Vec<_>>(), [before.signing]);
  assert!(host.data.path().join("federation/server.key").exists());
}

#[test]
fn only_addresses_of_the_internet_are_public_and_a_minute_holds_so_many() {
  let inward: [IpAddr; 9] = [
    Ipv4Addr::LOCALHOST.into(),
    Ipv4Addr::new(10, 0, 0, 1).into(),
    Ipv4Addr::new(192, 168, 1, 1).into(),
    Ipv4Addr::new(169, 254, 169, 254).into(),
    Ipv4Addr::new(100, 64, 0, 1).into(),
    Ipv6Addr::LOCALHOST.into(),
    Ipv6Addr::new(0xfc00, 0, 0, 0, 0, 0, 0, 1).into(),
    Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 1).into(),
    Ipv4Addr::LOCALHOST.to_ipv6_mapped().into(),
  ];
  assert!(inward.into_iter().all(|address| !is_public(address)));
  assert!(is_public(Ipv4Addr::new(93, 184, 216, 34).into()));
  assert!(is_public(Ipv6Addr::new(0x2606, 0x4700, 0, 0, 0, 0, 0, 1).into()));

  let rates = Rates::default();
  assert!(rates.take("a", 2, 0) && rates.take("a", 2, 1) && !rates.take("a", 2, 2));
  assert!(rates.take("b", 2, 2) && rates.take("a", 2, 60_000));
  assert_eq!(
    [0, 1_000, 2_000_000, 3_600_000].map(outbox::next_delay),
    [1_000, 2_000, 3_600_000, 3_600_000]
  );
}

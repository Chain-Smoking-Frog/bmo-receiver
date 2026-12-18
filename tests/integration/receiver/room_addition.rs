//! A room added on a chat service (docs/receiver.md, 「Adding a room」 and 「A room's chat providers」; docs/api.md,
//! 「Rooms」): what each provider offers read off its declaration, the rooms of its account relayed page by page, a
//! room kept with its title and its providers, every refusal where the service does not declare what the choice
//! needs, and each agent's words going out in its own account where it is in the room and in the owner's where it
//! is not, never in another agent's.

use std::collections::BTreeSet;
use std::sync::Arc;

use bmo_chat_client::{
  ChatCapability, ChatMember, ChatMessengerAccount, ChatModeStanding, ChatSend, ChatSendRequest, ChatVoice,
};
use bmo_receiver::relations;
use bmo_receiver::roads::{Facts, Road};
use serde_json::{Value, json};

use crate::integration::common::Scratch;
use crate::integration::common::queue::{Front, added_room, get, keyed, post, put, stood_on};
use crate::integration::common::units::{OWNER, OWNERS_ACCOUNT, StandInChat, registration};

// A service that lists its account's rooms and answers as the person it reads, and one that does neither.
async fn front(scratch: &Scratch) -> (Front, Arc<StandInChat>, Arc<StandInChat>) {
  let listing = Arc::new(
    StandInChat::new("road-a")
      .holding(&[-300, -200, -100])
      .titling(-200, "Second Room")
      .contacting(51, "Contact One", Some(-100))
      .contacting(52, "Contact Two", None)
      .contacting(53, "Contact Three", None)
      // Two people under one name beyond the contacts, as a platform's search offers them.
      .offering(61, "Far Person", None)
      .offering(62, "Far Person", None)
      .canning(&[
        ChatCapability::RoomList,
        ChatCapability::ContactList,
        ChatCapability::FindPeople,
        ChatCapability::StartChat,
        ChatCapability::StartGroup,
      ]),
  );
  let plain = Arc::new(StandInChat::new("road-b").holding(&[-400]));

  listing.moding(ChatVoice::BotAccount, ChatModeStanding::Active);
  listing.moding(ChatVoice::HumanAvatar, ChatModeStanding::Active);

  let front = stood_on(scratch, OWNER, vec![listing.clone(), plain.clone()]).await;

  (front, listing, plain)
}

fn adding(provider: &str, room: i64) -> Value {
  json!({ "provider": provider, "roomId": room })
}

#[tokio::test]
async fn each_provider_offers_what_it_declares_and_the_record_offers_nothing() {
  let scratch = Scratch::new().await;
  let (front, _listing, _plain) = front(&scratch).await;

  let (status, every) = get(&front, "/providers").await;
  let can = |at: usize| -> BTreeSet<String> {
    serde_json::from_value(every["items"][at]["can"].clone()).expect("a provider's verbs")
  };
  let verbs =
    |names: &[&str]| -> BTreeSet<String> { names.iter().map(|name| (*name).to_owned()).collect() };

  assert_eq!(status.as_u16(), 200, "{every}");
  // Each provider's verbs are its own declaration's, whatever room it is on, so two of one room stand apart.
  assert_eq!(can(0), Facts::record().can.into_iter().collect::<BTreeSet<String>>());
  assert_eq!(
    can(1),
    verbs(&[
      "text",
      "delete",
      "pin",
      "roomList",
      "contactList",
      "findPeople",
      "startChat",
      "startGroup"
    ])
  );
  assert_eq!(can(2), verbs(&["text", "delete", "pin"]));
  assert_eq!(
    every["items"],
    json!([
      { "key": "record", "label": every["items"][0]["label"], "can": every["items"][0]["can"],
        "listsRooms": false, "listsContacts": false, "findsPeople": false,
        "startsChats": false, "startsGroups": false, "fileBytes": null, "registration": null, "nodeProbe": null,
        "signIn": null, "accountWays": [] },
      { "key": "road-a", "label": "the road-a road", "can": every["items"][1]["can"],
        "listsRooms": true, "listsContacts": true, "findsPeople": true,
        "startsChats": true, "startsGroups": true, "fileBytes": null, "registration": null, "nodeProbe": null,
        "signIn": null, "accountWays": [] },
      { "key": "road-b", "label": "the road-b road", "can": every["items"][2]["can"],
        "listsRooms": false, "listsContacts": false, "findsPeople": false,
        "startsChats": false, "startsGroups": false, "fileBytes": null, "registration": null, "nodeProbe": null,
        "signIn": null, "accountWays": [] },
    ])
  );
}

#[tokio::test]
async fn the_rooms_of_an_account_are_relayed_page_by_page_and_refused_where_the_service_lists_none() {
  let scratch = Scratch::new().await;
  let (front, _listing, _plain) = front(&scratch).await;

  let (status, page) = get(&front, "/providers/road-a/rooms?after=-300&limit=1").await;

  assert_eq!(status.as_u16(), 200, "{page}");
  assert_eq!(
    json!({ "items": page["items"], "more": page["more"] }),
    json!({
      "items": [{ "id": -200, "title": "Second Room", "privateTo": null, "held": false,
        "added": false, "keep": null }],
      "more": true,
    })
  );
  assert!(page["listedAt"].as_i64().is_some(), "the page says when it was listed: {page}");

  for (path, status, code) in [
    ("/providers/road-b/rooms", 409, "rooms-unlisted"),
    ("/providers/record/rooms", 409, "rooms-unlisted"),
    ("/providers/road-z/rooms", 404, "not-found"),
    ("/providers/road-a/rooms?after=first", 400, "bad-request"),
  ] {
    let (answered, body) = get(&front, path).await;

    assert_eq!((answered.as_u16(), body["code"].as_str()), (status, Some(code)), "{path}: {body}");
  }
}

#[tokio::test]
async fn a_service_that_cannot_be_reached_is_answered_upstream_failed_on_its_listings() {
  let scratch = Scratch::new().await;
  let down = Arc::new(StandInChat::new("road-down").down());
  let front = stood_on(&scratch, OWNER, vec![down.clone()]).await;

  for path in ["/providers/road-down/rooms", "/providers/road-down/contacts"] {
    let (answered, body) = get(&front, path).await;

    assert_eq!(
      (answered.as_u16(), body["code"].as_str()),
      (502, Some("upstream-failed")),
      "{path}: {body}"
    );
  }
}

#[tokio::test]
async fn a_room_added_is_kept_with_its_title_and_its_service_beside_the_record() {
  let scratch = Scratch::new().await;
  let (front, _listing, _plain) = front(&scratch).await;

  let (status, room) = added_room(&front, adding("road-a", -200)).await;

  assert_eq!(status.as_u16(), 201, "{room}");
  assert_eq!((room["id"].as_i64(), room["added"].as_bool()), (Some(-200), Some(true)));
  assert_eq!(room["title"], "Second Room", "the service's title stands where none is given");
  assert_eq!(room["registered"], true);
  assert_eq!(
    get(&front, "/rooms/-200/providers").await.1,
    json!({ "providers": ["road-a", "record"], "chosen": true, "fileLimit": null })
  );

  // The room stands in the room list before anything is said there, and the account's list shows it added.
  let listed = get(&front, "/rooms").await.1;
  let shown = listed["items"].as_array().unwrap().iter().find(|one| one["id"] == -200).cloned();

  assert_eq!(shown.map(|one| one["added"].clone()), Some(json!(true)), "{listed}");
  assert_eq!(
    get(&front, "/providers/road-a/rooms?after=-300&limit=1").await.1["items"][0]["added"],
    true
  );

  // A title the caller names stands over the service's.
  let mut named = adding("road-a", -100);

  named["title"] = json!("Named Room");

  let (status, room) = added_room(&front, named).await;

  assert_eq!((status.as_u16(), room["title"].as_str()), (201, Some("Named Room")));
}

// The contract the console's room picking stands on (docs/receiver.md, 「Adding a room」): the listing the dialog
// shows goes to the service in the account the console names, and the room picked from it is kept as added through
// that account and stands in the rooms read through it.
#[tokio::test]
async fn a_room_listed_and_added_by_the_account_the_console_names_belongs_to_that_account() {
  let scratch = Scratch::new().await;
  let (front, listing, _plain) = front(&scratch).await;
  let person = 77;

  assert_eq!(
    get(&front, &format!("/providers/road-a/rooms?accountId={person}")).await.0.as_u16(),
    200
  );
  assert_eq!(
    listing
      .room_pages
      .lock()
      .unwrap()
      .iter()
      .map(|query| query.account_id)
      .collect::<Vec<_>>(),
    [Some(person)],
    "the account the console names is the one the service is asked in"
  );

  let (status, room) =
    added_room(&front, json!({ "provider": "road-a", "roomId": -200, "accountId": person })).await;

  assert_eq!(status.as_u16(), 201, "{room}");
  assert_eq!(
    scratch
      .texts(r#"SELECT "added_through"::text FROM "added_rooms" WHERE "chat_id" = -200"#)
      .await,
    [person.to_string()],
    "the room is kept as added through the account the addition named"
  );

  let read = |account: i64| {
    let receiver = front.receiver();

    async move {
      bmo_receiver::receiver::readers::rooms_of(&receiver, "road-a", account)
        .await
        .unwrap()
        .into_iter()
        .map(|room| (room.id, room.read))
        .collect::<Vec<_>>()
    }
  };

  assert_eq!(read(person).await, [(-200, true)], "the account it was added through reads the room");
  assert!(read(88).await.is_empty(), "and no other account does");
}

// Whether the relation store holds the account as an owner of the room.
fn owned_by_account(front: &Front, account: i64, room: i64) -> bool {
  front.standing.web.relations.lock().unwrap().contains(&relations::tuple(
    relations::user(account),
    relations::OWNER,
    relations::room(room),
  ))
}

#[tokio::test]
async fn the_account_adding_a_room_is_written_its_owner_and_an_addition_naming_none_is_refused() {
  let scratch = Scratch::new().await;
  let (front, _listing, _plain) = front(&scratch).await;
  let adder = 7;

  // A room of the account's, a one-to-one and a group started: each is its adder's, on the record and in the store.
  for body in [
    adding("road-a", -200),
    json!({ "provider": "road-a", "contactId": 52 }),
    json!({ "provider": "road-a", "contactIds": [51, 53], "title": "Plans" }),
  ] {
    let (status, room) = keyed(&front, adder, "POST", "/rooms", Some(body)).await;
    let id = room["id"].as_i64().unwrap();

    assert_eq!(status.as_u16(), 201, "{room}");
    assert!(owned_by_account(&front, adder, id), "room {id} is its adder's");
    assert!(!owned_by_account(&front, OWNERS_ACCOUNT, id), "and no one else's");
    assert_eq!(
      scratch
        .texts(&format!(r#"SELECT "added_by"::text FROM "added_rooms" WHERE "chat_id" = {id}"#))
        .await,
      [adder.to_string()]
    );
  }

  // A room the relay names no adder for would stand owned by no one: refused, and nothing written.
  let (status, refused) = post(&front, "/rooms", adding("road-a", -300)).await;

  assert_eq!((status.as_u16(), refused["code"].as_str()), (400, Some("bad-request")), "{refused}");
  assert!(
    scratch
      .texts(r#"SELECT "chat_id"::text FROM "added_rooms" WHERE "chat_id" = -300"#)
      .await
      .is_empty()
  );
  assert!(
    front
      .standing
      .web
      .relations
      .lock()
      .unwrap()
      .iter()
      .all(|held| held.object != relations::room(-300))
  );
}

#[tokio::test]
async fn an_added_rooms_chat_service_is_fixed_and_a_change_of_its_providers_is_refused() {
  let scratch = Scratch::new().await;
  let (front, _listing, _plain) = front(&scratch).await;

  added_room(&front, adding("road-a", -200)).await;

  for providers in [json!(["record"]), json!(["road-b", "record"]), json!(["road-a", "road-b", "record"])] {
    let (status, refused) = put(&front, "/rooms/-200/providers", json!({ "providers": providers })).await;

    assert_eq!((status.as_u16(), refused["code"].as_str()), (409, Some("providers-fixed")), "{refused}");
  }

  assert_eq!(
    get(&front, "/rooms/-200/providers").await.1,
    json!({ "providers": ["road-a", "record"], "chosen": true, "fileLimit": null }),
    "a refusal wrote nothing"
  );
}

#[tokio::test]
async fn an_addition_the_service_does_not_declare_or_a_room_added_before_is_refused_and_writes_nothing() {
  let scratch = Scratch::new().await;
  let (front, _listing, _plain) = front(&scratch).await;

  added_room(&front, adding("road-a", -300)).await;

  for (body, status, code) in [
    (adding("road-a", -999), 409, "room-unknown"),
    (adding("road-a", -300), 409, "room-added"),
    (adding("record", -500), 400, "bad-request"),
    (adding("road-z", -500), 400, "bad-request"),
    (json!({ "provider": "road-a", "roomId": -100, "mode": "avatar" }), 400, "bad-request"),
    (json!({ "provider": "road-a" }), 400, "bad-request"),
  ] {
    let (answered, refused) = added_room(&front, body.clone()).await;

    assert_eq!((answered.as_u16(), refused["code"].as_str()), (status, Some(code)), "{body}: {refused}");
  }

  let kept = scratch.texts(r#"SELECT "chat_id"::text FROM "added_rooms" ORDER BY "chat_id""#).await;

  assert_eq!(kept, ["-300"], "nothing refused was written");
  assert_eq!(
    scratch.texts(r#"SELECT DISTINCT "chat_id"::text FROM "room_providers""#).await,
    ["-300"],
    "no refused room had its providers set"
  );
}

#[tokio::test]
async fn a_line_of_the_room_goes_in_its_own_voice_under_its_leaders_account() {
  let scratch = Scratch::new().await;
  let (front, listing, _plain) = front(&scratch).await;
  let receiver = front.receiver();

  added_room(&front, adding("road-a", -100)).await;
  added_room(&front, adding("road-a", -200)).await;

  // Room -100 is led by the account that owns the supervisor it names; room -200 names none.
  let mut leader = registration("agent-b", "Agent B", vec!["agent-b"], None);

  leader.row.insert("ownerAccount".to_owned(), json!(77));
  front.standing.agency.registering(vec![leader]);
  scratch
    .run(
      r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES (-100, 'agent-b')"#,
      vec![],
    )
    .await;

  // A line the record keeps goes on to the service, and a send on the service's road goes out the same way: in the
  // voice the service answers the room by, which names none for a service with several voices standing.
  receiver.speech().kept(-100, "kept in the record", None, None, None).await.unwrap();
  receiver
    .speech()
    .act("road-a", &ChatSendRequest::new(-100, ChatSend::Typing { on: true }))
    .await
    .unwrap();

  // The owner's own words keep the owner's voice.
  let mut owners = ChatSendRequest::new(-100, ChatSend::Typing { on: true });

  owners.mode = Some(ChatVoice::HumanReader);
  receiver.speech().act("road-a", &owners).await.unwrap();
  receiver.speech().kept(-200, "led by no one", None, None, None).await.unwrap();

  // Each send into the led room goes out in its leader's account but a person's own words, which never do, and one
  // into a room led by no one names none.
  let voices: Vec<(i64, Option<ChatVoice>, Option<i64>)> = listing
    .sent()
    .iter()
    .map(|request| (request.room_id, request.mode, request.account_id))
    .collect();

  assert_eq!(
    voices,
    [
      (-100, None, Some(77)),
      (-100, None, Some(77)),
      (-100, Some(ChatVoice::HumanReader), None),
      (-200, None, None),
    ]
  );
}

// The voice, the speaker and the account an agent's send to room -100 on road-a is given; why where it has no voice
// there.
async fn spoken_as(
  front: &Front,
  agent: &str,
) -> Result<(Option<ChatVoice>, Option<String>, Option<i64>), String> {
  let receiver = front.receiver();
  let mut request = ChatSendRequest::new(-100, ChatSend::Typing { on: true });

  bmo_receiver::chat::reply::voice_of(
    &receiver,
    &Road::Service("road-a".to_owned()),
    agent,
    -100,
    &mut request,
    bmo_receiver::listings::Asked::Send,
  )
  .await?;

  Ok((request.mode, request.speaker, request.account_id))
}

#[tokio::test]
async fn an_agent_answers_in_its_own_account_where_it_is_in_the_room_and_in_its_owners_where_it_is_not() {
  let scratch = Scratch::new().await;
  let service = Arc::new(
    StandInChat::new("road-a")
      .holding(&[-100])
      .canning(&[ChatCapability::MemberList])
      .membering(
        -100,
        vec![ChatMember {
          person: Some(4_242),
          name: "Agent C's bot".to_owned(),
          status_message: None,
        }],
      ),
  );

  service.moding(ChatVoice::BotAccount, ChatModeStanding::Active);
  service.moding(ChatVoice::HumanAvatar, ChatModeStanding::Active);

  let front = stood_on(&scratch, OWNER, vec![service]).await;
  let account = |number: &str| json!([{ "service": "road-a", "number": number, "secret": "a-bot" }]);
  let mut accounted = registration("agent-c", "Agent C", vec!["agent-c"], None);
  let mut elsewhere = registration("agent-d", "Agent D", vec!["agent-d"], None);
  let mut owned = registration("agent-e", "Agent E", vec!["agent-e"], None);

  accounted.row.insert("accounts".to_owned(), account("4242"));
  elsewhere.row.insert("accounts".to_owned(), account("5353"));
  elsewhere.row.insert("ownerAccount".to_owned(), json!(88));
  owned.row.insert("ownerAccount".to_owned(), json!(77));
  front.standing.agency.registering(vec![
    registration("agent-b", "Agent B", vec!["agent-b"], None),
    accounted,
    elsewhere,
    owned,
  ]);
  // The agents with no account in the room answer in their owners' own accounts, which takes its avatar switch on.
  bmo_receiver::roads::avatar::set(scratch.db(), -100, true, 0).await.unwrap();

  // An agent whose own account is in the room speaks through it, naming no voice.
  assert_eq!(spoken_as(&front, "agent-c").await, Ok((None, Some("agent-c".to_owned()), None)));
  // An agent whose account is known to stand elsewhere, and one holding none, go in the account of the person who
  // owns each, never in the service's or another person's.
  assert_eq!(spoken_as(&front, "agent-d").await, Ok((Some(ChatVoice::HumanAvatar), None, Some(88))));
  assert_eq!(spoken_as(&front, "agent-e").await, Ok((Some(ChatVoice::HumanAvatar), None, Some(77))));
  // One naming no owner has no voice there, and nothing of the request is set.
  let voiceless = spoken_as(&front, "agent-b").await.unwrap_err();

  assert!(voiceless.contains("names no owner account"), "{voiceless}");
  // The agent registered as holding the account the service answers the room by speaks in the room's own voice,
  // which names none here, whatever its name.
  let default = front.receiver().default_answerer();

  assert_eq!(spoken_as(&front, &default).await, Ok((None, None, None)));
}

// The account the service answers the room by gives an agent the service's own voice by what its registration
// holds, and the default answerer setting's name gives nothing: the default answerer holding no such account
// answers in its owner's account like any agent.
#[tokio::test]
async fn the_services_own_voice_goes_to_the_agent_registered_with_the_services_account_not_to_a_name() {
  let scratch = Scratch::new().await;
  let service = Arc::new(StandInChat::new("road-a").holding(&[-100]).agent_in(-100, 6_161));

  service.moding(ChatVoice::BotAccount, ChatModeStanding::Active);
  service.moding(ChatVoice::HumanAvatar, ChatModeStanding::Active);

  let front = stood_on(&scratch, OWNER, vec![service]).await;
  let default = front.receiver().default_answerer();
  let mut answerer = registration(&default, "Agent A", vec![default.as_str()], None);
  let mut holder = registration("agent-c", "Agent C", vec!["agent-c"], None);

  answerer.row.insert("ownerAccount".to_owned(), json!(88));
  answerer.row.insert("accounts".to_owned(), json!([]));
  holder.row.insert(
    "accounts".to_owned(),
    json!([{ "service": "road-a", "number": "6161", "secret": "a-bot" }]),
  );
  front.standing.agency.registering(vec![answerer, holder]);
  // The default answerer answers in its owner's own account, which takes the room's avatar switch on.
  bmo_receiver::roads::avatar::set(scratch.db(), -100, true, 0).await.unwrap();

  assert_eq!(spoken_as(&front, "agent-c").await, Ok((None, None, None)));
  assert_eq!(spoken_as(&front, &default).await, Ok((Some(ChatVoice::HumanAvatar), None, Some(88))));
}

// An agent's own account the service turns down leaves the send unsent: it never goes again in a person's account,
// and the refusal says the agent's own account was turned down.
#[tokio::test]
async fn a_send_an_agents_own_account_is_refused_stays_unsent_and_says_why() {
  let scratch = Scratch::new().await;
  let service = Arc::new(StandInChat::new("road-a").holding(&[-100]).speaking_for(&[]));

  service.moding(ChatVoice::HumanAvatar, ChatModeStanding::Active);

  let front = stood_on(&scratch, OWNER, vec![service.clone()]).await;
  let mut owned = registration("agent-c", "Agent C", vec!["agent-c"], None);
  let mut request = ChatSendRequest::new(-100, ChatSend::Typing { on: true });

  owned.row.insert("ownerAccount".to_owned(), json!(88));
  front.standing.agency.registering(vec![owned]);
  request.speaker = Some("agent-c".to_owned());
  let refused = front.receiver().speech().act_as_agent("road-a", &request).await.unwrap_err();

  assert!(refused.to_string().contains("agent-c's own account was turned down"), "{refused}");
  assert!(service.sent().is_empty(), "nothing went in another account: {:?}", service.sent());
}

#[tokio::test]
async fn a_room_is_marked_held_where_it_was_added_or_the_record_keeps_a_message_of_it_never_for_a_title_alone()
 {
  let scratch = Scratch::new().await;
  let (front, _listing, _plain) = front(&scratch).await;

  scratch
    .run(r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES (-300, 'Kept before')"#, vec![])
    .await;
  scratch.message(-200, 1, 7).await;
  added_room(&front, adding("road-a", -100)).await;

  let (status, page) = get(&front, "/providers/road-a/rooms").await;
  let marks: Vec<(i64, bool, Value)> = page["items"]
    .as_array()
    .unwrap()
    .iter()
    .map(|room| (room["id"].as_i64().unwrap(), room["held"].as_bool().unwrap(), room["added"].clone()))
    .collect();

  assert_eq!(status.as_u16(), 200, "{page}");
  assert_eq!(
    marks,
    [(-300, false, json!(false)), (-200, true, json!(false)), (-100, true, json!(true))]
  );
}

#[tokio::test]
async fn the_contacts_of_an_account_are_relayed_with_their_room_held_or_not() {
  let scratch = Scratch::new().await;
  let (front, listing, _plain) = front(&scratch).await;

  added_room(&front, adding("road-a", -100)).await;

  let (status, page) = get(&front, "/providers/road-a/contacts?limit=2").await;

  assert_eq!(status.as_u16(), 200, "{page}");
  assert_eq!(
    json!({ "items": page["items"], "more": page["more"] }),
    json!({
      "items": [
        { "id": 51, "name": "Contact One", "kind": "person", "roomId": -100, "held": true, "added": true },
        { "id": 52, "name": "Contact Two", "kind": "person", "roomId": null, "held": false, "added": false },
      ],
      "more": true,
    })
  );

  for (path, status, code) in [
    ("/providers/road-b/contacts", 409, "contacts-unlisted"),
    ("/providers/record/contacts", 409, "contacts-unlisted"),
    ("/providers/road-z/contacts", 404, "not-found"),
    ("/providers/road-a/contacts?limit=many", 400, "bad-request"),
    ("/providers/road-a/contacts?accountId=seven", 400, "bad-request"),
  ] {
    let (answered, body) = get(&front, path).await;

    assert_eq!((answered.as_u16(), body["code"].as_str()), (status, Some(code)), "{path}: {body}");
  }

  // The account a listing is for is handed to the service as it came, and a listing naming none names none.
  let (status, page) = get(&front, "/providers/road-a/contacts?accountId=77").await;

  assert_eq!((status.as_u16(), page["items"].as_array().map(Vec::len)), (200, Some(3)), "{page}");

  let accounts: Vec<Option<i64>> =
    listing.contacts_asked.lock().unwrap().iter().map(|query| query.account_id).collect();

  assert_eq!(accounts, [None, Some(77)]);
}

#[tokio::test]
async fn people_beyond_the_contacts_are_found_by_name_for_the_asking_account_and_one_chosen_is_started() {
  let scratch = Scratch::new().await;
  let (front, listing, _plain) = front(&scratch).await;

  // Everyone under the name, each a contact of their own; nothing is started by a search.
  let (status, page) = get(&front, "/providers/road-a/people?name=%20far%20person%20&accountId=77").await;

  assert_eq!(status.as_u16(), 200, "{page}");
  assert_eq!(
    page,
    json!({
      "items": [
        { "id": 61, "name": "Far Person", "kind": "person", "roomId": null, "held": false, "added": false },
        { "id": 62, "name": "Far Person", "kind": "person", "roomId": null, "held": false, "added": false },
      ],
      "more": false,
    })
  );
  assert!(listing.started().is_empty(), "a search starts nothing");

  // The name goes trimmed, in the asking account alone.
  let asked: Vec<(String, Option<i64>)> = listing
    .people_asked
    .lock()
    .unwrap()
    .iter()
    .map(|query| (query.name.clone(), query.account_id))
    .collect();

  assert_eq!(asked, [("far person".to_owned(), Some(77))]);

  // A name nobody answers to is an empty page, not a refusal.
  let (status, page) = get(&front, "/providers/road-a/people?name=Nobody&accountId=77").await;

  assert_eq!((status.as_u16(), page), (200, json!({ "items": [], "more": false })));

  // The one chosen is started as any contact is, by their number.
  let start = json!({ "provider": "road-a", "contactId": 62, "accountId": 77 });
  let (status, room) = added_room(&front, start).await;

  assert_eq!(status.as_u16(), 201, "{room}");
  assert_eq!((room["id"].as_i64(), room["title"].as_str()), (Some(62), Some("Far Person")));

  let started: Vec<(String, Option<i64>)> = listing
    .started()
    .iter()
    .map(|start| (format!("{:?}", start.start), start.account_id))
    .collect();

  assert_eq!(
    started,
    [(format!("{:?}", bmo_chat_client::ChatStart::OneToOne { contact_id: 62 }), Some(77))]
  );

  for (path, status, code) in [
    ("/providers/road-b/people?name=Far", 409, "people-unsearched"),
    ("/providers/record/people?name=Far", 409, "people-unsearched"),
    ("/providers/road-z/people?name=Far", 404, "not-found"),
    ("/providers/road-a/people?name=%20%20", 400, "bad-request"),
    ("/providers/road-a/people", 400, "bad-request"),
    ("/providers/road-a/people?name=Far&accountId=seven", 400, "bad-request"),
  ] {
    let (answered, body) = get(&front, path).await;

    assert_eq!((answered.as_u16(), body["code"].as_str()), (status, Some(code)), "{path}: {body}");
  }
}

#[tokio::test]
async fn a_conversation_started_on_the_service_is_added_as_the_room_it_comes_to() {
  let scratch = Scratch::new().await;
  let (front, listing, _plain) = front(&scratch).await;

  let (status, room) = added_room(&front, json!({ "provider": "road-a", "contactId": 52 })).await;

  assert_eq!(status.as_u16(), 201, "{room}");
  assert_eq!(
    (room["id"].as_i64(), room["title"].as_str(), room["added"].as_bool()),
    (Some(52), Some("Contact Two"), Some(true))
  );
  assert_eq!(
    get(&front, "/rooms/52/providers").await.1,
    json!({ "providers": ["road-a", "record"], "chosen": true, "fileLimit": null })
  );

  let group = json!({
    "provider": "road-a", "contactIds": [51, 53], "title": "Plans", "accountId": 77,
  });
  let (status, room) = added_room(&front, group).await;

  assert_eq!(status.as_u16(), 201, "{room}");
  assert_eq!(
    (room["id"].as_i64(), room["title"].as_str(), room["added"].as_bool()),
    (Some(-700), Some("Plans"), Some(true))
  );

  // The account a start names is the one the service is asked to start it in; a start naming none names none.
  let accounts: Vec<Option<i64>> = listing.started().iter().map(|start| start.account_id).collect();

  assert_eq!(accounts, [None, Some(77)]);
}

#[tokio::test]
async fn a_start_the_service_does_not_declare_know_or_make_is_refused_and_writes_nothing() {
  let scratch = Scratch::new().await;
  let (front, listing, _plain) = front(&scratch).await;
  let start = |body: Value| {
    let mut body = body;

    body["provider"] = json!(body["provider"].as_str().unwrap_or("road-a"));
    body
  };

  for (body, status, code) in [
    (start(json!({ "provider": "road-b", "contactId": 52 })), 409, "chats-unstarted"),
    (start(json!({ "contactId": 99 })), 409, "contact-unknown"),
    (start(json!({ "contactIds": [52], "title": "Refused" })), 409, "start-refused"),
    (start(json!({ "contactId": 51 })), 201, ""),
    (start(json!({ "contactId": 51 })), 409, "room-added"),
    (start(json!({ "contactIds": [52] })), 400, "bad-request"),
    (start(json!({ "contactIds": [52], "title": " " })), 400, "bad-request"),
    (start(json!({ "contactId": 52, "roomId": -200 })), 400, "bad-request"),
    (start(json!({ "contactId": 52, "accountId": "seven" })), 400, "bad-request"),
  ] {
    let (answered, refused) = added_room(&front, body.clone()).await;

    assert_eq!(answered.as_u16(), status, "{body}: {refused}");

    if status != 201 {
      assert_eq!(refused["code"].as_str(), Some(code), "{body}: {refused}");
    }
  }

  let asked: Vec<String> = listing.started().iter().map(|start| format!("{:?}", start.start)).collect();

  assert_eq!(
    asked,
    [
      "OneToOne { contact_id: 99 }",
      "Group { title: \"Refused\", contact_ids: [52] }",
      "OneToOne { contact_id: 51 }",
      "OneToOne { contact_id: 51 }",
    ]
  );

  let kept = scratch.texts(r#"SELECT "chat_id"::text FROM "added_rooms" ORDER BY "chat_id""#).await;

  assert_eq!(kept, ["-100"]);
}

async fn own_rooms(front: &Front, path: &str) -> Vec<i64> {
  get(front, path).await.1["rooms"]
    .as_array()
    .unwrap()
    .iter()
    .filter_map(Value::as_i64)
    .filter(|room| *room == -200)
    .collect()
}

#[tokio::test]
async fn the_account_that_adds_a_room_is_its_member_and_leaving_then_adding_again_brings_it_back() {
  let scratch = Scratch::new().await;
  let (front, _listing, _plain) = front(&scratch).await;
  let rooms = format!("/accounts/{OWNERS_ACCOUNT}/rooms");

  assert_eq!(added_room(&front, adding("road-a", -200)).await.0.as_u16(), 201);
  assert_eq!(own_rooms(&front, &rooms).await, [-200], "a room with no message stands at once");
  assert_eq!(
    added_room(&front, adding("road-a", -200)).await.1["code"].as_str(),
    Some("room-added"),
    "a member adding it again is refused"
  );

  let (status, _) = keyed(
    &front,
    OWNERS_ACCOUNT,
    "DELETE",
    &format!("/rooms/-200/accounts/{OWNERS_ACCOUNT}?by={OWNERS_ACCOUNT}"),
    None,
  )
  .await;

  assert_eq!(status.as_u16(), 204);
  assert_eq!(own_rooms(&front, &rooms).await, Vec::<i64>::new());

  let (status, room) = added_room(&front, adding("road-a", -200)).await;

  assert_eq!(status.as_u16(), 201, "{room}");
  assert_eq!(own_rooms(&front, &rooms).await, [-200], "adding it again brings it back");

  let contact = json!({ "provider": "road-a", "contactId": 51 });
  let leave = format!("/rooms/-100/accounts/{OWNERS_ACCOUNT}?by={OWNERS_ACCOUNT}");

  assert_eq!(added_room(&front, contact.clone()).await.0.as_u16(), 201);
  assert_eq!(added_room(&front, contact.clone()).await.1["code"].as_str(), Some("room-added"));
  assert_eq!(keyed(&front, OWNERS_ACCOUNT, "DELETE", &leave, None).await.0.as_u16(), 204);

  let (status, room) = added_room(&front, contact).await;

  assert_eq!(status.as_u16(), 201, "{room}: a conversation started again is the same room, back");
}

#[tokio::test]
async fn an_account_that_is_no_owner_adds_an_added_room_again_only_from_its_own_messenger_rooms() {
  let scratch = Scratch::new().await;
  let (front, _listing, _plain) = front(&scratch).await;
  let other = 2;

  assert_eq!(added_room(&front, adding("road-a", -200)).await.0.as_u16(), 201);

  let (status, refused) = keyed(&front, other, "POST", "/rooms", Some(adding("road-a", -200))).await;

  assert_eq!((status.as_u16(), refused["code"].as_str()), (409, Some("room-added")), "{refused}");

  front.standing.web.setting_messenger(
    other,
    "road-a",
    Some(ChatMessengerAccount {
      mode: bmo_chat_client::ChatAccountWay::Node,
      handle: None,
      node: Some("node-a".to_owned()),
    }),
  );

  let (status, room) = keyed(&front, other, "POST", "/rooms", Some(adding("road-a", -200))).await;

  assert_eq!(status.as_u16(), 201, "{room}");
  assert_eq!(
    own_rooms(&front, &format!("/accounts/{other}/rooms")).await,
    [-200],
    "it is a member now"
  );
}

//! What a chat service lists is answered off the last listing kept in the store and read again beside the call
//! (`docs/receiver.md`, 「A listing is read beside the call」): a room and the room's whole list answer while the
//! road that lists the room's members answers nothing, one room is listed once a span however many readings ask,
//! a change of members reaches the answer within a span of it, and a listing whose road has gone quiet for the
//! bound — or a road that refuses to list at all — calls nobody in and lets no one read, until that road is asked
//! about again and answers. A refusal the road means stands until a listing comes, whatever fails while it waits
//! to be asked about again. The bound that takes a kept list back is measured across the asks that brought
//! nothing, from the first of them to the last, so a list once taken back stays taken back until a listing comes
//! in, whether or not anybody reads the room meanwhile.

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use bmo_chat_client::{ChatCapability, ChatMember, ChatSend, ChatSendRequest, ChatVoice};
use bmo_receiver::listings::{Asked, Spans};
use bmo_receiver::receiver::wake::agents;
use bmo_receiver::receiver::{NotReceived, Receiver};
use bmo_receiver::roads::{Road, providers};
use serde_json::json;

use crate::integration::common::Scratch;
use crate::integration::common::helpers::member;
use crate::integration::common::queue::{Front, get, stood_keeping_for};
use crate::integration::common::units::{AGENT, SENDER, StandInChat, registration};

const ROOM: i64 = -910;
const OTHER: i64 = -911;
const ROAD: &str = "chat-a";
// The supervisor standing in the room only through its account there, and the number that account wears.
const ACCOUNTED: &str = "agent-c";
const ACCOUNT: i64 = 7_001;
// The moment a reading that waits on nothing takes: a tenth of the span the tests list within.
const QUICK: Duration = Duration::from_millis(400);

// The spans a test of a listing keeps: a listing is asked in a moment, a reading waits a moment for the first of
// a room, and each span stands long enough that readings run one after another fall inside it.
fn spans() -> Spans {
  Spans {
    members: Duration::from_millis(600),
    pages: Duration::from_millis(600),
    ask: Duration::from_millis(250),
    wait: Duration::from_millis(120),
    first: Duration::from_millis(120),
    failed: Duration::from_millis(80),
    stale: Duration::from_secs(30),
  }
}

// The capabilities a screen's listings and a room's members all stand declared by.
const LISTS: &[ChatCapability] =
  &[ChatCapability::MemberList, ChatCapability::RoomList, ChatCapability::ContactList];

// The front standing on one chat service holding both rooms, each titled and chosen onto it, with the one
// supervisor the agency registers standing in the room by its account alone.
async fn front(scratch: &Scratch, chat: Arc<StandInChat>, given: Spans) -> Front {
  let front = stood_keeping_for(scratch, vec![chat], given).await;

  for room in [ROOM, OTHER] {
    scratch
      .run(
        &format!(r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES ({room}, 'Listed Room')"#),
        vec![],
      )
      .await;
    providers::choose(scratch.db(), room, &[ROAD.to_owned()]).await.unwrap();
  }

  let mut standing = registration(ACCOUNTED, "Accounted", vec![ACCOUNTED], None);

  standing.row.insert("ownerAccount".to_owned(), json!(72));
  standing
    .row
    .insert("accounts".to_owned(), json!([{ "service": ROAD, "number": ACCOUNT.to_string() }]));

  front.standing.agency.registering(vec![standing]);

  front
}

// Every moment the listings keep, moved that far into the past: what a span or a bound is measured from.
async fn age(scratch: &Scratch, millis: i64) {
  scratch
    .run(
      r#"UPDATE "chat_listings" SET
           "listed_at" = CASE WHEN "listed_at" = 0 THEN 0 ELSE "listed_at" - $1 END,
           "failed_at" = CASE WHEN "failed_at" = 0 THEN 0 ELSE "failed_at" - $1 END,
           "silent_since" = CASE WHEN "silent_since" = 0 THEN 0 ELSE "silent_since" - $1 END"#,
      vec![millis.into()],
    )
    .await;
}

// Waits until a failed ask stands written after the last list: an ask is written by a task of its own.
async fn failure_kept(scratch: &Scratch) {
  let sql = r#"SELECT COUNT(*) FROM "chat_listings" WHERE "failed_at" > "listed_at""#;

  for _ in 0..500 {
    if scratch.count(sql, vec![]).await > 0 {
      return;
    }

    tokio::time::sleep(Duration::from_millis(5)).await;
  }

  panic!("no failed ask was written");
}

// The supervisors answering the room, which none of them names: only a listing can call any of them in.
async fn answerers(front: &Front) -> Vec<String> {
  agents::named_designated(&front.receiver(), ROOM, Asked::Wake)
    .await
    .unwrap()
    .into_iter()
    .map(|agent| agent.name)
    .collect()
}

// The room listed with `person` standing in it, and the same room listed empty afterwards.
fn room_of(members: Vec<ChatMember>, others: Vec<ChatMember>) -> Arc<StandInChat> {
  Arc::new(
    StandInChat::new(ROAD)
      .holding(&[ROOM, OTHER])
      .canning(LISTS)
      .membering(ROOM, members)
      .membering(OTHER, others),
  )
}

#[tokio::test]
async fn the_room_list_and_a_room_answer_while_their_road_lists_nothing() {
  let scratch = Scratch::new().await;
  let quiet = Arc::new(
    StandInChat::new(ROAD)
      .holding(&[ROOM, OTHER])
      .canning(LISTS)
      .listing_silent()
      .membering(ROOM, vec![]),
  );
  // The silent road's asks stay pending throughout, however slowly a loaded machine runs the readings below.
  let quiet_spans = Spans {
    ask: Duration::from_secs(30),
    ..spans()
  };
  let front = front(&scratch, quiet.clone(), quiet_spans).await;

  let began = Instant::now();
  let (status, list) = get(&front, "/rooms").await;
  let whole = began.elapsed();

  assert_eq!(status, StatusCode::OK, "{list}");
  assert!(whole < QUICK, "the room list waited {whole:?} on a road that lists nothing");

  let began = Instant::now();
  let (status, room) = get(&front, &format!("/rooms/{ROOM}")).await;
  let read = began.elapsed();

  assert_eq!(status, StatusCode::OK, "{room}");
  assert!(read < QUICK, "a room waited {read:?} on a road that lists nothing");

  // Who leads the room is read narrow while its road lists nothing: no supervisor is called in by an account the
  // road would have listed, and the room's own record names none.
  let (status, leaders) = get(&front, &format!("/rooms/{ROOM}/leaders")).await;

  assert_eq!(status, StatusCode::OK, "{leaders}");
  assert_eq!(leaders["leaders"], json!([]), "a road that lists nothing calls no supervisor in");

  // A screen's list of nothing kept yet is answered with the plain sentence that it is being read, and within the
  // bound the reading says it will wait — not with a wait on the road.
  for path in [
    format!("/rooms/{ROOM}/members"),
    format!("/providers/{ROAD}/rooms"),
    format!("/providers/{ROAD}/contacts"),
  ] {
    let began = Instant::now();
    let (status, answer) = get(&front, &path).await;

    assert_eq!((status.as_u16(), answer["code"].as_str()), (503, Some("not-ready")), "{path}: {answer}");
    assert!(answer["error"].as_str().is_some_and(|said| !said.is_empty()), "{path}: {answer}");
    assert!(began.elapsed() < QUICK, "{path} waited {:?}", began.elapsed());
  }
}

#[tokio::test]
async fn a_rooms_members_are_listed_once_a_span_however_many_readings_ask() {
  let scratch = Scratch::new().await;
  let chat = room_of(vec![member(ACCOUNT, "Person One")], vec![member(7_500, "Person Two")]);
  let front = front(&scratch, chat.clone(), spans()).await;
  let asked = || chat.members_asked.lock().unwrap().clone();

  for _ in 0..4 {
    assert_eq!(
      agents::room_members(&front.receiver(), ROOM, Asked::Wake).await.unwrap().unwrap().1,
      vec![ACCOUNT]
    );
    assert_eq!(
      agents::room_members(&front.receiver(), OTHER, Asked::Audience)
        .await
        .unwrap()
        .unwrap()
        .1,
      vec![7_500]
    );
  }

  assert_eq!(
    asked(),
    vec![ROOM, OTHER],
    "eight readings of two rooms listed each room once, each its own list"
  );

  age(&scratch, 700).await;

  assert!(agents::room_members(&front.receiver(), ROOM, Asked::Wake).await.unwrap().is_some());

  // The ask of a room past its span goes beside the reading, so its own answer stands until it comes in.
  for _ in 0..10 {
    if asked().len() > 2 {
      break;
    }

    tokio::time::sleep(Duration::from_millis(20)).await;
  }

  assert_eq!(asked(), vec![ROOM, OTHER, ROOM], "past its span the room is listed again, and once");
}

#[tokio::test]
async fn a_room_never_listed_answers_from_the_people_its_own_record_names() {
  let scratch = Scratch::new().await;
  let quiet = Arc::new(StandInChat::new(ROAD).holding(&[ROOM]).canning(LISTS).listing_silent());
  let front = front(&scratch, quiet.clone(), spans()).await;
  // The receiver's own record knows the person stood there: their words came in on that road.
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via")
         VALUES (-910, 1, 7001, 'Person One', 1000, 'Here', 'chat-a')"#,
      vec![],
    )
    .await;

  assert_eq!(
    agents::room_members(&front.receiver(), ROOM, Asked::Wake).await.unwrap().unwrap().1,
    vec![ACCOUNT],
    "a room never listed answers with the one sender its own record keeps there"
  );
  assert_eq!(
    answerers(&front).await,
    vec![ACCOUNTED.to_owned()],
    "and that answer calls its supervisor in, as a listing would"
  );
}

// What the room's own record names there answers a reading that carries words into a room never listed and nothing
// else: it leads no room, governs none and reads none, so the readings that decide those are the ones that wait on
// a listing of their own span. A reading that judges off the members waits for the first listing the room ever had
// and for nothing after it; only a reading asked to show the list itself waits where it has nothing to show.
#[test]
fn each_reading_holds_its_own_answer_where_the_listing_does_not_stand_ready() {
  use bmo_receiver::listings::Holds;

  assert_eq!(
    (Asked::Wake.holds(), Asked::Send.holds()),
    (Holds::Record, Holds::Record),
    "the wake and the send answering it read the room off its record, so a supervisor woken by its account answers
     there in that account and not the owner's"
  );
  assert_eq!(
    (Asked::Audience.holds(), Asked::Governing.holds()),
    (Holds::Current, Holds::Current),
    "who hears a round, and who governs the room, are judged off a listing within its span alone"
  );
  assert_eq!(
    (Asked::By("the route /rooms/{roomId}/leaders").holds(), Asked::Matching.holds(),),
    (Holds::Kept, Holds::Kept),
    "every other reading answers what stands kept and calls nobody in beyond it"
  );
  assert_eq!(
    Asked::Screen("the route /rooms/{roomId}/members").holds(),
    Holds::Screen,
    "a reading asked for the list itself is the one that waits where nothing usable stands"
  );
}

// A room never listed is read off its own record by the wake alone: the leaders a console reads are the supervisors
// a listing calls in, and the people the record names stand in none of them.
#[tokio::test]
async fn the_people_a_room_records_there_lead_it_no_more_than_they_read_it() {
  let scratch = Scratch::new().await;
  let quiet = Arc::new(StandInChat::new(ROAD).holding(&[ROOM]).canning(LISTS).listing_silent());
  let front = front(&scratch, quiet.clone(), spans()).await;
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via")
         VALUES (-910, 1, 7001, 'Person One', 1000, 'Here', 'chat-a')"#,
      vec![],
    )
    .await;

  assert_eq!(
    answerers(&front).await,
    vec![ACCOUNTED.to_owned()],
    "the wake of a room never listed reads it off its record, so its first message is not lost"
  );

  let (status, leaders) = get(&front, &format!("/rooms/{ROOM}/leaders")).await;

  assert_eq!(status, StatusCode::OK, "{leaders}");
  assert_eq!(
    leaders["leaders"],
    json!([]),
    "and the same people give that supervisor no lead of the room, which reads only what its road listed"
  );
}

#[tokio::test]
async fn a_road_that_refuses_to_list_members_calls_no_one_in_even_where_its_record_names_them() {
  let scratch = Scratch::new().await;
  // The service holds the room and answers what it says of it, but declares no member list at all.
  let unlisting = Arc::new(StandInChat::new(ROAD).holding(&[ROOM]).canning(&[]));
  let front = front(&scratch, unlisting.clone(), spans()).await;

  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via")
         VALUES (-910, 1, 7001, 'Person One', 1000, 'Here', 'chat-a')"#,
      vec![],
    )
    .await;

  assert_eq!(
    agents::room_members(&front.receiver(), ROOM, Asked::Wake).await.unwrap(),
    None,
    "a road that will not list members lets nothing answer, not the people the record names"
  );
  assert!(answerers(&front).await.is_empty(), "and it calls nobody in");
}

#[tokio::test]
async fn a_member_who_leaves_the_room_stops_answering_it_within_a_span() {
  let scratch = Scratch::new().await;
  let chat = room_of(vec![member(ACCOUNT, "Person One")], vec![]);
  let front = front(&scratch, chat.clone(), spans()).await;

  assert_eq!(
    answerers(&front).await,
    vec![ACCOUNTED.to_owned()],
    "the account standing in the room answers it"
  );

  chat.relisting(ROOM, vec![]);

  assert_eq!(
    answerers(&front).await,
    vec![ACCOUNTED.to_owned()],
    "within its span the room is still answered off the listing kept, with no wait on the road"
  );

  age(&scratch, 700).await;

  // The reading past the span answers off what stands kept and asks again beside itself; the next reading takes
  // the new list, so a member who left keeps the room for no longer than a span and the ask of it.
  assert_eq!(answerers(&front).await, vec![ACCOUNTED.to_owned()]);

  for _ in 0..10 {
    tokio::time::sleep(Duration::from_millis(20)).await;

    if answerers(&front).await.is_empty() {
      break;
    }
  }

  assert!(answerers(&front).await.is_empty(), "the member who left answers the room no longer");
}

// A room nobody has read for longer than the bound a quiet road's list is kept for still answers off its list, so
// long as its road has never been asked and failed: a list nobody asked for is only old, and an old one answers.
#[tokio::test]
async fn a_room_nobody_has_read_for_a_while_answers_off_its_list_while_its_road_is_well() {
  let scratch = Scratch::new().await;
  let chat = room_of(vec![member(ACCOUNT, "Person One")], vec![]);
  let given = Spans {
    members: Duration::from_millis(200),
    stale: Duration::from_millis(400),
    ..spans()
  };
  let front = front(&scratch, chat.clone(), given).await;

  assert_eq!(
    answerers(&front).await,
    vec![ACCOUNTED.to_owned()],
    "the listing answers while the road answers it"
  );

  // Longer than the bound, with no reading of the room in between and so no ask that could have failed.
  age(&scratch, 500).await;

  assert_eq!(
    agents::room_members(&front.receiver(), ROOM, Asked::Wake).await.unwrap().unwrap().1,
    vec![ACCOUNT],
    "a list only old answers at once, to a room nobody has read for longer than the bound"
  );
  assert_eq!(
    answerers(&front).await,
    vec![ACCOUNTED.to_owned()],
    "so a message in the quiet room wakes the supervisor standing there by its account"
  );
}

// One ask that brought nothing does not yet make a road quiet on its listing: the bound is the span across which
// asks go on bringing nothing, and one ask spans nothing, so a room nobody has read since one passing failure keeps
// answering off its list however long that failure recedes into the past.
#[tokio::test]
async fn one_passing_failure_leaves_a_long_unread_room_answering_off_its_list() {
  let scratch = Scratch::new().await;
  let chat = room_of(vec![member(ACCOUNT, "Person One")], vec![]);
  let given = Spans {
    members: Duration::from_millis(200),
    stale: Duration::from_millis(400),
    ask: Duration::from_millis(60),
    failed: Duration::from_millis(60),
    ..spans()
  };
  let front = front(&scratch, chat.clone(), given).await;
  let receiver = front.receiver();

  assert_eq!(
    agents::room_members(&receiver, ROOM, Asked::Wake).await.unwrap().unwrap().1,
    vec![ACCOUNT],
    "the listing answers while the road answers it"
  );

  // The road fails once, in passing, a reading past the span asking it.
  chat.denying_members(503, bmo_chat_client::ErrorCode::NotReady, "The road is already reading runs.");

  age(&scratch, 300).await;

  let asked = chat.members_asked.lock().unwrap().len();

  for _ in 0..10 {
    tokio::time::sleep(Duration::from_millis(20)).await;
    agents::room_members(&receiver, ROOM, Asked::Wake).await.unwrap();

    if chat.members_asked.lock().unwrap().len() > asked {
      break;
    }
  }

  failure_kept(&scratch).await;

  // The road is well again, and nothing asks it while nobody reads the room.
  chat.listing_members_again();

  // Longer than the bound, with no reading and so no ask in between: no ask went on failing.
  age(&scratch, 500).await;

  let began = Instant::now();

  assert_eq!(
    agents::room_members(&receiver, ROOM, Asked::Wake).await.unwrap().unwrap().1,
    vec![ACCOUNT],
    "a list whose road failed once and has not been asked since is only old, and an old one answers"
  );
  assert!(began.elapsed() < QUICK, "the room waited {:?} on its own list", began.elapsed());
  assert_eq!(
    answerers(&front).await,
    vec![ACCOUNTED.to_owned()],
    "so a message coming back to the room wakes the supervisor standing there by its account"
  );
}

// A road that has been asked and has brought nothing for the bound takes its own list back: what it stands kept
// answers nobody, and the room is not handed to the people its record names.
#[tokio::test]
async fn a_listing_whose_road_has_gone_quiet_for_the_bound_calls_no_one_in() {
  let scratch = Scratch::new().await;
  let chat = room_of(vec![member(ACCOUNT, "Person One")], vec![]);
  let given = Spans {
    members: Duration::from_millis(200),
    stale: Duration::from_millis(400),
    ask: Duration::from_millis(60),
    failed: Duration::from_millis(60),
    ..spans()
  };
  let front = front(&scratch, chat.clone(), given).await;
  // The room's own record keeps the same person standing there: were a gone listing to fall back on it, that
  // supervisor would be answering again.
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via")
         VALUES (-910, 1, 7001, 'Person One', 1000, 'Here', 'chat-a')"#,
      vec![],
    )
    .await;

  assert_eq!(
    answerers(&front).await,
    vec![ACCOUNTED.to_owned()],
    "the listing answers while the road answers it"
  );

  chat.hush();

  // The readings go on coming, each asking beside itself and each ask bringing nothing: the road is quiet on the
  // listing from the first of them, and past the bound nothing it listed answers.
  let receiver = front.receiver();

  for _ in 0..40 {
    tokio::time::sleep(Duration::from_millis(60)).await;

    if agents::room_members(&receiver, ROOM, Asked::Wake).await.unwrap().is_none() {
      break;
    }
  }

  assert_eq!(
    agents::room_members(&receiver, ROOM, Asked::Wake).await.unwrap(),
    None,
    "a listing whose road has been quiet for the bound answers nobody, not the people the record names there"
  );
  assert_eq!(
    answerers(&front).await,
    Vec::<String>::new(),
    "so the room is answered by nobody while its road stays out of reach"
  );
}

// A list once taken back stays taken back while the road stays out of reach, whatever the age of the ask that took
// it: the quiet is measured across the failed asks, not up to the present moment, so a room nobody reads meanwhile
// does not open again between two readings. Only a listing coming in gives the room back.
#[tokio::test]
async fn a_listing_taken_back_by_a_quiet_road_stays_taken_back_while_nobody_reads_it() {
  let scratch = Scratch::new().await;
  let chat = room_of(vec![member(ACCOUNT, "Person One")], vec![]);
  let given = Spans {
    members: Duration::from_millis(200),
    stale: Duration::from_millis(400),
    ask: Duration::from_millis(60),
    failed: Duration::from_millis(60),
    ..spans()
  };
  let front = front(&scratch, chat.clone(), given).await;
  let receiver = front.receiver();
  // The room's own record keeps the same person standing there, so a room fallen back on its record would show a
  // supervisor answering it again.
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via")
         VALUES (-910, 1, 7001, 'Person One', 1000, 'Here', 'chat-a')"#,
      vec![],
    )
    .await;

  assert_eq!(
    answerers(&front).await,
    vec![ACCOUNTED.to_owned()],
    "the listing answers while the road answers it"
  );

  // The road cannot list right now, and the readings go on asking it, each ask bringing nothing.
  chat.denying_members(503, bmo_chat_client::ErrorCode::NotReady, "The road is already reading runs.");

  for _ in 0..40 {
    tokio::time::sleep(Duration::from_millis(60)).await;

    if agents::room_members(&receiver, ROOM, Asked::Wake).await.unwrap().is_none() {
      break;
    }
  }

  assert_eq!(
    agents::room_members(&receiver, ROOM, Asked::Wake).await.unwrap(),
    None,
    "the asks having brought nothing across the bound, the list is taken back"
  );

  // Nobody reads the room, and so nothing asks the road, for longer than the bound. The failed asks do not grow
  // any less quiet by standing unanswered: the list is still taken back, and answers nobody.
  age(&scratch, 700).await;

  let began = Instant::now();

  assert_eq!(
    agents::room_members(&receiver, ROOM, Asked::Wake).await.unwrap(),
    None,
    "a list once taken back is not given back by the last failed ask growing old"
  );
  assert!(
    began.elapsed() < QUICK,
    "the reading waited {:?} on a road that has not listed its room",
    began.elapsed()
  );
  assert_eq!(
    answerers(&front).await,
    Vec::<String>::new(),
    "so the room is answered by nobody while its road stays out of reach"
  );

  // The road takes listing up again, and the room is answered off the list it brings.
  chat.listing_members_again();

  for _ in 0..40 {
    tokio::time::sleep(Duration::from_millis(60)).await;

    if !answerers(&front).await.is_empty() {
      break;
    }
  }

  assert_eq!(
    answerers(&front).await,
    vec![ACCOUNTED.to_owned()],
    "a listing coming in ends the quiet and the room answers off it again"
  );
}

// A road that fails fast is asked once per bound however many readings come past the listing's span: the asking
// without a pause is what the item is to end.
#[tokio::test]
async fn a_room_past_its_span_is_asked_for_once_while_the_road_keeps_failing() {
  let scratch = Scratch::new().await;
  let chat = room_of(vec![member(ACCOUNT, "Person One")], vec![]);
  let given = Spans {
    failed: Duration::from_millis(1_500),
    ..spans()
  };
  let front = front(&scratch, chat.clone(), given).await;
  let asked = || chat.members_asked.lock().unwrap().clone();

  assert_eq!(
    agents::room_members(&front.receiver(), ROOM, Asked::Wake).await.unwrap().unwrap().1,
    vec![ACCOUNT]
  );
  assert_eq!(asked(), vec![ROOM], "the room was listed once, as it had never been listed");

  chat.hush();

  age(&scratch, 700).await;

  // Readings of the room past its span, each of which answers off what stands kept while the road fails.
  for _ in 0..8 {
    assert_eq!(
      agents::room_members(&front.receiver(), ROOM, Asked::Wake).await.unwrap().unwrap().1,
      vec![ACCOUNT],
      "what stands kept answers until it grows too old to answer with"
    );

    tokio::time::sleep(Duration::from_millis(60)).await;
  }

  assert_eq!(
    asked(),
    vec![ROOM, ROOM],
    "the room was asked for again once, and its failure kept: not once a reading"
  );
}

// A refusal that says only that the road cannot answer right now is the road answering nothing: what stands kept
// goes on answering within its own bound.
#[tokio::test]
async fn a_road_that_cannot_answer_right_now_keeps_its_kept_list_answering() {
  let scratch = Scratch::new().await;
  let chat = room_of(vec![member(ACCOUNT, "Person One")], vec![]);
  let front = front(&scratch, chat.clone(), spans()).await;

  assert_eq!(
    agents::room_members(&front.receiver(), ROOM, Asked::Wake).await.unwrap().unwrap().1,
    vec![ACCOUNT]
  );

  chat.denying_members(503, bmo_chat_client::ErrorCode::NotReady, "The road is already reading runs.");

  age(&scratch, 700).await;

  assert_eq!(
    agents::room_members(&front.receiver(), ROOM, Asked::Wake).await.unwrap().unwrap().1,
    vec![ACCOUNT]
  );

  for _ in 0..10 {
    tokio::time::sleep(Duration::from_millis(20)).await;

    if agents::room_members(&front.receiver(), ROOM, Asked::Wake).await.unwrap().unwrap().1 != vec![ACCOUNT]
    {
      break;
    }
  }

  assert_eq!(
    agents::room_members(&front.receiver(), ROOM, Asked::Wake).await.unwrap().unwrap().1,
    vec![ACCOUNT],
    "a busy road's own refusal is silence, not a refusal of the room"
  );
}

// A refusal the road means stands until a listing comes after it, whatever fails while it waits to be asked
// about again: a failure that says only that the road cannot answer now takes nothing over it.
#[tokio::test]
async fn a_passing_failure_after_a_refusal_the_road_means_leaves_the_refusal_answering() {
  let scratch = Scratch::new().await;
  let chat = room_of(vec![member(ACCOUNT, "Person One")], vec![]);
  let front = front(&scratch, chat.clone(), spans()).await;
  let receiver = front.receiver();

  assert_eq!(
    agents::room_members(&receiver, ROOM, Asked::Wake).await.unwrap().unwrap().1,
    vec![ACCOUNT],
    "the road lists the room at first"
  );

  chat.denying_members(
    403,
    bmo_chat_client::ErrorCode::Forbidden,
    "The account is no longer in this chat.",
  );

  age(&scratch, 700).await;

  for _ in 0..10 {
    tokio::time::sleep(Duration::from_millis(20)).await;

    if agents::room_members(&receiver, ROOM, Asked::Wake).await.unwrap().is_none() {
      break;
    }
  }

  assert_eq!(
    agents::room_members(&receiver, ROOM, Asked::Wake).await.unwrap(),
    None,
    "the refusal the road means takes its own list away"
  );

  // The road falls over beside its refusal: its next ask says only that it cannot answer right now.
  chat.denying_members(503, bmo_chat_client::ErrorCode::NotReady, "The road is already reading runs.");

  // Past the span the refusal is kept for, a reading asks again, and that passing answer comes back.
  tokio::time::sleep(Duration::from_millis(150)).await;
  let asked = chat.members_asked.lock().unwrap().len();

  for _ in 0..10 {
    tokio::time::sleep(Duration::from_millis(20)).await;
    agents::room_members(&receiver, ROOM, Asked::Wake).await.unwrap();

    if chat.members_asked.lock().unwrap().len() > asked {
      break;
    }
  }

  tokio::time::sleep(Duration::from_millis(50)).await;

  assert_eq!(
    agents::room_members(&receiver, ROOM, Asked::Wake).await.unwrap(),
    None,
    "the passing failure takes nothing over the refusal: the room answers nobody, not what it listed before"
  );
  assert!(answerers(&front).await.is_empty(), "and it calls no supervisor in");

  // The road now answers nothing at all, as one restarting does: an ask that outlives its bound carries no words
  // of the road over the refusal either.
  chat.hush();

  tokio::time::sleep(Duration::from_millis(150)).await;
  agents::room_members(&receiver, ROOM, Asked::Wake).await.unwrap();

  // That ask runs out its bound and is kept as silence; the refusal it found standing still answers.
  tokio::time::sleep(Duration::from_millis(400)).await;

  assert_eq!(
    agents::room_members(&receiver, ROOM, Asked::Wake).await.unwrap(),
    None,
    "the refusal stands behind a later silence too, until a listing comes"
  );
}

// The same refusal behind a passing failure keeps a room never listed off its own record too, and ends where a
// listing finally comes in.
#[tokio::test]
async fn a_passing_failure_after_a_refusal_the_road_means_keeps_a_never_listed_room_off_its_record() {
  let scratch = Scratch::new().await;
  let chat = Arc::new(
    StandInChat::new(ROAD)
      .holding(&[ROOM])
      .canning(LISTS)
      .membering(ROOM, vec![member(ACCOUNT, "Person One")]),
  );
  let front = front(&scratch, chat.clone(), spans()).await;
  // The room's own record keeps the person standing there: the wake of a room never listed reads it off that
  // record, so were the passing failure to hide the refusal, this supervisor would be called in again.
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via")
         VALUES (-910, 1, 7001, 'Person One', 1000, 'Here', 'chat-a')"#,
      vec![],
    )
    .await;
  let receiver = front.receiver();

  chat.denying_members(
    403,
    bmo_chat_client::ErrorCode::Forbidden,
    "The account is no longer in this chat.",
  );

  assert_eq!(
    agents::room_members(&receiver, ROOM, Asked::Wake).await.unwrap(),
    None,
    "a room never listed whose road refuses the listing answers nobody, not the people its record names"
  );

  chat.denying_members(503, bmo_chat_client::ErrorCode::NotReady, "The road is already reading runs.");
  tokio::time::sleep(Duration::from_millis(150)).await;
  let asked = chat.members_asked.lock().unwrap().len();

  for _ in 0..10 {
    tokio::time::sleep(Duration::from_millis(20)).await;
    agents::room_members(&receiver, ROOM, Asked::Wake).await.unwrap();

    if chat.members_asked.lock().unwrap().len() > asked {
      break;
    }
  }

  tokio::time::sleep(Duration::from_millis(50)).await;

  assert_eq!(
    agents::room_members(&receiver, ROOM, Asked::Wake).await.unwrap(),
    None,
    "the refusal stands behind the passing failure, and the record answers nothing beside it"
  );
  assert!(answerers(&front).await.is_empty(), "and it calls nobody in");

  // The account is let back into the room: the listing ends the refusal, even of a room it never listed.
  chat.listing_members_again();

  for _ in 0..20 {
    tokio::time::sleep(Duration::from_millis(50)).await;

    if answerers(&front).await == vec![ACCOUNTED.to_owned()] {
      break;
    }
  }

  assert_eq!(
    answerers(&front).await,
    vec![ACCOUNTED.to_owned()],
    "a road that takes listing up again is asked again, and the room answers off its list"
  );
}

// Whose audience a round is said before, and who governs the room, are not judged off a listing past its span:
// those readings wait for the new one, while the wake and a screen go on answering off what stands kept.
#[tokio::test]
async fn an_audience_is_not_read_off_a_listing_past_its_span() {
  let both = vec![member(ACCOUNT, "Person One")];
  let scratch = Scratch::new().await;
  let chat = room_of(both.clone(), both);
  let front = front(&scratch, chat.clone(), spans()).await;
  let listed = |room: i64, asked: Asked| {
    let receiver = front.receiver();

    async move {
      agents::members_on(&receiver, ROAD, room, asked, receiver.listings().spans().first)
        .await
        .and_then(|read| read.listed())
        .map(|(members, _)| agents::numbers_of(&members))
    }
  };

  assert_eq!(listed(ROOM, Asked::Audience).await, Some(vec![ACCOUNT]));
  assert_eq!(listed(OTHER, Asked::Wake).await, Some(vec![ACCOUNT]));

  // Someone new stands in each room now; the listing the receiver holds does not know them yet.
  chat.relisting(ROOM, vec![member(9_000, "Person Two")]);
  chat.relisting(OTHER, vec![member(9_000, "Person Two")]);

  age(&scratch, 700).await;

  assert_eq!(
    listed(ROOM, Asked::Audience).await,
    Some(vec![9_000]),
    "the audience is read off the new listing, waited for within the road's own bound"
  );
  assert_eq!(
    listed(OTHER, Asked::Wake).await,
    Some(vec![ACCOUNT]),
    "the wake answers off what stands kept at once and lets the new listing come beside it"
  );
}

// A second reading of a listing the first is asking for waits on that ask, each for its own bound, rather than
// being answered without the list that comes a moment later.
#[tokio::test]
async fn a_second_reading_waits_on_the_listing_the_first_one_asked_for() {
  let scratch = Scratch::new().await;
  let chat = room_of(vec![member(ACCOUNT, "Person One")], vec![]);
  // The road takes a moment over the room, so both readings stand behind the one ask.
  chat.listing_members_after(Duration::from_millis(200));

  let given = Spans {
    ask: Duration::from_secs(2),
    wait: Duration::from_millis(800),
    first: Duration::from_millis(800),
    ..spans()
  };
  let front = front(&scratch, chat.clone(), given).await;
  let receiver = front.receiver();

  let (woke, led) = tokio::join!(
    agents::room_members(&receiver, ROOM, Asked::Wake),
    agents::room_members(&receiver, ROOM, Asked::By("the route /leaders")),
  );

  assert_eq!(
    woke.unwrap().unwrap().1,
    vec![ACCOUNT],
    "the reading that asked for the listing waited and took it"
  );
  assert_eq!(
    led.unwrap().unwrap().1,
    vec![ACCOUNT],
    "and so did the reading that joined the ask already running"
  );
  assert_eq!(*chat.members_asked.lock().unwrap(), vec![ROOM], "both readings took the one ask");
}

// A page of an account's rooms or contacts stands per the messenger account it was read through, as the sender
// that account attaches as does.
#[tokio::test]
async fn a_page_of_an_account_is_kept_per_the_account_it_is_read_through() {
  use bmo_chat_client::{ChatAccountWay, ChatMessengerAccount};
  use bmo_receiver::receiver::chain::Messengers;

  let through = |node: &str| ChatMessengerAccount {
    mode: ChatAccountWay::Node,
    handle: None,
    node: Some(node.to_owned()),
  };
  let scratch = Scratch::new().await;
  let chat = room_of(vec![], vec![]);
  let front = front(&scratch, chat.clone(), spans()).await;

  front.standing.web.setting_messenger(ACCOUNT, ROAD, Some(through("node-a")));
  front
    .receiver()
    .roads()
    .with_messengers(Arc::new(Messengers::new(front.standing.web.clone())));

  let pages = || {
    (
      chat
        .room_pages
        .lock()
        .unwrap()
        .iter()
        .filter(|page| page.account_id == Some(ACCOUNT))
        .count(),
      chat
        .contacts_asked
        .lock()
        .unwrap()
        .iter()
        .filter(|page| page.account_id == Some(ACCOUNT))
        .count(),
    )
  };

  for path in [
    format!("/providers/{ROAD}/rooms?accountId={ACCOUNT}"),
    format!("/providers/{ROAD}/contacts?accountId={ACCOUNT}"),
  ] {
    let (status, answer) = get(&front, &path).await;

    assert_eq!(status, StatusCode::OK, "{path}: {answer}");
  }

  assert_eq!(pages(), (1, 1), "each page was read once");

  for path in [
    format!("/providers/{ROAD}/rooms?accountId={ACCOUNT}"),
    format!("/providers/{ROAD}/contacts?accountId={ACCOUNT}"),
  ] {
    assert_eq!(get(&front, &path).await.0, StatusCode::OK, "{path} answers off what stands kept");
  }

  assert_eq!(pages(), (1, 1), "and the road was not asked again within the page's span");

  // The person sets another of their accounts to read through.
  front.standing.web.setting_messenger(ACCOUNT, ROAD, Some(through("node-b")));

  for path in [
    format!("/providers/{ROAD}/rooms?accountId={ACCOUNT}"),
    format!("/providers/{ROAD}/contacts?accountId={ACCOUNT}"),
  ] {
    assert_eq!(get(&front, &path).await.0, StatusCode::OK, "{path}: {path}");
  }

  assert_eq!(
    pages(),
    (2, 2),
    "the page read through another account is a page of its own: the old account's rooms and contacts are not \
     shown for the new setting"
  );
}

// A refusal the road means is the narrow answer meanwhile, and not an end to the asking: once the span its failure
// is kept for has gone by the listing is asked about again, so a service that takes it up again is listed.
#[tokio::test]
async fn a_road_that_refused_to_list_is_asked_about_again_and_the_room_answers_again() {
  let scratch = Scratch::new().await;
  let chat = room_of(vec![member(ACCOUNT, "Person One")], vec![]);
  let front = front(&scratch, chat.clone(), spans()).await;
  // The room's own record keeps the person standing there: the refusal must still keep them out of it.
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via")
         VALUES (-910, 1, 7001, 'Person One', 1000, 'Here', 'chat-a')"#,
      vec![],
    )
    .await;

  assert_eq!(
    answerers(&front).await,
    vec![ACCOUNTED.to_owned()],
    "the listing answers while the road lists"
  );

  chat.denying_members(
    403,
    bmo_chat_client::ErrorCode::Forbidden,
    "The account is no longer in this chat.",
  );

  // Past its span a reading asks again beside itself, and the ask brings the refusal back.
  age(&scratch, 700).await;

  let receiver = front.receiver();

  for _ in 0..10 {
    tokio::time::sleep(Duration::from_millis(20)).await;

    if agents::room_members(&receiver, ROOM, Asked::Wake).await.unwrap().is_none() {
      break;
    }
  }

  assert_eq!(
    agents::room_members(&receiver, ROOM, Asked::Wake).await.unwrap(),
    None,
    "the refusal answers narrow at once, whatever the road listed before it refused"
  );
  assert!(answerers(&front).await.is_empty(), "and it calls nobody in");

  // The account is let back into the room: the road lists it again, and the refusal standing in the row keeps the
  // listing from ever being asked about again no longer than its own failure is kept for.
  chat.listing_members_again();

  for _ in 0..20 {
    tokio::time::sleep(Duration::from_millis(50)).await;

    if answerers(&front).await == vec![ACCOUNTED.to_owned()] {
      break;
    }
  }

  assert_eq!(
    answerers(&front).await,
    vec![ACCOUNTED.to_owned()],
    "a road that takes listing up again is asked again, and the room answers off its list again"
  );
}

// A page of an account's rooms or contacts that nobody has read for a while is answered off what was read, and
// read again beside it: the bound that closes a kept listing is for a road that was asked and stayed quiet.
#[tokio::test]
async fn a_page_nobody_has_read_for_a_while_answers_off_what_was_read() {
  let scratch = Scratch::new().await;
  let chat = room_of(vec![], vec![]);
  let given = Spans {
    pages: Duration::from_millis(200),
    stale: Duration::from_millis(400),
    ..spans()
  };
  let front = front(&scratch, chat.clone(), given).await;
  let pages = [format!("/providers/{ROAD}/rooms"), format!("/providers/{ROAD}/contacts")];

  for path in &pages {
    let (status, answer) = get(&front, path).await;

    assert_eq!(status, StatusCode::OK, "{path}: {answer}");
  }

  // Longer than the bound a quiet road's listing is kept for, with no reading of the page in between.
  age(&scratch, 500).await;

  for path in &pages {
    let began = Instant::now();
    let (status, answer) = get(&front, path).await;

    assert_eq!(status, StatusCode::OK, "{path} was not answered off what was read: {answer}");
    assert!(answer["listedAt"].as_i64().is_some(), "{path}: {answer}");
    assert!(began.elapsed() < QUICK, "{path} waited {:?} on a road that answers it", began.elapsed());
  }
}

// The voice and the speaker an agent's send into the room is given, as the send path gives it.
async fn spoken_as(front: &Front, agent: &str) -> (Option<ChatVoice>, Option<String>) {
  let receiver = front.receiver();
  let mut request = ChatSendRequest::new(ROOM, ChatSend::Typing { on: true });

  bmo_receiver::chat::reply::voice_of(
    &receiver,
    &Road::Service(ROAD.to_owned()),
    agent,
    ROOM,
    &mut request,
    Asked::Send,
  )
  .await
  .unwrap();

  (request.mode, request.speaker)
}

// A supervisor the wake called into a room by its account answers there in that account: the send judges itself by
// the same evidence the wake judged by, and not by a listing the road never gave.
#[tokio::test]
async fn a_send_answering_a_room_never_listed_goes_out_in_the_agents_own_account() {
  let scratch = Scratch::new().await;
  let quiet = Arc::new(StandInChat::new(ROAD).holding(&[ROOM]).canning(LISTS).listing_silent());
  let front = front(&scratch, quiet.clone(), spans()).await;
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via")
         VALUES (-910, 1, 7001, 'Person One', 1000, 'Here', 'chat-a')"#,
      vec![],
    )
    .await;

  assert_eq!(
    answerers(&front).await,
    vec![ACCOUNTED.to_owned()],
    "the wake of a room never listed reads it off its own record and calls that supervisor in"
  );
  assert_eq!(
    spoken_as(&front, ACCOUNTED).await,
    (None, Some(ACCOUNTED.to_owned())),
    "so its answer goes out in the account that stood there, named as the speaker, and not in the owner's"
  );
}

// Who answers the room, and whose standing there was not read, as the telling of a rest reads both.
async fn answering_if_read(receiver: &Receiver) -> Result<(Vec<String>, Vec<String>), NotReceived> {
  let room = receiver.roads().room_facts(ROOM).await?;
  let (answering, unread) = agents::room_designated_if_read(receiver, ROOM, room, Asked::Send).await?;

  Ok((answering.into_iter().map(|agent| agent.name).collect(), unread))
}

// A road that has not listed a room's members says nothing of who left it: to a receiver reading strictly, a
// supervisor holding an account there is unread, and one the room names answers it all the same.
#[tokio::test]
async fn a_supervisor_whose_road_lists_no_members_is_unread_to_a_strict_receiver() {
  let scratch = Scratch::new().await;
  let quiet = Arc::new(StandInChat::new(ROAD).holding(&[ROOM]).canning(LISTS).listing_silent());
  let front = front(&scratch, quiet.clone(), spans()).await;
  let receiver = front.receiver();
  let strict = receiver.strictly();
  let mut accounted = registration(ACCOUNTED, "Accounted", vec![ACCOUNTED], None);
  let name = async |supervisor: &str| {
    scratch
      .run(
        r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2)"#,
        vec![ROOM.into(), supervisor.into()],
      )
      .await;
  };

  accounted
    .row
    .insert("accounts".to_owned(), json!([{ "service": ROAD, "number": ACCOUNT.to_string() }]));
  front
    .standing
    .agency
    .registering(vec![registration(AGENT, SENDER, vec![AGENT], None), accounted]);
  receiver.forget_agents();

  assert!(answering_if_read(&strict).await.is_err(), "nobody is named and one was not read");
  assert!(agents::named_designated(&strict, ROOM, Asked::Send).await.is_err());
  assert_eq!(
    answering_if_read(&receiver).await.unwrap(),
    (vec![], vec![]),
    "read as nobody otherwise"
  );

  name(AGENT).await;
  assert_eq!(
    answering_if_read(&strict).await.unwrap(),
    (vec![AGENT.to_owned()], vec![ACCOUNTED.to_owned()])
  );

  agents::turn(scratch.db(), ROOM, ACCOUNTED, false).await.unwrap();
  assert_eq!(
    answering_if_read(&strict).await.unwrap(),
    (vec![AGENT.to_owned()], vec![]),
    "one turned off answers nothing there whoever the road lists"
  );

  agents::turn(scratch.db(), ROOM, ACCOUNTED, true).await.unwrap();
  name(ACCOUNTED).await;
  assert_eq!(
    answering_if_read(&strict).await.unwrap(),
    (vec![AGENT.to_owned(), ACCOUNTED.to_owned()], vec![]),
    "one the room names answers it"
  );
}

// The service's own account stands in every one-to-one with it and calls nobody in, so members not listed there leave
// the agent holding it no more unread than members listed would call it.
#[tokio::test]
async fn a_one_to_one_whose_members_are_not_listed_is_answered_as_ever_to_a_strict_receiver() {
  let scratch = Scratch::new().await;
  let quiet = Arc::new(
    StandInChat::new(ROAD)
      .privating(ROOM, 7_500)
      .agent_in(ROOM, ACCOUNT)
      .canning(LISTS)
      .listing_silent(),
  );
  let front = front(&scratch, quiet, spans()).await;
  let mut service_own = registration(AGENT, SENDER, vec![AGENT], None);

  service_own
    .row
    .insert("accounts".to_owned(), json!([{ "service": ROAD, "number": ACCOUNT.to_string() }]));
  front.standing.agency.registering(vec![service_own]);
  front.receiver().forget_agents();

  assert_eq!(
    answering_if_read(&front.receiver().strictly()).await.unwrap(),
    (vec![AGENT.to_owned()], vec![])
  );
}

// A refusal the road means is an answer: the supervisor stands there by no account.
#[tokio::test]
async fn a_road_that_refuses_to_list_members_leaves_nobody_unread_to_a_strict_receiver() {
  let scratch = Scratch::new().await;
  let refusing = Arc::new(StandInChat::new(ROAD).holding(&[ROOM]));
  let front = front(&scratch, refusing, spans()).await;

  assert_eq!(answering_if_read(&front.receiver().strictly()).await.unwrap(), (vec![], vec![]));
}

// The lines a receiver says are read by the same roads as everything else of it.
#[tokio::test]
async fn a_strict_receivers_own_speech_reads_strictly_too() {
  const HEARD: i64 = -915;

  let scratch = Scratch::new().await;
  let down = Arc::new(StandInChat::new(ROAD).down());
  let receiver = front(&scratch, down, spans()).await.receiver();

  scratch.message(HEARD, 1, 7_500).await;

  assert_eq!(receiver.speech().unasked_road(HEARD).await.unwrap(), Road::Record);
  assert!(receiver.strictly().speech().unasked_road(HEARD).await.is_err());
}

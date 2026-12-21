use federation::events::Kind;
use federation::ids::{EventId, UserId};
use serde_json::json;

use crate::room::{Room, ann, bob, cat, dan, gathered, owner, same_in_any_order, user};

/// Three admins, so two claims open a succession, and one member.
fn abandoned(settings: serde_json::Value) -> Room {
  let mut room = gathered(&[ann(), bob(), cat()], &[dan()]);
  room.then(&owner(), Kind::Settings, settings);
  room
}

fn claim(room: &mut Room, voter: &UserId) -> EventId {
  room.then(voter, Kind::SuccessionClaim, json!({}))
}

fn vote(room: &mut Room, voter: &UserId, candidate: &UserId) -> EventId {
  room.then(voter, Kind::SuccessionVote, json!({ "candidate": candidate }))
}

fn close(room: &mut Room, voter: &UserId) -> EventId {
  room.then(voter, Kind::SuccessionClose, json!({}))
}

fn holder(room: &Room) -> UserId {
  room.resolve().state.owner
}

#[test]
fn claims_short_of_a_majority_open_nothing() {
  let mut room = abandoned(json!({}));
  claim(&mut room, &ann());
  claim(&mut room, &ann());
  let early = vote(&mut room, &ann(), &ann());
  let shut = close(&mut room, &ann());
  let outsider = claim(&mut room, &dan());
  let came = room.resolve();
  assert!(!came.state.succession.open);
  assert!([early, shut, outsider].iter().all(|id| !came.is_valid(id)));
  assert_eq!(came.state.owner, owner());
}

#[test]
fn a_majority_ends_the_vote_early_only_where_the_owner_said_so() {
  let mut early = abandoned(json!({}));
  claim(&mut early, &ann());
  claim(&mut early, &bob());
  vote(&mut early, &ann(), &dan());
  assert_eq!(holder(&early), owner());
  vote(&mut early, &bob(), &dan());
  assert_eq!(holder(&early), dan());

  let mut late = abandoned(json!({ "vote_early_close": false }));
  claim(&mut late, &ann());
  claim(&mut late, &bob());
  vote(&mut late, &ann(), &cat());
  vote(&mut late, &bob(), &cat());
  let second = vote(&mut late, &ann(), &bob());
  assert_eq!(holder(&late), owner());
  assert!(!late.resolve().is_valid(&second));
  close(&mut late, &ann());
  let came = late.resolve();
  assert_eq!(came.state.owner, cat());
  assert!(!came.state.admins.contains(&cat()) && came.state.members.contains_key(&owner()));
}

#[test]
fn a_tie_goes_to_who_came_in_first_and_a_close_without_votes_names_nobody() {
  let mut room = abandoned(json!({ "vote_early_close": false }));
  claim(&mut room, &ann());
  claim(&mut room, &bob());
  let empty = close(&mut room, &ann());
  assert!(!room.resolve().is_valid(&empty));
  vote(&mut room, &ann(), &dan());
  vote(&mut room, &bob(), &bob());
  close(&mut room, &ann());
  assert_eq!(holder(&room), bob());
}

#[test]
fn join_order_takes_the_first_admin_or_else_the_first_member() {
  let mut room = abandoned(json!({ "succession_mode": "join_order" }));
  claim(&mut room, &bob());
  claim(&mut room, &cat());
  close(&mut room, &cat());
  assert_eq!(holder(&room), ann());

  let mut plain = gathered(&[], &[cat(), ann(), bob()]);
  plain.then(&owner(), Kind::Settings, json!({ "succession_mode": "join_order" }));
  claim(&mut plain, &ann());
  claim(&mut plain, &bob());
  close(&mut plain, &bob());
  assert_eq!(holder(&plain), cat());
}

#[test]
fn an_owner_heard_before_the_close_cancels_the_succession() {
  let mut seen = abandoned(json!({}));
  claim(&mut seen, &ann());
  claim(&mut seen, &bob());
  seen.say(&owner(), "still here");
  let late = vote(&mut seen, &ann(), &ann());
  assert!(!seen.resolve().is_valid(&late));
  assert_eq!(holder(&seen), owner());

  // The owner's word crosses the closing vote without either having seen the other.
  let mut crossed = abandoned(json!({}));
  claim(&mut crossed, &ann());
  claim(&mut crossed, &bob());
  let fork = crossed.head;
  vote(&mut crossed, &ann(), &ann());
  vote(&mut crossed, &bob(), &ann());
  assert_eq!(holder(&crossed), ann());
  crossed.say_after(&[fork], &owner(), "still here");
  let came = crossed.resolve();
  assert_eq!(came.state.owner, owner());
  assert!(came.state.succession.claims.is_empty());
  same_in_any_order(&crossed, 20);
}

#[test]
fn what_is_said_after_the_close_undoes_nothing() {
  let mut room = abandoned(json!({}));
  claim(&mut room, &ann());
  claim(&mut room, &bob());
  vote(&mut room, &ann(), &ann());
  vote(&mut room, &bob(), &ann());
  room.say(&owner(), "back");
  room.say(&ann(), "mine now");
  assert_eq!(holder(&room), ann());

  // Nor once the old owner has the room again.
  let transfer = room.then(&ann(), Kind::TransferOwnership, json!({ "to": owner() }));
  room.then(&owner(), Kind::AcceptOwnership, json!({ "transfer": transfer }));
  room.say(&owner(), "mine again");
  let came = room.resolve();
  assert_eq!((came.state.owner, came.state.reign), (owner(), 2));
  same_in_any_order(&room, 20);
}

#[test]
fn a_transfer_holds_once_its_receiver_takes_it_up() {
  let mut room = gathered(&[ann()], &[dan()]);
  let transfer = room.then(&owner(), Kind::TransferOwnership, json!({ "to": dan() }));
  assert_eq!(holder(&room), owner());
  let other = room.then(&ann(), Kind::AcceptOwnership, json!({ "transfer": transfer }));
  assert!(!room.resolve().is_valid(&other));
  let fork = room.head;
  room.then(&dan(), Kind::AcceptOwnership, json!({ "transfer": transfer }));
  assert_eq!(holder(&room), dan());

  // A removal that did not see the acceptance wins over it.
  room.after(&[fork], &ann(), Kind::Kick, user(&dan()));
  let came = room.resolve();
  assert_eq!(came.state.owner, owner());
  assert!(!came.state.members.contains_key(&dan()));
}

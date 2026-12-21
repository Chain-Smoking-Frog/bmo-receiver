use federation::Error;
use federation::events::{JoinContent, Kind};
use federation::ids::UserId;
use federation::keys::KeyRotation;
use federation::permissions::Permission;
use federation::resolve::resolve;
use serde_json::json;

use crate::common::{secret, server};
use crate::room::{
  Room, ann, bob, cat, dan, gather, gathered, keys_of, owner, permissions, same_in_any_order, user,
};

/// Thirty events in branches that cross: two admins remove each other while others speak, grant and join.
fn crossed(clock: i64) -> Room {
  let mut room = Room::created(clock);
  gather(&mut room, &[ann(), bob()], &[cat()]);
  let fork = room.head;

  let mut left = fork;
  for text in ["one", "two", "three"] {
    left = room.say_after(&[left], &ann(), text);
  }
  left = room.after(&[left], &ann(), Kind::Kick, user(&bob()));
  left = room.say_after(&[left], &ann(), "after removing");
  let granted = room.after(&[left], &ann(), Kind::Grant, permissions(&cat(), &[Permission::Invite]));

  let mut right = room.say_after(&[fork], &bob(), "four");
  right = room.after(&[right], &bob(), Kind::Kick, user(&ann()));
  right = room.say_after(&[right], &bob(), "five");

  let mut side = fork;
  for text in ["six", "seven", "eight", "nine"] {
    side = room.say_after(&[side], &cat(), text);
  }
  let title = room.after(&[side], &owner(), Kind::Settings, json!({ "title": "crossed" }));
  let joined = room.join_after(&[title], &dan(), &owner(), 9);
  let spoke = room.say_after(&[joined], &dan(), "ten");

  let mut head = room.after(&[granted, right, spoke], &owner(), Kind::Message, json!({ "text": "all in" }));
  for text in ["eleven", "twelve", "thirteen", "fourteen", "fifteen"] {
    head = room.say_after(&[head], &cat(), text);
  }
  room.head = head;
  assert_eq!(room.events.len(), 30);
  room
}

#[test]
fn any_arrival_order_answers_one_room() {
  same_in_any_order(&crossed(0), 210);
}

#[test]
fn two_admins_who_remove_each_other_are_both_out() {
  let room = crossed(0);
  let came = room.resolve();
  assert!(!came.state.members.contains_key(&ann()));
  assert!(!came.state.members.contains_key(&bob()));
  assert!(came.state.admins.is_empty());
  assert_eq!(came.state.settings.title, "crossed");
  // What either said without having seen its removal is gone with it.
  let said = [
    "all in", "eight", "eleven", "fifteen", "fourteen", "nine", "seven", "six", "ten", "thirteen", "twelve",
  ];
  assert_eq!(room.texts(&came), said);
}

#[test]
fn the_senders_clocks_order_nothing() {
  let (early, late) = (crossed(0), crossed(-5_000_000));
  let (first, second) = (early.resolve(), late.resolve());
  assert_eq!(early.texts(&first), late.texts(&second));
  assert_eq!(first.state.admins, second.state.admins);
  assert_eq!(first.state.settings, second.state.settings);
  let held = |state: &federation::state::State| -> Vec<(UserId, _)> {
    state
      .members
      .iter()
      .map(|(name, member)| (name.clone(), member.grants.clone()))
      .collect()
  };
  assert_eq!(held(&first.state), held(&second.state));
}

#[test]
fn an_admin_cannot_touch_the_owner_or_give_more_than_it_holds() {
  let mut room = gathered(&[ann()], &[cat()]);
  let refused = [
    room.then(&ann(), Kind::Kick, user(&owner())),
    room.then(&ann(), Kind::Revoke, permissions(&owner(), &[Permission::Write])),
    room.then(&ann(), Kind::Grant, permissions(&cat(), &[Permission::SupervisorTools])),
    room.then(&ann(), Kind::AppointAdmin, user(&cat())),
    room.then(&cat(), Kind::Kick, user(&ann())),
    room.then(&ann(), Kind::Settings, json!({ "history_visible": false })),
  ];
  let given = room.then(&ann(), Kind::Grant, permissions(&cat(), &[Permission::Kick]));
  let came = room.resolve();
  assert!(refused.iter().all(|id| !came.is_valid(id)));
  assert!(came.is_valid(&given));
  assert!(came.state.members.contains_key(&owner()));
  assert!(came.state.settings.history_visible);
}

#[test]
fn a_removed_persons_concurrent_events_and_what_rests_on_them_are_void() {
  let mut room = gathered(&[ann(), bob()], &[cat()]);
  let fork = room.head;
  let kick = room.after(&[fork], &owner(), Kind::Kick, user(&ann()));
  let grant = room.after(&[fork], &ann(), Kind::Grant, permissions(&cat(), &[Permission::Kick]));
  let used = room.after(&[grant], &cat(), Kind::Kick, user(&bob()));
  let mut relied = room.body(&cat(), Kind::Message, json!({ "text": "on the grant" }), &[grant]);
  relied.auth = vec![grant];
  let relied = room.push(relied.sign(&keys_of(&cat())).unwrap());
  let plain = room.say_after(&[grant], &cat(), "on my own");

  let came = room.resolve();
  assert!(came.is_valid(&kick) && came.is_valid(&plain));
  assert!([grant, used, relied].iter().all(|id| !came.is_valid(id)));
  assert!(came.state.members.contains_key(&bob()));
}

#[test]
fn a_removal_reaches_what_sorts_before_it() {
  let mut room = gathered(&[ann(), bob()], &[cat(), dan()]);
  let fork = room.head;
  let grant = room.after(&[fork], &ann(), Kind::Grant, permissions(&cat(), &[Permission::Kick]));
  let dependent = room.after(&[grant], &cat(), Kind::Kick, user(&dan()));
  // A message stands after every power event that is ready, so the kick behind it sorts last.
  let held_back = room.say_after(&[fork], &owner(), "first");
  let striking = room.after(&[held_back], &bob(), Kind::Kick, user(&ann()));

  let came = room.resolve();
  let place = |id| came.order.iter().position(|other| *other == id).unwrap();
  assert!(place(dependent) < place(striking));
  assert!(!came.is_valid(&grant) && !came.is_valid(&dependent));
  assert!(came.state.members.contains_key(&dan()));
  same_in_any_order(&room, 20);
}

#[test]
fn a_revoke_takes_only_what_needed_what_it_takes() {
  let mut room = gathered(&[], &[cat()]);
  let fork = room.head;
  room.after(&[fork], &owner(), Kind::Revoke, permissions(&cat(), &[Permission::BringSupervisor]));
  let kept = room.say_after(&[fork], &cat(), "kept");
  assert!(room.resolve().is_valid(&kept));
  room.after(&[fork], &owner(), Kind::Revoke, permissions(&cat(), &[Permission::Write]));
  assert!(!room.resolve().is_valid(&kept));
}

#[test]
fn a_removed_person_speaks_again_after_coming_back_on_a_new_token() {
  let mut room = gathered(&[], &[cat()]);
  room.then(&owner(), Kind::Kick, user(&cat()));
  let outside = room.say(&cat(), "outside");
  let spent = room.join(&cat(), 1);
  let back = room.join(&cat(), 7);
  let again = room.say(&cat(), "again");
  let came = room.resolve();
  assert!(!came.is_valid(&outside) && !came.is_valid(&spent));
  assert!(came.is_valid(&back) && came.is_valid(&again));
}

#[test]
fn a_token_lets_one_join_in_and_revoking_it_takes_back_an_unseen_one() {
  let mut room = gathered(&[], &[cat()]);
  let fork = room.head;
  let first = room.join_after(&[fork], &ann(), &owner(), 9);
  let second = room.join_after(&[fork], &bob(), &owner(), 9);
  let came = room.resolve();
  assert_ne!(came.is_valid(&first), came.is_valid(&second));

  // A member who did not issue the token revokes nothing.
  room.after(
    &[fork],
    &cat(),
    Kind::RevokeInvite,
    json!({ "token_id": room.token(&owner(), 9).claims.token_id }),
  );
  assert_eq!(room.resolve().state.members.len(), 3);
  room.after(
    &[fork],
    &owner(),
    Kind::RevokeInvite,
    json!({ "token_id": room.token(&owner(), 9).claims.token_id }),
  );
  let came = room.resolve();
  assert!(!came.is_valid(&first) && !came.is_valid(&second));
  assert_eq!(came.state.members.len(), 2);
}

#[test]
fn a_join_needs_a_member_servers_countersignature_and_a_standing_issuer() {
  let mut room = gathered(&[ann()], &[]);
  let content = JoinContent {
    keys: keys_of(&bob()).public(),
    token: Some(room.token(&owner(), 4)),
    owner: None,
  };
  let content = serde_json::to_value(content).unwrap();
  let alone = room.body(&bob(), Kind::Join, content, &[room.head]).sign(&keys_of(&bob())).unwrap();
  let mut posing = alone.clone();
  posing.countersign(server("c.example"), &keys_of(&bob())).unwrap();
  let id = room.push(alone);
  assert!(!room.resolve().is_valid(&id));
  room.events.pop();
  room.push(posing);
  assert!(!room.resolve().is_valid(&id));

  // A join on the removed admin's token, made without having seen the removal.
  let fork = room.head;
  room.after(&[fork], &owner(), Kind::Kick, user(&ann()));
  let puppet = room.join_after(&[fork], &dan(), &ann(), 5);
  assert!(!room.resolve().is_valid(&puppet));
}

#[test]
fn a_supervisor_comes_on_its_persons_word_and_leaves_with_it() {
  let mut room = gathered(&[], &[cat()]);
  let helper = UserId::supervisor("helper", cat().server().clone()).unwrap();
  let content = JoinContent {
    keys: keys_of(&cat()).public(),
    token: None,
    owner: Some(cat()),
  };
  let content = serde_json::to_value(content).unwrap();
  let mut join = room.body(&helper, Kind::Join, content, &[room.head]).sign(&keys_of(&cat())).unwrap();
  join.countersign(cat().server().clone(), &keys_of(&cat())).unwrap();
  room.head = room.push(join);
  let spoke = room.say(&helper, "at your service");
  let came = room.resolve();
  assert!(came.is_valid(&spoke));
  assert_eq!(came.state.permissions(&helper), [Permission::Read, Permission::Write].into());

  room.then(&cat(), Kind::Leave, json!({}));
  assert_eq!(room.resolve().state.members.len(), 1);
}

#[test]
fn a_redacted_message_is_not_listed() {
  let mut room = gathered(&[], &[cat(), dan()]);
  let said = room.say(&cat(), "take this back");
  let other = room.then(&dan(), Kind::Redact, json!({ "event": said }));
  assert_eq!(room.resolve().messages, [said]);
  let own = room.then(&cat(), Kind::Redact, json!({ "event": said }));
  let came = room.resolve();
  assert!(!came.is_valid(&other) && came.is_valid(&own));
  assert!(came.messages.is_empty());
}

#[test]
fn a_changed_key_signs_what_follows_the_change() {
  let mut room = gathered(&[], &[cat()]);
  let next = secret(99);
  let rotation = KeyRotation::signed(cat().server(), &keys_of(&cat()), next.public()).unwrap();
  room.then(&cat(), Kind::ServerKey, serde_json::to_value(rotation).unwrap());
  let old = room.say_after(&[room.head], &cat(), "old key");
  let new = room
    .body(&cat(), Kind::Message, json!({ "text": "new key" }), &[room.head])
    .sign(&next)
    .unwrap();
  let new = room.push(new);
  let came = room.resolve();
  assert!(!came.is_valid(&old) && came.is_valid(&new));
}

#[test]
fn an_event_without_its_ancestors_waits_and_a_room_needs_its_create() {
  let mut room = gathered(&[], &[cat()]);
  let missing = room.say(&cat(), "not arrived");
  let waiting = room.say(&cat(), "waits");
  room.events.remove(room.events.len() - 2);
  let came = room.resolve();
  assert!(!came.order.contains(&missing) && !came.order.contains(&waiting));
  assert_eq!(resolve(room.id, &room.events[1..]).err(), Some(Error::Room));
}

#[test]
fn a_server_keeps_what_was_truly_signed_though_it_does_not_count() {
  let mut room = gathered(&[], &[cat()]);
  room.then(&owner(), Kind::Kick, user(&cat()));
  let outside = room.say(&cat(), "after removal");
  let forged = room.body(&cat(), Kind::Message, json!({ "text": "forged" }), &[room.head]);
  let forged = room.push(forged.sign(&secret(77)).unwrap());
  let on_forged = room.say_after(&[forged], &owner(), "built on a forgery");
  let came = room.resolve();
  assert!(!came.is_valid(&outside) && came.is_authentic(&outside));
  assert!(!came.is_authentic(&forged) && !came.is_authentic(&on_forged));
}

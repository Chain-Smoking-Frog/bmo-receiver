use federation::Error;
use federation::events::{Event, JoinContent, Kind};
use federation::ids::RoomId;
use federation::permissions::INVITED;
use federation::tokens::{
  InviteClaims, InviteCode, InviteToken, Request, RequestSignature, TokenId, accept,
};
use serde_json::json;

use crate::common::{NOW, body, person, secret, server};

const ROOM: RoomId = RoomId([3; 32]);

fn token() -> InviteToken {
  let claims = InviteClaims {
    token_id: TokenId([5; 16]),
    room: ROOM,
    issuer: person(1, "a.example/bmo"),
    issuer_server: server("a.example/bmo"),
    grants: INVITED.into(),
    expires_at: NOW + 10,
  };
  InviteToken::signed(claims, &secret(1)).unwrap()
}

fn join(room: RoomId) -> Event {
  let content = JoinContent {
    keys: secret(2).public(),
    token: Some(token()),
    owner: None,
  };
  let content = serde_json::to_value(content).unwrap();
  body(Kind::Join, Some(room), person(4, "b.example"), content).sign(&secret(2)).unwrap()
}

#[test]
fn a_code_reads_back_and_lists_at_most_three_servers() {
  let mut code = InviteCode {
    room: ROOM,
    token: token(),
    servers: vec![server("a.example/bmo")],
  };
  let written = code.encode().unwrap();
  assert_eq!(InviteCode::decode(&format!(" {written}\n")), Ok(code.clone()));
  assert!(InviteCode::decode("not a code").is_err());

  code.servers = vec![server("a.example"); 4];
  assert!(code.encode().is_err());
  code.servers = Vec::new();
  assert!(code.encode().is_err());
  code.servers = vec![server("a.example")];
  code.room = RoomId([4; 32]);
  assert!(code.encode().is_err());
}

#[test]
fn a_live_invite_is_countersigned_and_an_expired_or_forged_one_is_not() {
  let issuer = secret(1).public().signing;
  let origin = secret(2).public().signing;
  let me = server("c.example");
  let mine = secret(3);

  let mut taken = join(ROOM);
  accept(&mut taken, &origin, &issuer, NOW, me.clone(), &mine).unwrap();
  assert_eq!(taken.verify_acceptance(&mine.public().signing), Ok(()));

  let mut late = join(ROOM);
  assert_eq!(accept(&mut late, &origin, &issuer, NOW + 10, me.clone(), &mine), Err(Error::Expired));
  assert_eq!(late.accepted_by, None);
  let mut forged = join(ROOM);
  let other = secret(7).public().signing;
  assert_eq!(accept(&mut forged, &origin, &other, NOW, me.clone(), &mine), Err(Error::Signature));
  let mut elsewhere = join(RoomId([4; 32]));
  assert_eq!(accept(&mut elsewhere, &origin, &issuer, NOW, me.clone(), &mine), Err(Error::Room));
  let mut posing = join(ROOM);
  assert_eq!(accept(&mut posing, &other, &issuer, NOW, me.clone(), &mine), Err(Error::Key));
  let mut widened = token();
  widened.claims.expires_at += 1;
  assert_eq!(widened.verify(&issuer), Err(Error::Signature));
}

#[test]
fn a_request_is_taken_only_by_the_server_it_was_signed_for() {
  let content = json!({ "events": [] });
  let request = Request {
    method: "PUT",
    path: "/federation/v1/events",
    content: Some(&content),
  };
  let (origin, me) = (server("a.example:8443/bmo"), server("b.example/bmo"));
  let sender = secret(1);
  let key = sender.public().signing;
  let header = RequestSignature::signed(request, origin, me.clone(), &sender).unwrap().header();
  assert!(header.starts_with("BMO-Federation origin=a.example:8443/bmo,destination=b.example/bmo,key="));

  let read = RequestSignature::parse(&header).unwrap();
  assert_eq!(read.verify(request, &me, &key), Ok(()));
  assert_eq!(read.verify(request, &server("c.example"), &key), Err(Error::Server));
  assert_eq!(read.verify(request, &me, &secret(2).public().signing), Err(Error::Key));
  let other = json!({ "events": [1] });
  for altered in [
    Request {
      method: "POST",
      ..request
    },
    Request {
      path: "/federation/v1/media/x",
      ..request
    },
    Request {
      content: Some(&other),
      ..request
    },
    Request {
      content: None,
      ..request
    },
  ] {
    assert_eq!(read.verify(altered, &me, &key), Err(Error::Signature));
  }
  assert!(RequestSignature::parse(&format!("{header},more=1")).is_err());
  assert!(RequestSignature::parse("Bearer token").is_err());
}

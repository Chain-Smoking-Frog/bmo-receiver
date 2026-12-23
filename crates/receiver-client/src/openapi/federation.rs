//! The routes between federated deployments.

use super::*;

pub(super) fn add(document: &mut Document) {
  add!(
    document,
    "GET",
    "/federation/v1/server",
    "federationServer",
    "Federation",
    "This server's key document, for another server of a federated room.",
    vec![],
    None,
    vec![(200, json_answer::<Value>(&mut document.generator))],
    vec!["federation-off", "failed"]
  );
  add!(
    document,
    "PUT",
    "/federation/v1/events",
    "federationEvents",
    "Federation",
    "Events of federated rooms another server sends, signed by its key.",
    vec![],
    Some(document.generator.subschema_for::<Value>()),
    vec![(200, json_answer::<Value>(&mut document.generator))],
    vec![
      "federation-off",
      "federation-unsigned",
      "federation-rate",
      "bad-request",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    document,
    "POST",
    "/federation/v1/rooms/{room}/missing",
    "federationMissing",
    "Federation",
    "The events of a room not among or before those another server has.",
    vec![name_parameter("room")],
    Some(document.generator.subschema_for::<Value>()),
    vec![(200, json_answer::<Value>(&mut document.generator))],
    vec![
      "federation-off",
      "federation-unsigned",
      "federation-rate",
      "bad-request",
      "federation-unknown",
      "federation-not-member",
      "failed"
    ]
  );
  add!(
    document,
    "POST",
    "/federation/v1/rooms/{room}/join",
    "federationJoin",
    "Federation",
    "Where a join on an invite follows, or the join taken in and the room's events.",
    vec![name_parameter("room")],
    Some(document.generator.subschema_for::<Value>()),
    vec![(200, json_answer::<Value>(&mut document.generator))],
    vec![
      "federation-off",
      "federation-unsigned",
      "federation-rate",
      "bad-request",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    document,
    "GET",
    "/federation/v1/media/{hash}",
    "federationMedia",
    "Federation",
    "An encrypted file of a room the asking server is in.",
    vec![name_parameter("hash")],
    None,
    vec![(200, bytes_answer())],
    vec![
      "federation-off",
      "federation-unsigned",
      "federation-rate",
      "federation-unknown",
      "failed"
    ]
  );
  add!(
    document,
    "POST",
    "/federation/rooms",
    "makeFederatedRoom",
    "Federation",
    "A room shared with other servers made, the account its owner.",
    vec![],
    Some(document.generator.subschema_for::<Value>()),
    vec![(201, json_answer::<Value>(&mut document.generator))],
    vec!["unauthorized", "forbidden", "bad-request", "federation-off", "failed"]
  );
  add!(
    document,
    "POST",
    "/federation/joins",
    "joinFederatedRoom",
    "Federation",
    "An account brought into the room an invite code names.",
    vec![],
    Some(document.generator.subschema_for::<Value>()),
    vec![(201, json_answer::<Value>(&mut document.generator))],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "federation-off",
      "federation-unreached",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/federation/invites",
    "inviteToFederatedRoom",
    "Federation",
    "An invite code for a federated room, by an account that may invite.",
    vec![path_parameter("roomId")],
    Some(document.generator.subschema_for::<Value>()),
    vec![(201, json_answer::<Value>(&mut document.generator))],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "federation-off",
      "private-room",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/federation",
    "getFederatedRoom",
    "Federation",
    "A federated room's owner, admins, members, settings and succession.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<Value>(&mut document.generator))],
    vec!["unauthorized", "forbidden", "federation-unknown", "failed"]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/federation/settings",
    "setFederatedSettings",
    "Federation",
    "A federated room's settings changed.",
    vec![path_parameter("roomId")],
    Some(document.generator.subschema_for::<Value>()),
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "private-room",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/federation/admins/{user}",
    "appointFederatedAdmin",
    "Federation",
    "A member appointed an admin by the owner.",
    vec![path_parameter("roomId"), name_parameter("user")],
    Some(document.generator.subschema_for::<Value>()),
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "private-room",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    document,
    "DELETE",
    "/rooms/{roomId}/federation/admins/{user}",
    "dismissFederatedAdmin",
    "Federation",
    "An admin dismissed by the owner.",
    vec![path_parameter("roomId"), name_parameter("user")],
    None,
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "private-room",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/federation/grants/{user}",
    "setFederatedGrants",
    "Federation",
    "The permissions a member holds from now on.",
    vec![path_parameter("roomId"), name_parameter("user")],
    Some(document.generator.subschema_for::<Value>()),
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "private-room",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/federation/kicks",
    "kickFederatedMember",
    "Federation",
    "A member put out of a federated room.",
    vec![path_parameter("roomId")],
    Some(document.generator.subschema_for::<Value>()),
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "private-room",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/federation/leave",
    "leaveFederatedRoom",
    "Federation",
    "An account's own leaving.",
    vec![path_parameter("roomId")],
    Some(document.generator.subschema_for::<Value>()),
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "private-room",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    document,
    "DELETE",
    "/rooms/{roomId}/federation/invites/{tokenId}",
    "revokeFederatedInvite",
    "Federation",
    "An invite code taken back.",
    vec![path_parameter("roomId"), name_parameter("tokenId")],
    None,
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "private-room",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/federation/ownership",
    "transferFederatedRoom",
    "Federation",
    "The ownership offered to a member.",
    vec![path_parameter("roomId")],
    Some(document.generator.subschema_for::<Value>()),
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "private-room",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/federation/ownership/accept",
    "acceptFederatedRoom",
    "Federation",
    "The offered ownership taken up.",
    vec![path_parameter("roomId")],
    Some(document.generator.subschema_for::<Value>()),
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "private-room",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/federation/votes",
    "voteFederatedOwner",
    "Federation",
    "A voter's candidate in an open succession.",
    vec![path_parameter("roomId")],
    Some(document.generator.subschema_for::<Value>()),
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "private-room",
      "federation-unknown",
      "federation-denied",
      "failed"
    ]
  );
}

//! The routes of rooms, their people and their rounds.

use super::*;

pub(super) fn add(document: &mut Document) {
  add!(
    document,
    "GET",
    "/owner",
    "owner",
    "Rooms",
    "The owner as a sender: the number every road knows him by.",
    vec![],
    None,
    vec![(200, json_answer::<Owner>(&mut document.generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "GET",
    "/accounts/{account}/private-room",
    "privateRoom",
    "Rooms",
    "An account's private room, found the same way for everyone.",
    vec![path_parameter("account")],
    None,
    vec![(200, json_answer::<PrivateRoom>(&mut document.generator))],
    vec!["unauthorized", "private-room-missing", "upstream-failed", "failed"]
  );
  add!(
    document,
    "GET",
    "/senders/{sender}/private-room",
    "senderPrivateRoom",
    "Rooms",
    "A sender's private room: the private room of the account the sender is linked to.",
    vec![path_parameter("sender")],
    None,
    vec![(200, json_answer::<PrivateRoom>(&mut document.generator))],
    vec!["unauthorized", "private-room-missing", "upstream-failed", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms",
    "rooms",
    "Rooms",
    "Every room the record shows, the pinned ones first.",
    vec![],
    None,
    vec![(200, json_answer::<Page<Room>>(&mut document.generator))],
    vec!["unauthorized", "upstream-failed", "failed"]
  );
  add!(
    document,
    "POST",
    "/rooms",
    "addRoom",
    "Rooms",
    "A room added on a chat service, one of its account's rooms or the room a conversation it starts comes to, kept with its title and its providers set to that service and the record. The account named as Owner-Key is its adder, written its owner in the relation store; an addition on a chat service naming none is refused bad-request.",
    vec![],
    Some(document.generator.subschema_for::<RoomAddition>()),
    vec![(201, json_answer::<Room>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "conflict", "upstream-failed", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}",
    "room",
    "Rooms",
    "One room.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<Room>(&mut document.generator))],
    vec!["unauthorized", "not-found", "upstream-failed", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/registration",
    "roomRegistration",
    "Rooms",
    "What the receiver holds of a room's registration, read by the administrator in a room he governs: whether it was added, its providers, its answerers, and whether it is read-only and by which chat services.",
    vec![path_parameter("roomId"), parameter("by", "string", true)],
    None,
    vec![(200, json_answer::<RoomRegistration>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-administrator",
      "not-room-leader",
      "not-found",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/leaders",
    "roomLeaders",
    "Rooms",
    "Who leads a room: the accounts that own a supervisor answering it and the units one is filed under.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<RoomLeaders>(&mut document.generator))],
    vec!["unauthorized", "upstream-failed", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/archive",
    "roomArchive",
    "Rooms",
    "Whether a room is archived and locked, when and by whom.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<RoomArchive>(&mut document.generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/archive",
    "changeRoomArchive",
    "Rooms",
    "A room archived and locked, or opened again, by an account that governs it: its leader, a head of a unit that leads it, or the administrator in a room no account or unit leads.",
    vec![
      path_parameter("roomId"),
      parameter("by", "string", true),
      parameter("account", "integer", false)
    ],
    Some(document.generator.subschema_for::<ChangeRoomArchive>()),
    vec![(200, json_answer::<RoomArchive>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-room-leader",
      "not-found",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/title",
    "roomTitle",
    "Rooms",
    "A room's name.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<RoomTitle>(&mut document.generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/title",
    "changeRoomTitle",
    "Rooms",
    "A room on the record alone retitled; a room a chat service carries keeps its service's title.",
    vec![path_parameter("roomId")],
    Some(document.generator.subschema_for::<ChangeRoomTitle>()),
    vec![(200, json_answer::<RoomTitle>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "private-room",
      "titled-by-service",
      "failed"
    ]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/answerers",
    "roomAnswerers",
    "Rooms",
    "The default answerer, the voice and every agent answering a room.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<Answerers>(&mut document.generator))],
    vec!["unauthorized", "upstream-failed", "failed"]
  );
  add!(
    document,
    "GET",
    "/answerers",
    "answerers",
    "Rooms",
    "Every room with its agents answering it, or one room's where named.",
    vec![parameter("room", "integer", false)],
    None,
    vec![(200, json_answer::<Page<RoomAnswerers>>(&mut document.generator))],
    vec!["unauthorized", "upstream-failed", "failed"]
  );
  add!(
    document,
    "GET",
    "/avatars",
    "avatars",
    "Rooms",
    "The profile pictures kept, oldest taken first.",
    vec![parameter("after", "integer", false), parameter("limit", "integer", false)],
    None,
    vec![(200, json_answer::<Avatars>(&mut document.generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/avatar",
    "roomAvatar",
    "Rooms",
    "The bytes of a room's kept profile picture.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, bytes_answer())],
    vec!["unauthorized", "not-found"]
  );
  add!(
    document,
    "GET",
    "/people/{personId}/avatar",
    "personAvatar",
    "Rooms",
    "The bytes of a person's kept profile picture.",
    vec![path_parameter("personId")],
    None,
    vec![(200, bytes_answer())],
    vec!["unauthorized", "not-found"]
  );
  add!(
    document,
    "PUT",
    "/avatars/{kind}/{subject}",
    "setAvatar",
    "Rooms",
    "A picture set from the console on a room, a person or an agent, as a form with one picture, by one who governs the subject.",
    vec![
      name_parameter("kind"),
      name_parameter("subject"),
      parameter("account", "integer", false)
    ],
    Some(document.generator.subschema_for::<Value>()),
    vec![(200, json_answer::<Value>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "picture-forbidden",
      "unknown-kind",
      "no-picture-given",
      "not-a-picture",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "DELETE",
    "/avatars/{kind}/{subject}",
    "unsetAvatar",
    "Rooms",
    "A picture set from the console let go by one who governs the subject, so the one its chat service handed over stands.",
    vec![
      name_parameter("kind"),
      name_parameter("subject"),
      parameter("account", "integer", false)
    ],
    None,
    vec![(200, json_answer::<Value>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "picture-forbidden",
      "unknown-kind",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/pictures",
    "pictures",
    "Rooms",
    "A room's pictures, walked from a picture the reader holds.",
    vec![
      path_parameter("roomId"),
      parameter("at", "integer", false),
      parameter("before", "integer", false),
      parameter("after", "integer", false),
      parameter("limit", "integer", false)
    ],
    None,
    vec![(200, json_answer::<Pictures>(&mut document.generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/figures",
    "figures",
    "Rooms",
    "A room's figures, by hour and agent.",
    vec![path_parameter("roomId"), parameter("zone", "string", false)],
    None,
    vec![(200, json_answer::<Figures>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/window",
    "window",
    "Rooms",
    "How long the default answerer's window in a room has left.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<Window>(&mut document.generator))],
    vec!["unauthorized", "upstream-failed", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/situation",
    "situation",
    "Rooms",
    "A room's situation note as it stands, with when it last changed.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<RoomSituation>(&mut document.generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "GET",
    "/providers",
    "providers",
    "Rooms",
    "Every chat provider a room may be on.",
    vec![],
    None,
    vec![(200, json_answer::<Page<Provider>>(&mut document.generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "GET",
    "/providers/{key}/rooms",
    "accountRooms",
    "Rooms",
    "The rooms a provider's account is in, or those of the messenger account the person `accountId` names set on it, off its own listing, each with whether the receiver holds it and whether it added it.",
    vec![
      name_parameter("key"),
      parameter("after", "integer", false),
      parameter("limit", "integer", false),
      parameter("accountId", "integer", false)
    ],
    None,
    vec![(200, json_answer::<ListedPage<AccountRoom>>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "conflict",
      "upstream-failed",
      "not-ready",
      "failed"
    ]
  );
  add!(
    document,
    "GET",
    "/providers/{key}/keeping",
    "serviceKeeping",
    "Rooms",
    "Whether a chat service's rooms that stand on no list are kept, or, where `account` names a person, the rooms their messenger account reads there.",
    vec![name_parameter("key"), parameter("account", "integer", false)],
    None,
    vec![(200, json_answer::<ServiceKeeping>(&mut document.generator))],
    vec!["unauthorized", "not-found", "failed"]
  );
  add!(
    document,
    "PUT",
    "/providers/{key}/keeping",
    "setServiceKeeping",
    "Rooms",
    "Sets whether a chat service's rooms that stand on no list are kept, or, where `account` names a person, their own choice for the rooms their messenger account reads there.",
    vec![name_parameter("key"), parameter("account", "integer", false)],
    Some(document.generator.subschema_for::<ServiceKeeping>()),
    vec![(200, json_answer::<ServiceKeeping>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "failed"]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/keeping",
    "setRoomKeeping",
    "Rooms",
    "Sets one room's keeping choice over its readers' and its service's, or takes it away with null.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(document.generator.subschema_for::<RoomKeeping>()),
    vec![(200, json_answer::<RoomKeeping>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "private-room", "failed"]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/own-program",
    "setOwnProgram",
    "Rooms",
    "Sets whether a room keeps a program of its own: every supervisor's rounds there go on a lane and a session of the room's own from its next round.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(document.generator.subschema_for::<OwnProgram>()),
    vec![(200, json_answer::<OwnProgram>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "private-room", "failed"]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/listed",
    "setListed",
    "Rooms",
    "Sets whether a room stands on the console's room list: a room left off it belongs to another unit's screen.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(document.generator.subschema_for::<Listed>()),
    vec![(200, json_answer::<Listed>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "private-room", "failed"]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/holder",
    "setHolder",
    "Rooms",
    "Sets the unit that holds a room, which alone removes it from then on; a unit's own call, naming no account.",
    vec![path_parameter("roomId")],
    Some(document.generator.subschema_for::<Holder>()),
    vec![(200, json_answer::<Holder>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "failed"]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/avatar-mode",
    "setAvatarMode",
    "Rooms",
    "Sets a room's avatar switch, whether an agent's words may go out in a person's own messenger account there, by an account that governs it.",
    vec![
      path_parameter("roomId"),
      parameter("by", "string", true),
      parameter("account", "integer", false)
    ],
    Some(document.generator.subschema_for::<AvatarMode>()),
    vec![(200, json_answer::<AvatarMode>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-room-leader", "not-found", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/program-room",
    "programRoom",
    "Rooms",
    "The room a room is linked to, and whether its program serves several rooms.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<ProgramRoom>(&mut document.generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/program-room",
    "linkProgramRoom",
    "Rooms",
    "Links a room to another room's program for an account that governs it, under the key of a unit that holds the relation on links.",
    vec![path_parameter("roomId")],
    Some(document.generator.subschema_for::<ProgramRoomLink>()),
    vec![(200, json_answer::<ProgramRoom>(&mut document.generator))],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "private-room",
      "not-found",
      "not-room-leader",
      "same-room",
      "room-held",
      "linked-room-archived",
      "room-linked",
      "program-room-linked",
      "failed"
    ]
  );
  add!(
    document,
    "DELETE",
    "/rooms/{roomId}/program-room",
    "unlinkProgramRoom",
    "Rooms",
    "Takes a room's link away, as an account that governs the room, or naming the room it is linked to.",
    vec![
      path_parameter("roomId"),
      parameter("by", "integer", false),
      parameter("programRoom", "integer", false)
    ],
    None,
    vec![(200, json_answer::<ProgramRoom>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "private-room",
      "not-found",
      "not-room-leader",
      "program-room-differs",
      "failed"
    ]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/program-rooms",
    "linkedProgramRooms",
    "Rooms",
    "The rooms linked to a room's program.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<Page<LinkedProgramRoom>>(&mut document.generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "GET",
    "/program-rooms",
    "linkableProgramRooms",
    "Rooms",
    "The rooms an account may link to a program.",
    vec![parameter("by", "integer", true)],
    None,
    vec![(200, json_answer::<Page<LinkableProgramRoom>>(&mut document.generator))],
    vec!["unauthorized", "forbidden", "bad-request", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/speaking",
    "roomSpeaking",
    "Rooms",
    "Whose words the rounds carried in a room hold, or who said one message of them.",
    vec![
      path_parameter("roomId"),
      parameter("supervisor", "string", false),
      parameter("message", "integer", false)
    ],
    None,
    vec![(200, json_answer::<RoomSpeaking>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "failed"]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/brief",
    "setRoomBrief",
    "Rooms",
    "Sets a room's brief, which rides that room's rounds alone, or takes it away with null.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(document.generator.subschema_for::<RoomBrief>()),
    vec![(200, json_answer::<RoomBrief>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "private-room", "failed"]
  );
  add!(
    document,
    "GET",
    "/providers/{key}/contacts",
    "accountContacts",
    "Rooms",
    "The contacts of a provider's account, or of the account `accountId` names, off its own listing, each with its one-to-one, whether the receiver holds it and whether it added it.",
    vec![
      name_parameter("key"),
      parameter("after", "integer", false),
      parameter("limit", "integer", false),
      parameter("accountId", "integer", false)
    ],
    None,
    vec![(200, json_answer::<ListedPage<AccountContact>>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "conflict",
      "upstream-failed",
      "not-ready",
      "failed"
    ]
  );
  add!(
    document,
    "GET",
    "/providers/{key}/people",
    "findPeople",
    "Rooms",
    "The people a provider finds on its platform under `name` for the account `accountId` names, beyond its contacts, asked now and answered whole as one page, each a contact a one-to-one start takes, with whether the receiver holds that one-to-one and whether it added it; an empty page found nobody. Nothing is opened.",
    vec![
      name_parameter("key"),
      parameter("name", "string", true),
      parameter("accountId", "integer", false)
    ],
    None,
    vec![(200, json_answer::<Page<AccountContact>>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "conflict", "upstream-failed", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/providers",
    "roomProviders",
    "Rooms",
    "The chat providers a room is on, and whether its list was set.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<RoomProviders>(&mut document.generator))],
    vec!["unauthorized", "not-found", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/members",
    "roomMembers",
    "Rooms",
    "The people in a room as its own chat service lists them, each by the sender number the room's messages carry.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<RoomMembers>(&mut document.generator))],
    vec![
      "unauthorized",
      "not-found",
      "record-only-room",
      "members-unlisted",
      "members-unheld",
      "upstream-failed",
      "not-ready",
      "failed"
    ]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/providers",
    "chooseProviders",
    "Rooms",
    "A room's chat providers set whole.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(document.generator.subschema_for::<ChooseProviders>()),
    vec![(200, json_answer::<RoomProviders>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "providers-fixed",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/roads",
    "road",
    "Rooms",
    "A room's road: whom the room is private to, and whether a one-to-one.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<Road>(&mut document.generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/own-number",
    "ownNumber",
    "Rooms",
    "The sender an agent's own words stand under in a room.",
    vec![path_parameter("roomId"), parameter("agentName", "string", true)],
    None,
    vec![(200, json_answer::<OwnNumber>(&mut document.generator))],
    vec!["unauthorized", "upstream-failed", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/spoke-between",
    "spokeBetween",
    "People",
    "Whether a person spoke in a room in a span.",
    vec![
      path_parameter("roomId"),
      parameter("person", "integer", true),
      parameter("from", "integer", true),
      parameter("to", "integer", true)
    ],
    None,
    vec![(200, json_answer::<Spoke>(&mut document.generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/people",
    "roomPeople",
    "People",
    "Of those asked, the people who have stood as a sender in a room.",
    vec![path_parameter("roomId"), parameter("ids", "string", true)],
    None,
    vec![(200, json_answer::<Page<Person>>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/owner-spoke",
    "ownerSpoke",
    "People",
    "Whether the person is the owner, and whether the owner spoke in the span.",
    vec![
      path_parameter("roomId"),
      parameter("person", "integer", true),
      parameter("before", "integer", true),
      parameter("windowMs", "integer", true)
    ],
    None,
    vec![(200, json_answer::<OwnerSpoke>(&mut document.generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "GET",
    "/people",
    "people",
    "People",
    "Each person asked with the name they last went by.",
    vec![parameter("ids", "string", true)],
    None,
    vec![(200, json_answer::<Page<Person>>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/audience",
    "roomAudience",
    "Rooms",
    "Whether everyone in a room stands in the company of a supervisor's owner: its audience for that supervisor.",
    vec![path_parameter("roomId"), parameter("agent", "string", true)],
    None,
    vec![(200, json_answer::<RoomAudience>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/accounts",
    "roomAccounts",
    "Rooms",
    "A room's members by account in the console; a private room's own account alone.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<RoomAccounts>(&mut document.generator))],
    vec!["unauthorized", "not-found", "upstream-failed", "failed"]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/accounts/{account}",
    "letIn",
    "Rooms",
    "An account let into a room by another, with a line saying so; the member as it stands where it already is one.",
    vec![path_parameter("roomId"), path_parameter("account")],
    Some(document.generator.subschema_for::<LetIn>()),
    vec![(200, json_answer::<RoomAccount>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "private-room", "upstream-failed", "failed"]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/accounts",
    "letInSeveral",
    "Rooms",
    "Several accounts let into a room by another, with one line naming those it let in; a member already one stands as it is.",
    vec![path_parameter("roomId")],
    Some(document.generator.subschema_for::<LetInSeveral>()),
    vec![(200, json_answer::<LetInAccounts>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "private-room", "upstream-failed", "failed"]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/unit-accounts",
    "letInUnit",
    "Rooms",
    "An organisation unit's people who have not left, as the web unit answers them at that moment, let into a room by another, with one line naming the unit; the room keeps no link to the unit.",
    vec![path_parameter("roomId")],
    Some(document.generator.subschema_for::<LetInUnit>()),
    vec![(200, json_answer::<LetInUnitAccounts>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "private-room", "upstream-failed", "failed"]
  );
  add!(
    document,
    "DELETE",
    "/rooms/{roomId}/accounts/{account}",
    "takeOut",
    "Rooms",
    "A member taken out of a room, or leaving it where by is itself, with a line saying so.",
    vec![path_parameter("roomId"), path_parameter("account"), parameter("by", "integer", true)],
    None,
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "private-room",
      "federation-denied",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/accounts/{account}/entry",
    "roomEntry",
    "Rooms",
    "Whether the web unit's entry check lets one account let another into the room or take it out, relayed as it answers; nothing written.",
    vec![
      path_parameter("roomId"),
      path_parameter("account"),
      parameter("by", "string", true),
      json!({
        "name": "act",
        "in": "query",
        "required": true,
        "schema": { "type": "string", "enum": ["let-in", "take-out"] }
      })
    ],
    None,
    vec![(200, json_answer::<RoomEntry>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "upstream-failed", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/accounts/{account}/grants",
    "roomMemberGrants",
    "Rooms",
    "One member's rights over the room's people, and whether the asking account may write them.",
    vec![path_parameter("roomId"), path_parameter("account"), parameter("by", "string", true)],
    None,
    vec![(200, json_answer::<RoomMemberGrants>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "upstream-failed", "failed"]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/accounts/{account}/grants",
    "grantMemberRight",
    "Rooms",
    "One of a member's rights granted by a manager who governs the room, the rights as they now stand.",
    vec![path_parameter("roomId"), path_parameter("account")],
    Some(document.generator.subschema_for::<GrantMemberRight>()),
    vec![(200, json_answer::<MemberGrants>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "private-room",
      "not-room-leader",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "DELETE",
    "/rooms/{roomId}/accounts/{account}/grants",
    "revokeMemberRight",
    "Rooms",
    "One of a member's rights taken back by a manager who governs the room.",
    vec![
      path_parameter("roomId"),
      path_parameter("account"),
      parameter("by", "string", true),
      json!({
        "name": "right",
        "in": "query",
        "required": true,
        "schema": { "type": "string", "enum": ["let-in", "take-out"] }
      })
    ],
    None,
    vec![(204, empty_answer())],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "private-room",
      "not-room-leader",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/accounts/{account}/mutes",
    "roomAccountMute",
    "Rooms",
    "Whether an account the console let in is muted in the room, its words waking no agent there, and whether the asking account may write mutes there.",
    vec![path_parameter("roomId"), path_parameter("account"), parameter("by", "string", true)],
    None,
    vec![(200, json_answer::<RoomMemberMute>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "upstream-failed", "failed"]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/accounts/{account}/mutes",
    "muteRoomAccount",
    "Rooms",
    "An account the console let in muted in the room by an account that governs it, the mute as it now stands; the owner is muted nowhere.",
    vec![path_parameter("roomId"), path_parameter("account")],
    Some(document.generator.subschema_for::<MuteMember>()),
    vec![(200, json_answer::<MemberMute>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "private-room",
      "owner-not-muted",
      "not-room-leader",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "DELETE",
    "/rooms/{roomId}/accounts/{account}/mutes",
    "unmuteRoomAccount",
    "Rooms",
    "The mute of an account the console let in in the room lifted by an account that governs it, the mute as it now stands.",
    vec![path_parameter("roomId"), path_parameter("account"), parameter("by", "string", true)],
    None,
    vec![(200, json_answer::<MemberMute>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "private-room",
      "owner-not-muted",
      "not-room-leader",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/members/{person}/mutes",
    "roomPersonMute",
    "Rooms",
    "Whether a person the room's chat service lists is muted in the room, its words waking no agent there, and whether the asking account may write mutes there.",
    vec![path_parameter("roomId"), path_parameter("person"), parameter("by", "string", true)],
    None,
    vec![(200, json_answer::<RoomMemberMute>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "upstream-failed", "failed"]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/members/{person}/mutes",
    "muteRoomPerson",
    "Rooms",
    "A person the room's chat service lists muted in the room by an account that governs it, the mute as it now stands; the owner is muted nowhere.",
    vec![path_parameter("roomId"), path_parameter("person")],
    Some(document.generator.subschema_for::<MuteMember>()),
    vec![(200, json_answer::<MemberMute>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "private-room",
      "owner-not-muted",
      "not-room-leader",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "DELETE",
    "/rooms/{roomId}/members/{person}/mutes",
    "unmuteRoomPerson",
    "Rooms",
    "The mute of a person the room's chat service lists in the room lifted by an account that governs it, the mute as it now stands.",
    vec![path_parameter("roomId"), path_parameter("person"), parameter("by", "string", true)],
    None,
    vec![(200, json_answer::<MemberMute>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "private-room",
      "owner-not-muted",
      "not-room-leader",
      "upstream-failed",
      "failed"
    ]
  );
  add_optional_body!(
    document,
    "PUT",
    "/accounts/{account}/identity",
    "accountIdentity",
    "Rooms",
    "An account's record identity, made where it does not stand and the same one ever after; a name given is the one it goes by from then, as a name its words carry is.",
    vec![path_parameter("account")],
    document.generator.subschema_for::<AccountNaming>(),
    vec![(200, json_answer::<AccountIdentity>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "failed"]
  );
  add!(
    document,
    "GET",
    "/accounts/{account}/rooms",
    "accountMemberships",
    "Rooms",
    "The rooms an account is a member of in the console now, its private rooms among them.",
    vec![path_parameter("account")],
    None,
    vec![(200, json_answer::<AccountMemberships>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "upstream-failed", "failed"]
  );
  add!(
    document,
    "GET",
    "/accounts/{account}/linked-rooms",
    "accountLinkedRooms",
    "Rooms",
    "The rooms an account's linked messenger identities reach: each room a sender the web unit links to the account has a message in, and each such sender's one-to-one the receiver holds, another account's private room and a sealed room left out; with those senders.",
    vec![path_parameter("account")],
    None,
    vec![(200, json_answer::<AccountLinkedRooms>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "upstream-failed", "failed"]
  );
  add!(
    document,
    "GET",
    "/accounts/{account}/voices",
    "accountVoices",
    "Rooms",
    "The voices saved for an account: those claimed in its live talks and the print under its own number, each with its person's name, the speech it holds and when the person consented.",
    vec![path_parameter("account")],
    None,
    vec![(200, json_answer::<AccountVoices>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "upstream-failed", "failed"]
  );
  add!(
    document,
    "DELETE",
    "/accounts/{account}/voices/{key}",
    "deleteAccountVoice",
    "Rooms",
    "A saved voice of the account deleted: its print at the voice engine, its link in each agent's brain and its record.",
    vec![path_parameter("account"), name_parameter("key")],
    None,
    vec![(204, empty_answer())],
    vec!["unauthorized", "bad-request", "not-found", "upstream-failed", "failed"]
  );
  add!(
    document,
    "GET",
    "/accounts/{account}/removal",
    "accountRemoval",
    "Rooms",
    "What an account's removal would take now, by kind, every kind named; nothing written. A platform administrator's alone, under the console's token, or a key holding removals, with an Owner-Key the relation store names a platform administrator.",
    vec![path_parameter("account")],
    None,
    vec![(200, json_answer::<RemovalCounts>(&mut document.generator))],
    vec!["unauthorized", "forbidden", "bad-request", "upstream-failed", "failed"]
  );
  add!(
    document,
    "DELETE",
    "/accounts/{account}",
    "removeAccount",
    "Rooms",
    "An account removed for good: each of its private rooms removed whole, its memberships of every other room and its record identity taken; what it took, by kind. A platform administrator's alone, under the console's token, or a key holding removals, with an Owner-Key the relation store names a platform administrator.",
    vec![path_parameter("account")],
    None,
    vec![(200, json_answer::<RemovalTaken>(&mut document.generator))],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "seeded-room",
      "infrastructure",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "GET",
    "/org-units/{unit}/removal",
    "orgUnitRemoval",
    "Rooms",
    "What an organisation unit's removal would take: nothing, since the receiver keys nothing by one. A platform administrator's alone, under the console's token, or a key holding removals, with an Owner-Key the relation store names a platform administrator.",
    vec![path_parameter("unit"), parameter("company", "integer", false)],
    None,
    vec![(200, json_answer::<RemovalCounts>(&mut document.generator))],
    vec!["unauthorized", "forbidden", "bad-request", "upstream-failed"]
  );
  add!(
    document,
    "DELETE",
    "/org-units/{unit}",
    "removeOrgUnit",
    "Rooms",
    "An organisation unit's removal: nothing taken, since the receiver keys nothing by one. A platform administrator's alone, under the console's token, or a key holding removals, with an Owner-Key the relation store names a platform administrator.",
    vec![path_parameter("unit"), parameter("company", "integer", false)],
    None,
    vec![(200, json_answer::<RemovalTaken>(&mut document.generator))],
    vec!["unauthorized", "forbidden", "bad-request", "upstream-failed"]
  );
  add!(
    document,
    "PUT",
    "/accounts/{account}/presence",
    "accountPresence",
    "Rooms",
    "An account's presence as the console tells it, one source among the account's; told on the event stream in each room the account stands in, and never kept.",
    vec![path_parameter("account")],
    Some(document.generator.subschema_for::<AccountPresence>()),
    vec![(204, empty_answer())],
    vec!["unauthorized", "bad-request", "failed"]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/typing",
    "accountTyping",
    "Rooms",
    "An account writing in a room in the console, or no longer: told on the event stream and handed to the room's chat services as a typing send in the writer's own voice, never kept.",
    vec![path_parameter("roomId")],
    Some(document.generator.subschema_for::<AccountTyping>()),
    vec![(204, empty_answer())],
    vec!["unauthorized", "bad-request", "not-found", "private-room", "upstream-failed", "failed"]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/talk-reports",
    "reportLiveTalk",
    "Sends",
    "Asked work, a correction or a cancel handed from a live talk to the supervisor's working session, asked by the talk's own session in its round, its body asker, kind and content.",
    vec![path_parameter("roomId")],
    Some(document.generator.subschema_for::<Value>()),
    vec![(200, json_answer::<Value>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-talk-session", "exchange-off", "failed"]
  );
  add!(
    document,
    "PUT",
    "/room-holders/{holderName}",
    "declareHolder",
    "Rooms",
    "A unit declared a holder of rows naming a room.",
    vec![name_parameter("holderName")],
    Some(document.generator.subschema_for::<RoomHolder>()),
    vec![(204, empty_answer())],
    vec!["unauthorized", "bad-request", "failed"]
  );
  add!(
    document,
    "DELETE",
    "/rooms/{roomId}",
    "removeRoom",
    "Rooms",
    "A room's registration removed, or with dryRun what the removal would do, by the administrator in a room he governs and never in another account's private room, or with holder by the unit that holds it, naming no account.",
    vec![
      path_parameter("roomId"),
      parameter("by", "string", false),
      parameter("dryRun", "boolean", false),
      parameter("holder", "string", false)
    ],
    None,
    vec![(200, json_answer::<Value>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "private-room",
      "not-administrator",
      "not-room-leader",
      "seeded-room",
      "infrastructure",
      "held-room",
      "not-found",
      "upstream-failed",
      "not-ready",
      "failed"
    ]
  );
  add!(
    document,
    "GET",
    "/rounds/openings",
    "roundOpenings",
    "Rounds",
    "For a room and the rounds named, what each settled.",
    vec![parameter("room", "integer", true), parameter("rounds", "string", false)],
    None,
    vec![(200, json_answer::<Page<RoundOpening>>(&mut document.generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "GET",
    "/rounds/openings/{instructionId}",
    "roundOpening",
    "Rounds",
    "One quiet instruction's whole text.",
    vec![path_parameter("instructionId"), parameter("room", "integer", true)],
    None,
    vec![(200, json_answer::<OpeningText>(&mut document.generator))],
    vec!["unauthorized", "not-found", "failed"]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/supervisors",
    "setRoomSupervisors",
    "Rooms",
    "A room's whole list of supervisors; an empty list hands the room to the default answerer.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(document.generator.subschema_for::<RoomSupervisors>()),
    vec![(200, json_answer::<RoomSupervisorsSet>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "private-room", "upstream-failed", "failed"]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/supervisors",
    "addRoomSupervisor",
    "Rooms",
    "One more supervisor a room names, one the agency registers; the names it names already stay as they are.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(document.generator.subschema_for::<RoomSupervisor>()),
    vec![(200, json_answer::<RoomSupervisorsSet>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "private-room", "upstream-failed", "failed"]
  );
  add!(
    document,
    "DELETE",
    "/rooms/{roomId}/supervisors/{supervisorName}",
    "removeRoomSupervisor",
    "Rooms",
    "One supervisor a room names taken off it; the others stay as they are.",
    vec![
      path_parameter("roomId"),
      name_parameter("supervisorName"),
      parameter("account", "integer", false)
    ],
    None,
    vec![(200, json_answer::<RoomSupervisorsSet>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "private-room", "upstream-failed", "failed"]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/supervisors/{supervisorName}/answering",
    "setRoomSupervisorAnswering",
    "Rooms",
    "A supervisor standing in a room turned off there, so it answers nothing in the room, or on again.",
    vec![
      path_parameter("roomId"),
      name_parameter("supervisorName"),
      parameter("account", "integer", false)
    ],
    Some(document.generator.subschema_for::<Answering>()),
    vec![(200, json_answer::<AnsweringSet>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "private-room", "upstream-failed", "failed"]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/supervisors/{supervisorName}/own-program",
    "setRoomSupervisorOwnProgram",
    "Rooms",
    "Sets whether one supervisor keeps a program of its own in a room, over the room's choice, from its next round there.",
    vec![
      path_parameter("roomId"),
      name_parameter("supervisorName"),
      parameter("account", "integer", false)
    ],
    Some(document.generator.subschema_for::<OwnProgram>()),
    vec![(200, json_answer::<SupervisorOwnProgram>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "private-room", "upstream-failed", "failed"]
  );
  add!(
    document,
    "GET",
    "/room-moves",
    "listRoomMoves",
    "Rooms",
    "The rooms given another number, each move as it stands, in the order they were told.",
    vec![],
    None,
    vec![(200, json_answer::<Page<RoomMoved>>(&mut document.generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "GET",
    "/room-moves/{roomId}",
    "getRoomLead",
    "Rooms",
    "Where an old number leads, and where a message of it stands there; not-found where the number leads nowhere.",
    vec![path_parameter("roomId"), parameter("messageId", "integer", false)],
    None,
    vec![(200, json_answer::<RoomLead>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "failed"]
  );
  add!(
    document,
    "DELETE",
    "/room-moves/{roomId}",
    "undoRoomMove",
    "Rooms",
    "Both rooms put back as they stood before the move, by the administrator.",
    vec![path_parameter("roomId"), parameter("by", "string", true)],
    None,
    vec![(200, json_answer::<RoomMoved>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "not-found",
      "private-room",
      "not-administrator",
      "at-work",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "PUT",
    "/pinned-rooms",
    "pinRooms",
    "Rooms",
    "The pinned order set whole.",
    vec![parameter("account", "integer", false)],
    Some(document.generator.subschema_for::<PinRooms>()),
    vec![(200, json_answer::<PinnedRooms>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "private-room", "upstream-failed", "failed"]
  );
  add!(
    document,
    "POST",
    "/pinned-rooms",
    "pinRoom",
    "Rooms",
    "A room stood last in the pinned order.",
    vec![parameter("account", "integer", false)],
    Some(document.generator.subschema_for::<PinRoom>()),
    vec![(200, json_answer::<PinnedRooms>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "private-room", "upstream-failed", "failed"]
  );
  add!(
    document,
    "DELETE",
    "/pinned-rooms/{roomId}",
    "unpinRoom",
    "Rooms",
    "A room taken out of the pinned order.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    None,
    vec![(200, json_answer::<PinnedRooms>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "private-room", "upstream-failed", "failed"]
  );
}

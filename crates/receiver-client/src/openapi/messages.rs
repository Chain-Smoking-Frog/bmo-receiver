//! The routes of messages, the read marks over them and the readings of them.

use super::*;

pub(super) fn add(document: &mut Document) {
  add!(
    document,
    "GET",
    "/rooms/{roomId}/messages",
    "messages",
    "Messages",
    "A room's messages, by a cursor and a limit, those carrying a text or holding a kind, or an agent's unread or marked ones.",
    vec![
      path_parameter("roomId"),
      parameter("before", "integer", false),
      parameter("after", "integer", false),
      parameter("limit", "integer", false),
      parameter("agentName", "string", false),
      parameter("since", "integer", false),
      parameter("marked", "boolean", false),
      parameter("unread", "boolean", false),
      parameter("by", "string", false),
      parameter("q", "string", false),
      choice_parameter("holding", &["media", "file", "music", "voice", "link"])
    ],
    None,
    vec![(200, json_answer::<Page<Message>>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "not-found", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/messages/{messageId}",
    "message",
    "Messages",
    "One message.",
    vec![path_parameter("roomId"), path_parameter("messageId")],
    None,
    vec![(200, json_answer::<Message>(&mut document.generator))],
    vec!["unauthorized", "not-found", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/messages/{messageId}/metadata",
    "messageMetadata",
    "Messages",
    "What the chat service handed over beside a message.",
    vec![path_parameter("roomId"), path_parameter("messageId")],
    None,
    vec![(200, json_answer::<MessageMetadata>(&mut document.generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/messages/{messageId}/sender-is-owner",
    "senderIsOwner",
    "Messages",
    "Whether the message's sender is the owner in that room.",
    vec![path_parameter("roomId"), path_parameter("messageId")],
    None,
    vec![(200, json_answer::<SenderOwner>(&mut document.generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/messages/{messageId}/files",
    "messageFiles",
    "Messages",
    "A message's files, by their place.",
    vec![path_parameter("roomId"), path_parameter("messageId")],
    None,
    vec![(200, json_answer::<Page<FileEntry>>(&mut document.generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/messages/{messageId}/files/{place}",
    "messageFile",
    "Messages",
    "The bytes of one of a message's files.",
    vec![
      path_parameter("roomId"),
      path_parameter("messageId"),
      name_parameter("place"),
      parameter("download", "boolean", false)
    ],
    None,
    vec![(200, bytes_answer()), (206, bytes_answer())],
    vec!["unauthorized", "not-found"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/messages/{messageId}/picture",
    "messagePicture",
    "Messages",
    "The bytes of a message's picture: its first, or the one at `place`, from 0, among its pictures.",
    vec![
      path_parameter("roomId"),
      path_parameter("messageId"),
      parameter("place", "integer", false)
    ],
    None,
    vec![(200, bytes_answer())],
    vec!["unauthorized", "not-found"]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/file-fills",
    "fillFiles",
    "Messages",
    "A bounded pass over a room's placeholder rows that kept no file, asking its chat service for their files again, each row asked once.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(document.generator.subschema_for::<FileFill>()),
    vec![(200, json_answer::<FileFills>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "room-fetches-no-files",
      "room-files-filling",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/line-mends",
    "mendLines",
    "Messages",
    "A pass over the room's lines the record misfiled as an agent's: each loses its agent and takes its person's name, and a mended row that kept no file is asked of its chat service by the number its delivery there was answered under.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(document.generator.subschema_for::<LineMend>()),
    vec![(200, json_answer::<LineMends>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "private-room", "upstream-failed", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/day-start",
    "dayStart",
    "Messages",
    "The first message a person said at or after a moment.",
    vec![path_parameter("roomId"), parameter("from", "integer", true)],
    None,
    vec![(200, json_answer::<Value>(&mut document.generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/message-hits",
    "messageHits",
    "Messages",
    "Every message of the whole room carrying the phrase `q`, oldest first, by number; none for a blank phrase.",
    vec![path_parameter("roomId"), parameter("q", "string", false)],
    None,
    vec![(200, json_answer::<MessageHits>(&mut document.generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/read-marks",
    "readMarks",
    "Read marks",
    "How many of a room's messages an agent has marked.",
    vec![path_parameter("roomId"), parameter("agentName", "string", true)],
    None,
    vec![(200, json_answer::<ReadMarkCount>(&mut document.generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/read-marks",
    "keepMarks",
    "Read marks",
    "The room's messages marked as read into an agent's book.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(document.generator.subschema_for::<KeepMarks>()),
    vec![(204, empty_answer())],
    vec!["unauthorized", "bad-request", "private-room", "upstream-failed", "failed"]
  );
  add!(
    document,
    "DELETE",
    "/rooms/{roomId}/read-marks",
    "forgetMarks",
    "Read marks",
    "Every mark of an agent's book let go, off one room.",
    vec![
      path_parameter("roomId"),
      parameter("agentName", "string", true),
      parameter("account", "integer", false)
    ],
    None,
    vec![(200, json_answer::<Forgotten>(&mut document.generator))],
    vec!["unauthorized", "private-room", "upstream-failed", "failed"]
  );
  add!(
    document,
    "POST",
    "/read-mark-counts",
    "readMarkCounts",
    "Read marks",
    "Every room holding messages past an agent's marks, each with how many.",
    vec![],
    Some(document.generator.subschema_for::<ReadMarkCounts>()),
    vec![(200, json_answer::<Page<RoomReadCount>>(&mut document.generator))],
    vec!["unauthorized", "bad-request", "failed"]
  );
  add!(
    document,
    "POST",
    "/promise-readings",
    "promiseReading",
    "Readings",
    "Whether a text waits for something to happen first.",
    vec![],
    Some(document.generator.subschema_for::<PromiseAsk>()),
    vec![(200, json_answer::<PromiseReading>(&mut document.generator))],
    vec!["unauthorized", "bad-request"]
  );
  add!(
    document,
    "GET",
    "/rooms/{roomId}/pins",
    "pins",
    "Messages",
    "A room's pinned messages, newest pin first.",
    vec![path_parameter("roomId")],
    None,
    vec![(200, json_answer::<Pins>(&mut document.generator))],
    vec!["unauthorized", "failed"]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/messages/{messageId}/reactions/mine",
    "reactAsMe",
    "Messages",
    "The signed-in person's reaction put on a message.",
    vec![
      path_parameter("roomId"),
      path_parameter("messageId"),
      parameter("account", "integer", false)
    ],
    Some(document.generator.subschema_for::<Reacting>()),
    vec![(200, json_answer::<Message>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "no-caller",
      "message-unknown",
      "message-deleted",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "DELETE",
    "/rooms/{roomId}/messages/{messageId}/reactions/mine",
    "unreactAsMe",
    "Messages",
    "The signed-in person's reaction taken off a message.",
    vec![
      path_parameter("roomId"),
      path_parameter("messageId"),
      parameter("account", "integer", false)
    ],
    None,
    vec![(200, json_answer::<Message>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "no-caller",
      "message-unknown",
      "message-deleted",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/messages/{messageId}/pin",
    "pinAsMe",
    "Messages",
    "A message pinned or unpinned by the signed-in person.",
    vec![
      path_parameter("roomId"),
      path_parameter("messageId"),
      parameter("account", "integer", false)
    ],
    Some(document.generator.subschema_for::<Pinning>()),
    vec![(200, json_answer::<Message>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "no-caller",
      "message-unknown",
      "message-deleted",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "PATCH",
    "/rooms/{roomId}/messages/{messageId}",
    "editAsMe",
    "Messages",
    "The signed-in person's own message edited.",
    vec![
      path_parameter("roomId"),
      path_parameter("messageId"),
      parameter("account", "integer", false)
    ],
    Some(document.generator.subschema_for::<Editing>()),
    vec![(200, json_answer::<Message>(&mut document.generator))],
    vec![
      "unauthorized",
      "forbidden",
      "bad-request",
      "no-caller",
      "message-unknown",
      "message-deleted",
      "message-forbidden",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "PUT",
    "/rooms/{roomId}/messages/{messageId}/speaker",
    "changeSpeaker",
    "Messages",
    "A line under an agent's own number in the room filed as that agent's, on the record alone.",
    vec![path_parameter("roomId"), path_parameter("messageId")],
    Some(document.generator.subschema_for::<ChangeSpeaker>()),
    vec![(200, json_answer::<Message>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "message-unknown",
      "message-not-agents",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "DELETE",
    "/rooms/{roomId}/messages/{messageId}",
    "deleteAsMe",
    "Messages",
    "The signed-in person's own message deleted, or any by one who governs the room, never in another account's private room.",
    vec![
      path_parameter("roomId"),
      path_parameter("messageId"),
      parameter("account", "integer", false)
    ],
    None,
    vec![(200, json_answer::<Message>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "no-caller",
      "message-unknown",
      "message-deleted",
      "message-forbidden",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/messages/{messageId}/resends",
    "resendAsMe",
    "Messages",
    "The signed-in person's own message sent again to each messenger its send is held for.",
    vec![
      path_parameter("roomId"),
      path_parameter("messageId"),
      parameter("account", "integer", false)
    ],
    None,
    vec![(200, json_answer::<Message>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "no-caller",
      "message-unknown",
      "message-deleted",
      "message-forbidden",
      "room-archived",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
  add!(
    document,
    "GET",
    "/stickers",
    "stickers",
    "Messages",
    "The stickers the record keeps, each by its emoji.",
    vec![],
    None,
    vec![(200, json_answer::<Stickers>(&mut document.generator))],
    vec!["unauthorized"]
  );
  add!(
    document,
    "POST",
    "/rooms/{roomId}/stickers",
    "stickerAsMe",
    "Messages",
    "A sticker of the record's set sent as the signed-in person.",
    vec![path_parameter("roomId"), parameter("account", "integer", false)],
    Some(document.generator.subschema_for::<StickerSend>()),
    vec![(201, json_answer::<Message>(&mut document.generator))],
    vec![
      "unauthorized",
      "bad-request",
      "no-caller",
      "unknown-sticker",
      "private-room",
      "upstream-failed",
      "failed"
    ]
  );
}

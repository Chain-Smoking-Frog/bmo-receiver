-- The federated rooms this server holds (`docs/federation.md`): each room's events as they arrived, what waits to
-- be sent to another server and how long that server is left alone, the key document last read from it, the keys
-- of the rooms' epochs, who of this server issued each invite and the encrypted files the server serves.

CREATE TABLE federation_rooms (
    room_id text PRIMARY KEY,
    chat_id bigint UNIQUE,
    created_at bigint NOT NULL,
    rowid bigint GENERATED ALWAYS AS IDENTITY
);

CREATE TABLE federation_events (
    room_id text NOT NULL,
    event_id text NOT NULL,
    copy text NOT NULL,
    body text NOT NULL,
    received_at bigint NOT NULL,
    rowid bigint GENERATED ALWAYS AS IDENTITY,
    PRIMARY KEY (room_id, event_id, copy)
);

CREATE TABLE federation_peers (
    server text PRIMARY KEY,
    document text,
    delay_ms bigint NOT NULL DEFAULT 0,
    retry_at bigint NOT NULL DEFAULT 0,
    rowid bigint GENERATED ALWAYS AS IDENTITY
);

CREATE TABLE federation_outbox (
    server text NOT NULL,
    room_id text NOT NULL,
    event_id text NOT NULL,
    queued_at bigint NOT NULL,
    rowid bigint GENERATED ALWAYS AS IDENTITY,
    PRIMARY KEY (server, room_id, event_id)
);

CREATE TABLE federation_epochs (
    room_id text NOT NULL,
    epoch_id text NOT NULL,
    key bytea NOT NULL,
    rowid bigint GENERATED ALWAYS AS IDENTITY,
    PRIMARY KEY (room_id, epoch_id)
);

CREATE TABLE federation_messages (
    room_id text NOT NULL,
    event_id text NOT NULL,
    chat_id bigint NOT NULL,
    message_id bigint NOT NULL,
    rowid bigint GENERATED ALWAYS AS IDENTITY,
    PRIMARY KEY (room_id, event_id)
);

CREATE TABLE federation_invites (
    room_id text NOT NULL,
    token_id text NOT NULL,
    issuer text NOT NULL,
    rowid bigint GENERATED ALWAYS AS IDENTITY,
    PRIMARY KEY (room_id, token_id)
);

CREATE TABLE federation_media (
    room_id text NOT NULL,
    hash text NOT NULL,
    created_at bigint NOT NULL,
    rowid bigint GENERATED ALWAYS AS IDENTITY,
    PRIMARY KEY (hash, room_id)
);

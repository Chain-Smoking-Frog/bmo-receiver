-- A room a unit holds, which no person removes (`docs/receiver.md`, 「Removing a room's registration」). A room with
-- no row is held by none.

CREATE TABLE held_rooms (
    chat_id bigint NOT NULL PRIMARY KEY,
    holder text NOT NULL,
    held_at bigint NOT NULL
);

-- A supervisor's own choice of a program of its own in a room, over the room's (`docs/unified-bmo.md`, 「A room
-- with a program of its own」). A supervisor with no row follows the room.

CREATE TABLE room_supervisor_programs (
    chat_id bigint NOT NULL,
    supervisor text NOT NULL,
    own boolean NOT NULL,
    set_at bigint NOT NULL,
    PRIMARY KEY (chat_id, supervisor)
);

-- A room that keeps a program of its own, its supervisors' rounds there going on a lane and a session of the room's
-- own (`docs/unified-bmo.md`, 「A room with a program of its own」), and a room's brief, what the service holding it
-- says it is for (`docs/bmo-window.md`, 「What every round carries」). A room with no row keeps neither.

CREATE TABLE room_own_programs (
    chat_id bigint NOT NULL PRIMARY KEY,
    set_at bigint NOT NULL
);

CREATE TABLE room_briefs (
    chat_id bigint NOT NULL PRIMARY KEY,
    brief text NOT NULL,
    set_at bigint NOT NULL
);

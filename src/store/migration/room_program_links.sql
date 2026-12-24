-- A room linked to another room's program (`docs/unified-bmo.md`, 「A room linked to another's program」): its
-- rounds go on that room's lane while the link is in effect, and the link's brief rides them. A room has one link.

CREATE TABLE room_program_links (
    chat_id bigint NOT NULL PRIMARY KEY,
    home_chat_id bigint NOT NULL,
    brief text,
    set_at bigint NOT NULL,
    rowid bigint GENERATED ALWAYS AS (chat_id) STORED
);

CREATE INDEX room_program_links_home ON room_program_links (home_chat_id);

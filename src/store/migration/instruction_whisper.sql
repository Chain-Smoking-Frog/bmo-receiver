-- A quiet instruction the room hears nothing of (`docs/messages.md`, 「The line grammar」): the agent handles it and says
-- nothing. It is no housekeeping, unlike an agent-only row: it still opens a round, which a session waiting on the
-- answer needs.

ALTER TABLE instructions ADD COLUMN whisper boolean DEFAULT false NOT NULL;

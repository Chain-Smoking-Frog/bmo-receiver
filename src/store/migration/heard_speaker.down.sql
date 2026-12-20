-- Every message without a recognised voice again.

ALTER TABLE messages DROP COLUMN heard_unknown;
ALTER TABLE messages DROP COLUMN heard_speaker;

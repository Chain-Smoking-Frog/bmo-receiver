-- The flag a quiet instruction the room heard nothing of was kept under, as the migration that added it made it.

ALTER TABLE instructions ADD COLUMN whisper boolean DEFAULT false NOT NULL;

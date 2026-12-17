-- The instruction row's carrying attempt, the earlier column renamed.

ALTER TABLE instructions RENAME COLUMN "turn" TO "attempts";

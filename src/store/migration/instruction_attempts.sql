-- The instruction row's carrying attempt, named off the turn it once stood for.

ALTER TABLE instructions RENAME COLUMN "turn" TO "attempts";

-- How a message said in a live talk was said (`docs/messages.md`, 「The live talk」): a JSON object of `afterMs`, `more`
-- and `cut`. A message said elsewhere carries none.

ALTER TABLE messages ADD COLUMN live text;

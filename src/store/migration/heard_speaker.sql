-- Who a live talk's voice recognised as the speaker of a voice message, shown beside it (`docs/messages.md`, 「Who
-- spoke」). `heard_speaker` is the shown name of the account whose voice it sounded like and `heard_unknown` the number
-- of an unrecognised voice within its talk. A message before these columns, and one nothing was recognised of, carries
-- neither.

ALTER TABLE messages ADD COLUMN heard_speaker text;
ALTER TABLE messages ADD COLUMN heard_unknown bigint;

-- The voice prints people claimed in live talks (`docs/messages.md`, 「Claiming a voice」): the print's key at the
-- voice engine, the account whose talk the claim was made in, the person's sender number and the agent whose brain
-- holds the link.

CREATE TABLE voice_links (
  print_key text NOT NULL,
  account bigint NOT NULL,
  sender_id bigint NOT NULL,
  agent text NOT NULL,
  created_at bigint NOT NULL,
  PRIMARY KEY (print_key, agent)
);

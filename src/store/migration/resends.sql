-- What sending a message again stands on (docs/receiver.md, 「A room's chat providers」). A message that did not go
-- is `held` for a person to send again, `waiting` to go again by itself or `sending`; `unsure` where it may have
-- gone all the same. `carried` is what was to go, as JSON, and `kept_in` the folder under the data root's
-- `resends/` that holds its files. A delivery names the part of the message it carried and what became of it.
ALTER TABLE "message_undelivered" ADD COLUMN "state" text NOT NULL DEFAULT 'held';
ALTER TABLE "message_undelivered" ADD COLUMN "unsure" boolean NOT NULL DEFAULT false;
ALTER TABLE "message_undelivered" ADD COLUMN "tries" bigint NOT NULL DEFAULT 0;
ALTER TABLE "message_undelivered" ADD COLUMN "next_at" bigint;
ALTER TABLE "message_undelivered" ADD COLUMN "account" bigint;
ALTER TABLE "message_undelivered" ADD COLUMN "carried" text;
ALTER TABLE "message_undelivered" ADD COLUMN "kept_in" text;
ALTER TABLE "room_deliveries" ADD COLUMN "place" bigint NOT NULL DEFAULT 0;
ALTER TABLE "room_deliveries" ADD COLUMN "outcome" text;

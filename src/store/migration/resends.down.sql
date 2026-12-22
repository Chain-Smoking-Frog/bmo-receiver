-- Nothing is kept to send again.

ALTER TABLE "room_deliveries" DROP COLUMN "outcome";
ALTER TABLE "room_deliveries" DROP COLUMN "place";
ALTER TABLE "message_undelivered" DROP COLUMN "kept_in";
ALTER TABLE "message_undelivered" DROP COLUMN "carried";
ALTER TABLE "message_undelivered" DROP COLUMN "account";
ALTER TABLE "message_undelivered" DROP COLUMN "next_at";
ALTER TABLE "message_undelivered" DROP COLUMN "tries";
ALTER TABLE "message_undelivered" DROP COLUMN "unsure";
ALTER TABLE "message_undelivered" DROP COLUMN "state";

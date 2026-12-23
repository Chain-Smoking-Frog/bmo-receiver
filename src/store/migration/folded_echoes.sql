-- Lines kept twice since 2026-12-23 16:39 KST, a send's copy handed back before the send had told its number, stand
-- once: what names the copy names the message the record keeps, and the copy goes (docs/receiver.md, 「A room's chat
-- providers」). Nothing on a chat service is touched.
DO $$
DECLARE
  pair record;
BEGIN
  FOR pair IN
    SELECT "n"."chat_id" AS "room", "n"."message_id" AS "copy", "m"."message_id" AS "kept"
    FROM "room_deliveries" "d"
    JOIN "messages" "m" ON "m"."chat_id" = "d"."chat_id" AND "m"."message_id" = "d"."message_id"
    JOIN "messages" "n" ON "n"."chat_id" = "d"."chat_id" AND "n"."message_id" = "d"."provider_message_id"
      AND "n"."via" = "d"."provider"
    WHERE "m"."message_id" < 0 AND "m"."via" = 'record' AND "m"."sent_at" >= 1798011540000
    ORDER BY "d"."id"
  LOOP
    -- A copy two rows name is folded by the first.
    CONTINUE WHEN NOT EXISTS (SELECT 1 FROM "messages" WHERE "chat_id" = pair.room AND "message_id" = pair.copy);

    UPDATE "chat_reads" SET "last_read_message_id" = COALESCE((SELECT "m"."message_id" FROM "messages" "m",
        "messages" "n" WHERE "n"."chat_id" = pair.room AND "n"."message_id" = pair.copy AND "m"."chat_id" = pair.room
        AND "m"."message_id" <> pair.copy AND ("m"."sent_at", "m"."rowid") <= ("n"."sent_at", "n"."rowid")
        ORDER BY "m"."sent_at" DESC, "m"."rowid" DESC LIMIT 1), pair.kept)
      WHERE "chat_id" = pair.room AND "last_read_message_id" = pair.copy;

    UPDATE "message_reactions" AS "c" SET "message_id" = pair.kept
      WHERE "c"."chat_id" = pair.room AND "c"."message_id" = pair.copy AND NOT EXISTS (SELECT 1
        FROM "message_reactions" "k" WHERE "k"."chat_id" = pair.room AND "k"."message_id" = pair.kept
        AND "k"."by" = "c"."by");
    UPDATE "message_read_counts" AS "c" SET "message_id" = pair.kept
      WHERE "c"."chat_id" = pair.room AND "c"."message_id" = pair.copy AND NOT EXISTS (SELECT 1
        FROM "message_read_counts" "k" WHERE "k"."chat_id" = pair.room AND "k"."message_id" = pair.kept
        AND "k"."provider" = "c"."provider");
    UPDATE "message_undelivered" AS "c" SET "message_id" = pair.kept
      WHERE "c"."chat_id" = pair.room AND "c"."message_id" = pair.copy AND NOT EXISTS (SELECT 1
        FROM "message_undelivered" "k" WHERE "k"."chat_id" = pair.room AND "k"."message_id" = pair.kept
        AND "k"."provider" = "c"."provider");
    UPDATE "people_reads" AS "c" SET "message_id" = pair.kept
      WHERE "c"."chat_id" = pair.room AND "c"."message_id" = pair.copy AND NOT EXISTS (SELECT 1
        FROM "people_reads" "k" WHERE "k"."chat_id" = pair.room AND "k"."message_id" = pair.kept
        AND "k"."agent" = "c"."agent");

    UPDATE "messages" SET "reply_to_message_id" = pair.kept
      WHERE "chat_id" = pair.room AND "reply_to_message_id" = pair.copy;
    UPDATE "room_deliveries" SET "message_id" = pair.kept WHERE "chat_id" = pair.room AND "message_id" = pair.copy;
    UPDATE "say_relays" SET "reply_to" = pair.kept WHERE "chat_id" = pair.room AND "reply_to" = pair.copy;
    UPDATE "random_draws" SET "message_id" = pair.kept WHERE "chat_id" = pair.room AND "message_id" = pair.copy;
    UPDATE "federation_messages" SET "message_id" = pair.kept
      WHERE "chat_id" = pair.room AND "message_id" = pair.copy;

    DELETE FROM "message_reactions" WHERE "chat_id" = pair.room AND "message_id" = pair.copy;
    DELETE FROM "message_read_counts" WHERE "chat_id" = pair.room AND "message_id" = pair.copy;
    DELETE FROM "message_undelivered" WHERE "chat_id" = pair.room AND "message_id" = pair.copy;
    DELETE FROM "people_reads" WHERE "chat_id" = pair.room AND "message_id" = pair.copy;
    DELETE FROM "message_metadata" WHERE "chat_id" = pair.room AND "message_id" = pair.copy;
    DELETE FROM "message_file_asks" WHERE "chat_id" = pair.room AND "message_id" = pair.copy;
    DELETE FROM "collected_items" WHERE "chat_id" = pair.room AND "message_id" = pair.copy;
    DELETE FROM "messages" WHERE "chat_id" = pair.room AND "message_id" = pair.copy;
  END LOOP;
END $$;

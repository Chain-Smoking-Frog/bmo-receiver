-- Where a message's file stands while none is kept: `gathering` on its way, `failed` where it cannot arrive,
-- null on every other message.

ALTER TABLE "messages" ADD COLUMN "file_state" TEXT;

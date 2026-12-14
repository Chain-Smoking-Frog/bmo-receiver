-- The place a message shares, as JSON, none where it shares none. Every message before this column carries none.

ALTER TABLE "messages" ADD COLUMN "place" TEXT;

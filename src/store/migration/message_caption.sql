-- The words typed with a file, empty where none were. A message with no file, and every one before this column,
-- carries none.

ALTER TABLE "messages" ADD COLUMN "caption" TEXT;

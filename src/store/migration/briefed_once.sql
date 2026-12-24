-- Each agent's deployment briefing keeps one moment: the latest of the ones it kept for its rooms and the one it
-- kept for itself, the rooms' own gone (docs/store.md, 「The settings」).
INSERT INTO "settings" ("key", "value")
SELECT split_part("key", ':', 1), MAX("value"::bigint)::text
FROM "settings"
WHERE ("key" LIKE '%\_briefed\_at' OR "key" LIKE '%\_briefed\_at:%') AND "value" ~ '^[0-9]+$'
GROUP BY split_part("key", ':', 1)
ON CONFLICT ("key") DO UPDATE SET "value" = excluded."value";

DELETE FROM "settings" WHERE "key" LIKE '%\_briefed\_at:%';

-- The import moves each member's chats and what the agent knows of them too (0013_chats.sql):
-- their chats, messages and images, the pages they saved and the files they uploaded. SQLite
-- cannot change a CHECK in place, so import_tables is rebuilt to allow those tables' names,
-- keeping how far each import got; nothing points at it, so rebuilding it touches no other table.

CREATE TABLE import_tables_next (
    import_id TEXT NOT NULL REFERENCES imports (id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (name IN (
        'leads', 'blocklist', 'tags', 'notes', 'runs', 'scrapes', 'usage', 'researches',
        'activities', 'activity-tags', 'proposals', 'choices', 'transcripts', 'engagements',
        'schedules', 'responses', 'profile-views', 'refs', 'chats', 'messages',
        'message-images', 'links', 'files'
    )),
    last TEXT NOT NULL CHECK (length(last) > 0),
    sent INTEGER NOT NULL CHECK (sent >= 0),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (import_id, name)
) STRICT;

INSERT INTO import_tables_next (import_id, name, last, sent, updated_at)
SELECT import_id, name, last, sent, updated_at FROM import_tables;

DROP TABLE import_tables;

ALTER TABLE import_tables_next RENAME TO import_tables;

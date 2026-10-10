-- What the user teaches Claude is about a lead, never about one proposal: a note no longer
-- records the proposal it came up about. SQLite cannot drop a column that is a foreign key, so
-- the table is rebuilt without it and its notes copied across.

CREATE TABLE feedback_next (
	id TEXT PRIMARY KEY,
	lead_id TEXT NOT NULL REFERENCES leads (id),
	text TEXT NOT NULL CHECK (length(text) > 0),
	created_at INTEGER NOT NULL
) STRICT;

INSERT INTO feedback_next (id, lead_id, text, created_at)
SELECT id, lead_id, text, created_at FROM feedback;

DROP TABLE feedback;

ALTER TABLE feedback_next RENAME TO feedback;

CREATE INDEX feedback_lead ON feedback (lead_id, created_at);

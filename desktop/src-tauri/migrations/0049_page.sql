-- The page a user's message carried: the one open in Chrome, which the extension's panel sends
-- when the user picks @page (src/page.rs). The page itself is only kept in memory, for the agent
-- to read while it answers; its title and address stay with the message, so the chat shows which
-- page it was. Both null for a message without one.
ALTER TABLE messages ADD COLUMN page_title TEXT;
ALTER TABLE messages ADD COLUMN page_url TEXT
	CHECK ((page_url IS NULL) = (page_title IS NULL));

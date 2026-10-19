-- Images the user sent the agent with a chat message (picked with @image, dropped or pasted), each
-- as the agent saw it, in the order sent, so the chat shows them again. The composer shrinks each
-- before sending (at most 1568 pixels on its longer side, a few hundred kilobytes), so they are
-- kept in the database itself, as bytes, and go when their message or its chat does.
CREATE TABLE message_images (
	id TEXT PRIMARY KEY,
	message_id TEXT NOT NULL REFERENCES messages (id) ON DELETE CASCADE,
	-- Its place among the message's images, from 0.
	position INTEGER NOT NULL CHECK (position >= 0),
	-- The types Claude reads.
	media_type TEXT NOT NULL
		CHECK (media_type IN ('image/jpeg', 'image/png', 'image/gif', 'image/webp')),
	data BLOB NOT NULL CHECK (length(data) > 0),
	-- Also finds a message's images, in order.
	UNIQUE (message_id, position)
) STRICT;

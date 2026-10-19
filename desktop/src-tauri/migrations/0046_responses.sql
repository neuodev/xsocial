-- What people did in answer to the user's comment on a lead's post or comment (an engagement of
-- part 'comment'): reacted to it, or replied to it. LinkedIn tells the user in its notifications
-- ("Jane Doe liked your comment.", "Jane Doe replied to your comment."), which the Chrome
-- extension reads as the user opens them (extension/src/notifications.ts), and records here on
-- the engagement they answer (src/models/responses.rs).
--
--   part      what                                  carries
--   reaction  a reaction to the comment             reaction: the kind, or null when LinkedIn
--                                                   does not name it ("Jane Doe and 1 other
--                                                   reacted to your comment.")
--   reply     a reply to the comment                text, and the reply's own URN, e.g.
--                                                   urn:li:comment:(ugcPost:7516386688269733891,
--                                                   7517512688768274432)
--
-- Who answered is named as the notification names them, with their profile when it links one,
-- in the form leads store theirs (src/models/leads.rs, `canonical_url`), so a response by the
-- lead is told by comparing the two:
--
--   by_name "Ahmed Nagib", by_url "https://www.linkedin.com/in/anagib"
--
-- A reply's text may be cut short where the notification shows it; a fuller one seen later, on
-- the post's page, takes its place. Deleting the engagement deletes its responses.
CREATE TABLE responses (
	id TEXT PRIMARY KEY,
	engagement_id TEXT NOT NULL REFERENCES engagements (id) ON DELETE CASCADE,
	part TEXT NOT NULL CHECK (part IN ('reaction', 'reply')),
	reaction TEXT
		CHECK (reaction IN ('like', 'celebrate', 'support', 'love', 'insightful', 'funny')),
	text TEXT CHECK (length(text) > 0),
	linkedin_urn TEXT,
	by_name TEXT NOT NULL CHECK (length(by_name) > 0),
	by_url TEXT,
	-- About when it was made, as the notification tells it ("12m", "1d"), in milliseconds.
	made_at INTEGER NOT NULL,
	created_at INTEGER NOT NULL,
	CHECK (part = 'reaction' OR reaction IS NULL),
	CHECK ((part = 'reply') = (text IS NOT NULL)),
	CHECK ((part = 'reply') = (linkedin_urn IS NOT NULL))
) STRICT;

-- A reply is recorded once, by its URN.
CREATE UNIQUE INDEX responses_reply ON responses (engagement_id, linkedin_urn)
	WHERE part = 'reply';

-- A person reacts once to a comment, as LinkedIn keeps it: a later reaction takes the place of
-- theirs. They are told apart by their profile, or by their name when no profile is linked.
CREATE UNIQUE INDEX responses_reaction ON responses (engagement_id, coalesce(by_url, by_name))
	WHERE part = 'reaction';

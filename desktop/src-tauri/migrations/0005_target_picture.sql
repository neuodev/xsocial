-- The profile picture of whoever wrote the post a comment or reaction was made on, shown beside
-- their name in the feed. Like a lead's picture, the link expires after a few weeks; the window
-- then shows their initials instead.
ALTER TABLE activities ADD COLUMN target_author_picture TEXT;

-- Fill it in for the activities already collected, from the Apify item each was stored from.
-- The actors name it `avatar`, or `picture` in some items.
UPDATE activities
SET target_author_picture = coalesce(
	json_extract(raw, '$.post.author.avatar.url'),
	json_extract(raw, '$.post.author.picture.url')
)
WHERE target_url IS NOT NULL;

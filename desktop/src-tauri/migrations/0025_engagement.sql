-- How a lead's post is doing, so the feed can show it: its reactions in all (`reaction_count`,
-- which LinkedIn calls likes), comments and reposts, and its reactions by kind, as the posts
-- actor counted them at `counted_at`. Taken from each post's Apify item when it is stored, and
-- counted again whenever a later run finds the post again. For a repost they are the original
-- post's (the item's `engagement.id` is the original's), the post the feed shows. All null
-- together: for a comment, and for a post whose item had no counts.
ALTER TABLE activities ADD COLUMN counted_at INTEGER
	CHECK (counted_at IS NULL OR kind = 'post');
ALTER TABLE activities ADD COLUMN reaction_count INTEGER
	CHECK ((reaction_count IS NULL) = (counted_at IS NULL) AND reaction_count >= 0);
ALTER TABLE activities ADD COLUMN comment_count INTEGER
	CHECK ((comment_count IS NULL) = (counted_at IS NULL) AND comment_count >= 0);
ALTER TABLE activities ADD COLUMN share_count INTEGER
	CHECK ((share_count IS NULL) = (counted_at IS NULL) AND share_count >= 0);
-- The reactions by kind, named as the app names them (LinkedIn's names in src/sources.rs).
ALTER TABLE activities ADD COLUMN like_count INTEGER
	CHECK ((like_count IS NULL) = (counted_at IS NULL) AND like_count >= 0);
ALTER TABLE activities ADD COLUMN celebrate_count INTEGER
	CHECK ((celebrate_count IS NULL) = (counted_at IS NULL) AND celebrate_count >= 0);
ALTER TABLE activities ADD COLUMN support_count INTEGER
	CHECK ((support_count IS NULL) = (counted_at IS NULL) AND support_count >= 0);
ALTER TABLE activities ADD COLUMN love_count INTEGER
	CHECK ((love_count IS NULL) = (counted_at IS NULL) AND love_count >= 0);
ALTER TABLE activities ADD COLUMN insightful_count INTEGER
	CHECK ((insightful_count IS NULL) = (counted_at IS NULL) AND insightful_count >= 0);
ALTER TABLE activities ADD COLUMN funny_count INTEGER
	CHECK ((funny_count IS NULL) = (counted_at IS NULL) AND funny_count >= 0);

-- The posts stored before this, counted when they were collected. E.g. an item's
-- `"engagement": { "likes": 9, "comments": 2, "shares": 1, "reactions": [{ "type": "LIKE",
-- "count": 8 }, { "type": "APPRECIATION", "count": 1 }] }` stores 9, 2, 1, like 8, support 1,
-- and 0 for the other kinds.
UPDATE activities SET
	counted_at = created_at,
	reaction_count = json_extract(raw, '$.engagement.likes'),
	comment_count = json_extract(raw, '$.engagement.comments'),
	share_count = json_extract(raw, '$.engagement.shares'),
	like_count = (SELECT coalesce(sum(json_extract(value, '$.count')), 0)
		FROM json_each(raw, '$.engagement.reactions')
		WHERE json_extract(value, '$.type') = 'LIKE'),
	celebrate_count = (SELECT coalesce(sum(json_extract(value, '$.count')), 0)
		FROM json_each(raw, '$.engagement.reactions')
		WHERE json_extract(value, '$.type') = 'PRAISE'),
	support_count = (SELECT coalesce(sum(json_extract(value, '$.count')), 0)
		FROM json_each(raw, '$.engagement.reactions')
		WHERE json_extract(value, '$.type') = 'APPRECIATION'),
	love_count = (SELECT coalesce(sum(json_extract(value, '$.count')), 0)
		FROM json_each(raw, '$.engagement.reactions')
		WHERE json_extract(value, '$.type') = 'EMPATHY'),
	insightful_count = (SELECT coalesce(sum(json_extract(value, '$.count')), 0)
		FROM json_each(raw, '$.engagement.reactions')
		WHERE json_extract(value, '$.type') = 'INTEREST'),
	funny_count = (SELECT coalesce(sum(json_extract(value, '$.count')), 0)
		FROM json_each(raw, '$.engagement.reactions')
		WHERE json_extract(value, '$.type') = 'ENTERTAINMENT')
WHERE kind = 'post'
	AND json_type(raw, '$.engagement.likes') = 'integer'
	AND json_type(raw, '$.engagement.comments') = 'integer'
	AND json_type(raw, '$.engagement.shares') = 'integer'
	AND json_extract(raw, '$.engagement.likes') >= 0
	AND json_extract(raw, '$.engagement.comments') >= 0
	AND json_extract(raw, '$.engagement.shares') >= 0;

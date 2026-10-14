-- A LinkedIn post has two ids: its activity's, which the app keys it by (`external_id`), and its
-- share's, which LinkedIn's own requests and pages sometimes name it by instead, as when the
-- user reacts to it ("urn:li:ugcPost:7514314028903628801" for the activity
-- 7515992340226887680). Apify gives the share as the item's `shareUrn`, so its id is kept to
-- find the post by either (src/models/activities.rs, `with_linkedin_id`):
--
--   shareUrn "urn:li:ugcPost:7514314028903628801" → share_id "7514314028903628801"
--   shareUrn "urn:li:share:7515701585461559296"   → share_id "7515701585461559296"
--   none (a comment, a reaction)                   → null
ALTER TABLE activities ADD COLUMN share_id TEXT;

-- The posts collected so far, from the items they were stored from.
UPDATE activities
SET share_id = CASE
	WHEN json_extract(raw, '$.shareUrn') LIKE 'urn:li:share:%'
		THEN substr(json_extract(raw, '$.shareUrn'), length('urn:li:share:') + 1)
	WHEN json_extract(raw, '$.shareUrn') LIKE 'urn:li:ugcPost:%'
		THEN substr(json_extract(raw, '$.shareUrn'), length('urn:li:ugcPost:') + 1)
END
WHERE kind = 'post' AND json_valid(raw);

-- Found by it when LinkedIn names a post by its share.
CREATE INDEX activities_share ON activities (share_id) WHERE share_id IS NOT NULL;

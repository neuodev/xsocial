-- The post a lead's post's reactions and comments go to, which LinkedIn's requests name as its
-- "thread" when the user reacts or comments: the lead's own post, or, for their repost, the
-- original post, as the user engages with the original through it. Apify gives it as the item's
-- `engagement.id`, an activity id, kept to find the post by it too (src/models/activities.rs,
-- `with_linkedin_id`):
--
--   Ammar's repost 7515742371234562048 of his post 7511362482314268672
--     → thread_id "7511362482314268672", where the user's like went
--   Jane's own post 7515701586623561729
--     → thread_id "7515701586623561729", most often its own id
--   a comment, a reaction → null
ALTER TABLE activities ADD COLUMN thread_id TEXT;

-- The posts collected so far, from the items they were stored from; as text, should an item give
-- the id as a number, which the STRICT table would refuse in a TEXT column.
UPDATE activities
SET thread_id = CAST(json_extract(raw, '$.engagement.id') AS TEXT)
WHERE kind = 'post' AND json_valid(raw);

-- Found by it when LinkedIn names a post by its thread.
CREATE INDEX activities_thread ON activities (thread_id) WHERE thread_id IS NOT NULL;

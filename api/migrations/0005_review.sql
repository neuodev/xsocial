-- The review: what an activity shows besides its text, kept as a scrape stores it, so a list of
-- activities reads no Apify item from R2.

-- Its post's photos, video cover, document pages and card (`xsocial_core::media::Media`), as
-- JSON, read from its Apify item: every image, whatever its link's age; those expired are left
-- out as it is read. Null for an activity stored before this.
ALTER TABLE activities ADD COLUMN media TEXT CHECK (media IS NULL OR json_valid(media));

-- An owner's unsettled activities, for their review: by lead, as the review joins them.
CREATE INDEX activities_unsettled ON activities (lead_id, settled_at, snoozed_until);

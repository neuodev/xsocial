-- The leads who viewed the user's LinkedIn profile, one row per view, as LinkedIn's "Who's
-- viewed your profile" page (linkedin.com/analytics/profile-views/) shows them, which the Chrome
-- extension reads as the user opens it (extension/src/viewers.ts) and records here
-- (src/models/viewings.rs). Viewers who are not leads are not kept.
--
-- The page says about when ("Viewed 48m ago", "Viewed 3d ago"), so a view is kept with the
-- time that gives, reckoned back from when the page was read, and how precise it is, the unit
-- LinkedIn rounds to:
--
--   "Viewed 48m ago", read at 10:00 → viewed_at 09:12, precision 60000 (a minute)
--   "Viewed 3d ago",  read at 10:00 → viewed_at three days before, precision 86400000 (a day)
--
-- The same view read again on a later visit gives about the same time ("3d" read a day later is
-- "4d"), so a reading within the precision of one recorded is that view; the more precise of
-- the two is kept. The headline is the lead's as the page showed it then.
CREATE TABLE profile_views (
	id TEXT PRIMARY KEY,
	lead_id TEXT NOT NULL REFERENCES leads (id),
	viewed_at INTEGER NOT NULL,
	precision INTEGER NOT NULL CHECK (precision > 0),
	headline TEXT CHECK (length(headline) > 0),
	created_at INTEGER NOT NULL
) STRICT;

CREATE INDEX profile_views_lead ON profile_views (lead_id, viewed_at);

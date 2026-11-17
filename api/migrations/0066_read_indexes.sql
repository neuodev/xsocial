-- Indexes for the reads that looked at every one of an org's rows to find the few they need,
-- measured with `wrangler d1 insights` on 2026-11-17, for one org of 28,489 scrapes and 4,504
-- activities:
--
-- - `scrapes_running`: the scrapes still running, ended past their run's lease before each
--   collection call (`END_EXPIRED_SCRAPES`, models/runs.rs), 13,000 times a day: 23,767 rows a
--   call → the few running.
-- - `scrapes_org`: an org's scrapes since a moment, for coverage (`checks_since`) and costs
--   (`charges_by_day`, models/scrapes.rs): 29,950 rows a call → the window's (7 days: 1,481).
-- - `activities_unsettled_org`: the activities its members still review, counted by importance
--   (`review_counts`, models/activities.rs), 18,000 times a day: 4,504 rows a call → 1,010.
--
-- Only indexes: `scrapes` and `activities` are left as they are, their CHECKs with them.

CREATE INDEX scrapes_running ON scrapes (org_id, run_id) WHERE status = 'running';

CREATE INDEX scrapes_org ON scrapes (org_id, started_at);

CREATE INDEX activities_unsettled_org ON activities (org_id)
    WHERE settled_at IS NULL AND removed_at IS NULL;

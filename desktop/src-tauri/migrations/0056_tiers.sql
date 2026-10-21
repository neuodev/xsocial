-- How a run's checks went by tier (src/priority.rs: fresh, active, quiet, dormant), so a run's
-- report, and the coverage over the days, can say how much of each tier the day's budget reached:
-- "active 160 of 160, quiet 80 of 200, dormant 0 of 900".

-- The tier the lead was in when the run checked it; null for the scrapes before.
ALTER TABLE scrapes ADD COLUMN tier TEXT CHECK (tier IN ('fresh', 'active', 'quiet', 'dormant'));

-- How many leads of each tier the run set out to check, as JSON, its parts adding up to
-- `planned`; null for the runs before.
--
--   {"fresh": 12, "active": 160, "quiet": 200, "dormant": 900}
ALTER TABLE runs ADD COLUMN planned_tiers TEXT
	CHECK (planned_tiers IS NULL OR json_valid(planned_tiers));

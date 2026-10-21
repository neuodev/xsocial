-- Runs used to ask Apify about every lead in one actor run per source. Apify stopped those runs
-- once their cost reached a cap it derived from the item budget (150 posts at $0.002 = $0.30),
-- and HarvestAPI's $0.001 for each profile with no new post used it up after 150 to 300 of the
-- ~1,000 leads, while the run still ended SUCCEEDED. So every lead the actor never reached was
-- recorded as checked, with nothing found, and its next check looked back only from then:
-- what it posted in between was never collected.
--
-- Such a check cannot be told apart from a lead that was reached and had posted nothing, so
-- every posts check of a shared actor run that found nothing is taken back: failed, as not
-- reached. Each lead's next check then looks back from its last check that did collect, or is
-- treated as never checked. A check that found something was reached, and stays. Checks of an
-- actor run of their own (one lead each, as runs do from now on) are left alone.
--
--   before  succeeded, found 0, added 0, in an actor run shared with 1,016 other leads
--   after   failed, found null, added null, "not reached: …"
UPDATE scrapes
SET status = 'failed',
	found = NULL,
	added = NULL,
	error = 'not reached: Apify stopped the actor run shared by every lead at its charge cap before this lead, though it reported success'
WHERE source = 'posts'
	AND status = 'succeeded'
	AND found = 0
	AND apify_run_id IN (
		SELECT apify_run_id FROM scrapes
		WHERE apify_run_id IS NOT NULL
		GROUP BY apify_run_id
		HAVING count(*) > 1
	);

-- A run with a check taken back did not check every lead: partial, as the run list says.
UPDATE runs
SET status = 'partial'
WHERE status = 'succeeded'
	AND EXISTS (SELECT 1 FROM scrapes WHERE scrapes.run_id = runs.id AND scrapes.status = 'failed');

-- How many leads a run set out to check: every lead on the list when it started. A run checks
-- them in order until the day's budget is spent (src/monitor.rs), so the leads it did not reach
-- are this less its scrapes of posts. Null for the runs before.
ALTER TABLE runs ADD COLUMN planned INTEGER CHECK (planned >= 0);

-- A run reads, for every lead, when its posts were last checked successfully.
CREATE INDEX scrapes_lead ON scrapes (lead_id, source, status, started_at);

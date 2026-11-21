-- No advocacy (issue 75, §2): advocates, boosts and boost comments go, as if the app never had
-- them. This undoes what 0058 and 0060–0063 added. Retries (0057) and pacing by account (0059)
-- stay: they serve the leads.
--
-- Before this, `schedules` and `engagements` each hold two kinds of rows (0060, 0061):
--
-- | row       | columns set                                  | columns null                   |
-- | --------- | -------------------------------------------- | ------------------------------ |
-- | a lead's  | member_id, and proposal_id or activity_id    | advocate_id, publication_id,   |
-- |           |                                              | channel                        |
-- | a boost's | advocate_id, publication_id, channel         | member_id, proposal_id or      |
-- |           |                                              | activity_id                    |
--
-- After it, they hold only a lead's rows, their columns required again, the boost columns gone.
--
-- The steps:
--
-- 1. Delete the boost rows.
-- 2. Rebuild `schedules` without the boost columns.
-- 3. Rebuild `engagements` without them, and `responses` with it.
-- 4. Drop the advocacy tables.
--
-- Why rebuild: SQLite cannot make a column `NOT NULL` in place. So each table is made anew under
-- another name, its rows copied, the old one dropped, and the new one renamed to the old name.
--
-- Safe to fail: D1 runs the whole file in one transaction. A lead's row missing its member,
-- proposal or activity (the code never writes one) would fail its copy, and everything would
-- roll back.
--
-- No CHECK comes back (AGENTS.md): each rule is the code's, as 0057 and 0061 list them.


-- --- 1. Delete the boost rows -----------------------------------------------------------------
--
-- Only a boost's row has a `publication_id`. Schedules go first: a sent boost part names the
-- engagement it made, and an engagement still named cannot be deleted. The responses to a boost's
-- engagement go with it (their key cascades).

DELETE FROM schedules WHERE publication_id IS NOT NULL;
DELETE FROM engagements WHERE publication_id IS NOT NULL;


-- --- 2. Rebuild `schedules` -------------------------------------------------------------------
--
-- Back to its shape after 0059: 0057's columns, and `account` last. No table points at
-- `schedules`, so the old one drops freely.

-- 2a. The new table.
CREATE TABLE new_schedules (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    -- The member whose LinkedIn account sends it: the lead's owner who approved it, or whose
    -- settings planned it.
    member_id TEXT NOT NULL REFERENCES users (id),
    proposal_id TEXT NOT NULL,
    -- `reaction`, `repost` or `comment`.
    part TEXT NOT NULL,
    -- A reaction's kind: `like`, `celebrate`…; null for the other parts.
    reaction TEXT,
    -- A comment's text; null for the other parts.
    text TEXT,
    -- When it is to be sent, paced by its account.
    due_at INTEGER NOT NULL,
    -- `scheduled`, `sending`, `done`, `failed` or `cancelled` (0010).
    status TEXT NOT NULL,
    -- The engagement it made, once done.
    engagement_id TEXT,
    -- Why sending it failed, once failed.
    error TEXT,
    -- How many times sending it failed in passing and it went back in the queue (0057).
    attempts INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    -- The account it went out as, set as it is claimed (0059).
    account TEXT,
    UNIQUE (engagement_id),
    FOREIGN KEY (org_id, proposal_id) REFERENCES proposals (org_id, id) ON DELETE CASCADE,
    FOREIGN KEY (org_id, engagement_id) REFERENCES engagements (org_id, id)
) STRICT;

-- 2b. Every row copied as it is.
INSERT INTO new_schedules
    (id, org_id, member_id, proposal_id, part, reaction, text, due_at, status, engagement_id,
     error, attempts, created_at, updated_at, account)
SELECT id, org_id, member_id, proposal_id, part, reaction, text, due_at, status, engagement_id,
       error, attempts, created_at, updated_at, account
FROM schedules;

-- 2c. The new table takes the old one's place.
DROP TABLE schedules;
ALTER TABLE new_schedules RENAME TO schedules;

-- 2d. Its indexes, which went with the old table; the advocate's and the publication's are gone.
-- At most one part of each kind waiting to go out per proposal: approving again keeps it.
CREATE UNIQUE INDEX schedules_open ON schedules (proposal_id, part)
    WHERE status IN ('scheduled', 'sending');
-- A member's queue, paced by when each part is due, and their lists by status.
CREATE INDEX schedules_member ON schedules (org_id, member_id, status, due_at);
-- A proposal's schedules, the earliest made first.
CREATE INDEX schedules_proposal ON schedules (proposal_id, created_at);
-- What the publisher sent as an account, by when it was made: its ceiling's count (0059).
CREATE INDEX schedules_account ON schedules (org_id, account, status);


-- --- 3. Rebuild `engagements`, and `responses` with it ----------------------------------------
--
-- Back to its shape before 0061. Two tables point at `engagements`, and dropping it would harm
-- both: every response would be deleted with it (their key cascades), and a sent schedule's link
-- to its engagement would refuse the drop. So both are saved aside first, and put back on the new
-- table after, as 0061 did.

-- 3a. Save the responses in a plain table (no key points from it), then drop theirs.
CREATE TABLE saved_responses AS SELECT * FROM responses;
DROP TABLE responses;

-- 3b. Save each sent schedule's link to its engagement, then clear it.
CREATE TABLE saved_schedule_links AS
SELECT id, engagement_id FROM schedules WHERE engagement_id IS NOT NULL;
UPDATE schedules SET engagement_id = NULL WHERE engagement_id IS NOT NULL;

-- 3c. The new table: 0006's, without its CHECKs.
CREATE TABLE new_engagements (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    -- The member whose LinkedIn account made it.
    member_id TEXT NOT NULL REFERENCES users (id),
    -- The lead's post or comment it was made on.
    activity_id TEXT NOT NULL,
    -- `reaction`, `repost` or `comment`.
    part TEXT NOT NULL,
    -- A reaction's kind; null for the other parts.
    reaction TEXT,
    -- A comment's text; null for the other parts.
    text TEXT,
    -- The post or comment it made on LinkedIn, when known: always for a repost or comment made
    -- through Publora, which returns it; by hand, when the extension saw it in LinkedIn's answer.
    linkedin_urn TEXT,
    -- `schedule`, `extension`, `claude` or `manual`.
    source TEXT NOT NULL,
    -- When it was done on LinkedIn.
    made_at INTEGER NOT NULL,
    -- When a reaction was taken back on LinkedIn; a later reaction is an engagement of its own.
    undone_at INTEGER,
    created_at INTEGER NOT NULL,
    UNIQUE (org_id, id),
    FOREIGN KEY (org_id, activity_id) REFERENCES activities (org_id, id) ON DELETE CASCADE
) STRICT;

-- 3d. Every row copied as it is.
INSERT INTO new_engagements
    (id, org_id, member_id, activity_id, part, reaction, text, linkedin_urn, source, made_at,
     undone_at, created_at)
SELECT id, org_id, member_id, activity_id, part, reaction, text, linkedin_urn, source, made_at,
       undone_at, created_at
FROM engagements;

-- 3e. The new table takes the old one's place.
DROP TABLE engagements;
ALTER TABLE new_engagements RENAME TO engagements;

-- 3f. Its indexes; the advocate's and the publication's are gone.
-- A member's engagements on an activity, in the order they were made.
CREATE INDEX engagements_activity ON engagements (activity_id, member_id, made_at);
-- A member's comments, to find one by its URN.
CREATE INDEX engagements_member ON engagements (org_id, member_id, part);
-- LinkedIn keeps one reaction per person on a post, and a post is reposted once: so does this,
-- per member, however many requests record them at once.
CREATE UNIQUE INDEX engagements_reaction ON engagements (activity_id, member_id)
    WHERE part = 'reaction' AND undone_at IS NULL;
CREATE UNIQUE INDEX engagements_repost ON engagements (activity_id, member_id)
    WHERE part = 'repost';

-- 3g. Each schedule's link put back, checked against the new table.
UPDATE schedules
SET engagement_id = (
    SELECT saved_schedule_links.engagement_id FROM saved_schedule_links
    WHERE saved_schedule_links.id = schedules.id)
WHERE id IN (SELECT id FROM saved_schedule_links);
DROP TABLE saved_schedule_links;

-- 3h. `responses` made anew as 0061 made it, its key on the new table, its rows put back.
-- What someone did in answer to a member's comment: reacted to it, or replied to it, as a
-- LinkedIn notification told it (0006).
CREATE TABLE responses (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    engagement_id TEXT NOT NULL,
    -- `reaction` or `reply`.
    part TEXT NOT NULL,
    -- How they reacted; null when the notification does not say.
    reaction TEXT,
    -- A reply's text and its comment on LinkedIn; null for a reaction.
    text TEXT,
    linkedin_urn TEXT,
    by_name TEXT NOT NULL,
    -- Their profile, as a lead's is written (`canonical_url`); null when none is linked.
    by_url TEXT,
    -- About when it was made, as the notification tells it ("12m", "1d"), in milliseconds.
    made_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    FOREIGN KEY (org_id, engagement_id) REFERENCES engagements (org_id, id) ON DELETE CASCADE
) STRICT;

INSERT INTO responses
    (id, org_id, engagement_id, part, reaction, text, linkedin_urn, by_name, by_url, made_at,
     created_at)
SELECT id, org_id, engagement_id, part, reaction, text, linkedin_urn, by_name, by_url, made_at,
       created_at
FROM saved_responses;
DROP TABLE saved_responses;

-- 3i. Its indexes.
-- A reply once per comment it is on LinkedIn; a reaction once per person.
CREATE UNIQUE INDEX responses_reply ON responses (engagement_id, linkedin_urn)
    WHERE part = 'reply';
CREATE UNIQUE INDEX responses_reaction ON responses (engagement_id, coalesce(by_url, by_name))
    WHERE part = 'reaction';


-- --- 4. Drop the advocacy tables --------------------------------------------------------------
--
-- Only advocacy used them. `advocates` goes last: `boost_comments` and `boost_skips` point at it.

DROP TABLE boost_comments;
DROP TABLE boost_skips;
DROP TABLE boosts;
DROP TABLE advocates;

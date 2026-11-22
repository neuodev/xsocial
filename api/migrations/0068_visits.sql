-- Visits (docs/visits.md, §4): the LinkedIn pages each member's account views, so the side
-- panel can show how close they are to the limits the org set for their LinkedIn plan.
--
-- This migration does three things:
--
-- 1. It creates `visits`, one row for each LinkedIn page a member's account viewed.
-- 2. It creates `visit_limits`, the limits an org set for each LinkedIn plan.
-- 3. It rebuilds `member_settings` with two new columns: the member's LinkedIn plan, and whether
--    their own browsing is counted. Their LinkedIn account is their Publora identity
--    (`publora_platform`), whose profile Publora gives, so it needs no column of its own.
--
-- No table here has a CHECK (AGENTS.md): the code decides what each value may be. D1 runs the
-- whole file in one transaction, so if any step fails, none of it is applied.


-- --- 1. Visits ----------------------------------------------------------------------------------
--
-- Only the Chrome extension records visits, as each LinkedIn page loads. It tells Xsocial's
-- visits (pages it opened for Xsocial) from the member's own browsing. For example:
--
-- | source  | origin | kind    | url                                   | lead_id | visited_at    |
-- | ------- | ------ | ------- | ------------------------------------- | ------- | ------------- |
-- | xsocial | window | profile | https://www.linkedin.com/in/sara-ali  | 7f3a…   | 1793354400000 |
-- | own     | null   | profile | https://www.linkedin.com/in/mo-salah  | null    | 1793354440000 |
-- | own     | null   | search  | null                                  | null    | 1793354500000 |
--
-- A member's visits older than 90 days (packages/core's `VISIT_DAYS_KEPT`) are deleted each
-- time their new visits are recorded (src/visits.rs), and all of them go with their membership
-- when they leave the org.
CREATE TABLE visits (
    -- The UUID the extension gave the visit as it recorded it. Sending the same visit twice
    -- (when an answer was lost and the extension tried again) saves it once. It is unique per
    -- member, not across the API, so no one's visit can stand in the way of another's.
    id TEXT NOT NULL,
    org_id TEXT NOT NULL,
    -- The member whose LinkedIn account viewed the page.
    member_id TEXT NOT NULL,
    -- Who opened the page: `xsocial` (the extension opened it for Xsocial) or `own` (the
    -- member browsed to it).
    source TEXT NOT NULL,
    -- Where in Xsocial the page was opened from: `panel`, `window` or `agent`. Null for the
    -- member's own visits.
    origin TEXT,
    -- What the page is: `profile`, `post`, `company`, `search`, `feed`, `messaging` or `other`.
    kind TEXT NOT NULL,
    -- The page's address in its one stored form (core's `canonicalize_page_url`), for
    -- profiles, posts and companies only. Null for every other kind, so a search's words or a
    -- conversation's address are never stored.
    url TEXT,
    -- The org's lead whose profile the page is, when it is one, found by its address as the
    -- visit is recorded. Deleting the lead keeps the visit, which still counts.
    lead_id TEXT REFERENCES leads (id) ON DELETE SET NULL,
    -- When Chrome loaded the page, in milliseconds.
    visited_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (org_id, member_id, id),
    FOREIGN KEY (org_id, member_id) REFERENCES members (org_id, user_id) ON DELETE CASCADE
) STRICT;

-- A member's visits by time: what the counts of the last day, week and month read, and what
-- recording their visits reads to delete their visits older than 90 days.
CREATE INDEX visits_member ON visits (org_id, member_id, visited_at);
-- A lead's visits: what deleting a lead reads to clear their `lead_id`.
CREATE INDEX visits_lead ON visits (lead_id);


-- --- 2. Visit limits ----------------------------------------------------------------------------
--
-- The most profiles a member may view before Xsocial warns them, set by an org's admins for
-- each LinkedIn plan: `free`, `premium` or `sales-navigator`. A plan with no row here uses
-- core's starting limits (`compute_default_limits`). A null limit means no warning in that
-- period. For example:
--
-- | plan    | day | week  | month |
-- | ------- | --- | ----- | ----- |
-- | premium | 300 | 1,500 | null  |
CREATE TABLE visit_limits (
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- `free`, `premium` or `sales-navigator`.
    plan TEXT NOT NULL,
    -- The most profiles in the last 24 hours, 7 days and 30 days; null for no warning.
    day INTEGER,
    week INTEGER,
    month INTEGER,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (org_id, plan)
) STRICT;


-- --- 3. Member settings, rebuilt with two new columns ---------------------------------------------
--
-- SQLite can't drop a CHECK, so the table is made anew under another name, every row copied, the
-- old one dropped, and the new one renamed to the old name. No table points at it, so the old
-- one drops freely. The old table's CHECKs are now the code's:
--
-- | column                  | what it may be                         | kept by                       |
-- | ----------------------- | -------------------------------------- | ----------------------------- |
-- | model, effort           | one of their texts                     | core's `Model`, `Effort`      |
-- | daily_limit             | 1 to 50, or null                       | core's `check_daily_limit`    |
-- | auto_react … advanced   | 0 or 1                                 | models/settings.rs, `bind_flag` |
-- | publora_platform        | not empty, or null                     | src/settings.rs, `filled`     |
-- | time_zone               | an IANA name, or null                  | src/settings.rs, `set_member` |
-- | folders                 | a JSON array of paths, or null         | core's `check_folders`        |

CREATE TABLE member_settings_next (
    org_id TEXT NOT NULL,
    member_id TEXT NOT NULL,
    -- The Claude model and the effort their desktop's Claude Code runs with; null for the
    -- defaults (Sonnet, high).
    model TEXT,
    effort TEXT,
    -- The most proposals of one lead that go out in a day; null for no limit.
    daily_limit INTEGER,
    -- Whether the app reacts and reposts on its own when Claude suggests it: 1 or 0.
    auto_react INTEGER NOT NULL,
    auto_repost INTEGER NOT NULL,
    -- Whether the app sends engagements to LinkedIn through Publora: 1 or 0.
    scheduling INTEGER NOT NULL,
    -- Whether the window shows its advanced views: 1 or 0.
    advanced INTEGER NOT NULL,
    -- Which of the org's Publora connections is theirs, such as "linkedin-Tz9W5i6ZYG".
    publora_platform TEXT,
    -- The time zone their days are counted in, by its IANA name; null until their desktop sets
    -- it (0010).
    time_zone TEXT,
    -- The folders of their own the AI engine reads, as a JSON array of paths; null for none
    -- (0033).
    folders TEXT,
    -- New: their LinkedIn plan, `free`, `premium` or `sales-navigator`; null until they pick
    -- one, which weighs them against `free`'s limits. Publora doesn't know it.
    linkedin_plan TEXT,
    -- New: whether their own browsing is counted, 1 or 0. On for everyone at first.
    count_browsing INTEGER NOT NULL DEFAULT 1,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (org_id, member_id),
    FOREIGN KEY (org_id, member_id) REFERENCES members (org_id, user_id) ON DELETE CASCADE
) STRICT;

INSERT INTO member_settings_next
    (org_id, member_id, model, effort, daily_limit, auto_react, auto_repost, scheduling,
     advanced, publora_platform, time_zone, folders, updated_at)
SELECT org_id, member_id, model, effort, daily_limit, auto_react, auto_repost, scheduling,
       advanced, publora_platform, time_zone, folders, updated_at
FROM member_settings;

DROP TABLE member_settings;
ALTER TABLE member_settings_next RENAME TO member_settings;

-- Stages (docs/warm.md, §6): where each lead stands in the cycle from the first comment to a
-- customer, for its owner, decided by core's `decide_stage` (packages/core/src/stages/) from how
-- the lead and its owner stand.
--
-- This migration does three things:
--
-- 1. It creates `connections`, how each lead stands to each member's LinkedIn account, as the
--    lead's profile last showed it, and `marks`, what only a member can say of a lead.
-- 2. It creates `stages`, each lead's stage, stored so lists filter and sort by it, and
--    `stage_changes`, every move from one stage to another, the history the funnel is drawn from.
-- 3. It gives `org_settings` the six stage settings (`stage_lead_…`), each with its default
--    (core's `StageRule::DEFAULT`). The table has had no CHECK since 0064, so they are added in place.
--
-- No table here has a CHECK (AGENTS.md): the code decides what each value may be. The first
-- stage of every lead is the API's to fill, as the rule is Rust's (src/object.rs, the daily
-- sweep). D1 runs the whole file in one transaction, so if any step fails, none of it is applied.


-- --- 1. Connections and marks -------------------------------------------------------------------
--
-- A connection is read by the Chrome extension from the lead's profile, set by the member, or
-- recorded by Claude when the member says so; the page is the truth, so the newest reading always
-- replaces the row. Every member's is kept, so an owner sees a colleague is already connected.
-- For example:
--
-- | lead_id | member_id | state         | source | since         | seen_at       |
-- | ------- | --------- | ------------- | ------ | ------------- | ------------- |
-- | 7f3a…   | jane      | invited       | page   | 1793354400000 | 1793440800000 |
-- | 7f3a…   | omar      | connected     | manual | 1790000000000 | 1790000000000 |
CREATE TABLE connections (
    org_id TEXT NOT NULL,
    lead_id TEXT NOT NULL,
    -- The member whose LinkedIn account it is: the one Chrome was signed in to.
    member_id TEXT NOT NULL,
    -- `connected` (1st degree), `invited` (an invitation pending) or `not-connected`.
    state TEXT NOT NULL,
    -- Where the reading came from: `page`, `manual` or `claude`.
    source TEXT NOT NULL,
    -- Since when it has been in this state: the first reading that showed it, in milliseconds.
    -- An invitation's age, which turns the lead cold, counts from it.
    since INTEGER NOT NULL,
    -- When the newest reading was taken; a reading of the same state moves only this.
    seen_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (org_id, lead_id, member_id),
    FOREIGN KEY (org_id, lead_id) REFERENCES leads (org_id, id) ON DELETE CASCADE,
    FOREIGN KEY (org_id, member_id) REFERENCES members (org_id, user_id) ON DELETE CASCADE
) STRICT;

-- A mark is one per lead and kind, whoever set it, removed to take it back. For example:
--
-- | lead_id | mark      | member_id | created_at    |
-- | ------- | --------- | --------- | ------------- |
-- | 7f3a…   | messaged  | jane      | 1793354400000 |
-- | 7f3a…   | converted | omar      | 1793440800000 |
CREATE TABLE marks (
    org_id TEXT NOT NULL,
    lead_id TEXT NOT NULL,
    -- `messaged` (the first message sent) or `converted` (a customer).
    mark TEXT NOT NULL,
    -- The member who said so. Their leaving the org keeps the mark, which is the lead's.
    member_id TEXT NOT NULL REFERENCES users (id),
    created_at INTEGER NOT NULL,
    PRIMARY KEY (org_id, lead_id, mark),
    FOREIGN KEY (org_id, lead_id) REFERENCES leads (org_id, id) ON DELETE CASCADE
) STRICT;


-- --- 2. Stages and their changes -----------------------------------------------------------------
--
-- One row per lead, written each time the API decides its stage (`stages::refresh`), after each
-- write that can move it and in the daily sweep. For example:
--
-- | lead_id | stage   | reason                                                   | since         |
-- | ------- | ------- | -------------------------------------------------------- | ------------- |
-- | 7f3a…   | warm    | {"rule":"replied-and-returned","lead":{…},"owner":{…},…} | 1793354400000 |
-- | 9c1d…   | invited | {"rule":"invitation-pending","since":1793000000000}      | 1793000000000 |
CREATE TABLE stages (
    org_id TEXT NOT NULL,
    lead_id TEXT NOT NULL,
    -- `new`, `warming`, `warm`, `invited`, `connected`, `messaged`, `converted`, `cold` or
    -- `abandoned`.
    stage TEXT NOT NULL,
    -- Why, as core's `Reason` in JSON, which the screens and Claude say in one line.
    reason TEXT NOT NULL,
    -- When the lead entered this stage, in milliseconds; a new reason in the same stage keeps it.
    since INTEGER NOT NULL,
    -- When the stage was last decided.
    computed_at INTEGER NOT NULL,
    PRIMARY KEY (org_id, lead_id),
    FOREIGN KEY (org_id, lead_id) REFERENCES leads (org_id, id) ON DELETE CASCADE
) STRICT;

-- The org's leads by stage: what the Leads screen's filter, "To connect" and the preview read.
CREATE INDEX stages_stage ON stages (org_id, stage);

-- A move from one stage to another, written with the stage it changes. For example:
--
-- | lead_id | from_stage | to_stage | changed_at    |
-- | ------- | ---------- | -------- | ------------- |
-- | 7f3a…   | null       | new      | 1790000000000 |
-- | 7f3a…   | new        | warming  | 1791000000000 |
-- | 7f3a…   | warming    | warm     | 1793354400000 |
CREATE TABLE stage_changes (
    -- A UUID.
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    lead_id TEXT NOT NULL,
    -- The stage it left; null for its first stage.
    from_stage TEXT,
    -- The stage it entered.
    to_stage TEXT NOT NULL,
    changed_at INTEGER NOT NULL,
    FOREIGN KEY (org_id, lead_id) REFERENCES leads (org_id, id) ON DELETE CASCADE
) STRICT;

-- The org's changes by time: what the funnel reads.
CREATE INDEX stage_changes_org ON stage_changes (org_id, changed_at);
-- A lead's changes by time: its history, and what deleting it reads to delete them.
CREATE INDEX stage_changes_lead ON stage_changes (org_id, lead_id, changed_at);


-- --- 3. The stage settings, in the org's settings ------------------------------------------------
--
-- The six numbers the org's leads are given their stage by (core's `StageRule`), each column
-- starting `stage_lead_` so it reads as a lead stage setting among the org's others, its default
-- the rule's, checked by core's `check_stage_rule` (1 to 365 days, 1 to 20 signals or comments) in
-- the route. Settings → Leads → Stages shows and changes them.

-- Stage setting: how far back the lead's signals and the owner's comments count toward warm, in
-- days.
ALTER TABLE org_settings ADD COLUMN stage_lead_warm_window_days INTEGER NOT NULL DEFAULT 30;
-- Stage setting: the lead's signals, a reply among them, that make it warm.
ALTER TABLE org_settings ADD COLUMN stage_lead_warm_signals INTEGER NOT NULL DEFAULT 2;
-- Stage setting: the owner's comments that, with one signal back, make the lead warm.
ALTER TABLE org_settings ADD COLUMN stage_lead_warm_comments INTEGER NOT NULL DEFAULT 3;
-- Stage setting: the owner's comments with no signal after them that a lead can go cold after.
ALTER TABLE org_settings ADD COLUMN stage_lead_cold_comments INTEGER NOT NULL DEFAULT 5;
-- Stage setting: the days of silence, after those comments began, before the lead is cold.
ALTER TABLE org_settings ADD COLUMN stage_lead_cold_silence_days INTEGER NOT NULL DEFAULT 45;
-- Stage setting: the days the owner's invitation may stay pending before the lead is cold.
ALTER TABLE org_settings ADD COLUMN stage_lead_invite_days INTEGER NOT NULL DEFAULT 30;

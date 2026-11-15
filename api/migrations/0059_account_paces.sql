-- Paces by account (docs/advocacy.md, §6; docs/publora.md, §4): LinkedIn limits an account, not
-- a member, so its pace (`xsocial_core::limits::Pace`, applied by src/publisher.rs) is kept by
-- the account it paces, its Publora id ("linkedin-Tz9W5i6ZYG"). A member sends as their identity
-- (`member_settings.publora_platform`), an advocate as their account: one sharing an account
-- shares its pace, its ceiling and its pause. An account keeps its pace however its owner
-- changes, and as a member leaves.
--
-- `paces` is touched, so it is made anew without its CHECKs (AGENTS.md; SQLite drops none in
-- place): a stretch of 100 to 800, a ceiling over 0 learned at a moment, strikes and clean sends
-- counted from 0 are core's (`Pace`), as the publisher computes them.
CREATE TABLE paces_next (
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- The account it paces, as Publora names it: "linkedin-Tz9W5i6ZYG".
    account TEXT NOT NULL,
    -- The gaps between two parts, in percent of 10–20 minutes: 200 is 20–40 minutes.
    stretch INTEGER NOT NULL,
    -- The most sent in any 24 hours, learned at the last limit, and when: it rises by one for
    -- each day since. Both null before any limit, or neither.
    ceiling INTEGER,
    ceiling_set_at INTEGER,
    -- Until when nothing is sent after a limit; null before any.
    paused_until INTEGER,
    -- The limits not yet forgiven, which double the next pause, and the clean sends since the
    -- pace last changed, every tenth of which eases it.
    strikes INTEGER NOT NULL,
    clean INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (org_id, account)
) STRICT;

-- Each member's pace goes to the account they chose as their identity; a member who chose none
-- sent nothing, so has nothing to keep. Two members who chose the same account before accounts
-- had owners leave it the stricter pace: the most stretched first, the others kept out.
INSERT INTO paces_next (org_id, account, stretch, ceiling, ceiling_set_at, paused_until,
                        strikes, clean, updated_at)
SELECT paces.org_id, member_settings.publora_platform, paces.stretch, paces.ceiling,
       paces.ceiling_set_at, paces.paused_until, paces.strikes, paces.clean, paces.updated_at
FROM paces
JOIN member_settings
    ON member_settings.org_id = paces.org_id AND member_settings.member_id = paces.member_id
WHERE member_settings.publora_platform IS NOT NULL
ORDER BY paces.stretch DESC, paces.strikes DESC
ON CONFLICT (org_id, account) DO NOTHING;

DROP TABLE paces;
ALTER TABLE paces_next RENAME TO paces;

-- The account each part went out as, set as it is claimed: what LinkedIn counts toward that
-- account's limits, whoever's queue it was in. Null while waiting; for those sent before, the
-- identity their member had then, as near as can be told: the one they have now.
ALTER TABLE schedules ADD COLUMN account TEXT;

UPDATE schedules
SET account = (
    SELECT publora_platform FROM member_settings
    WHERE member_settings.org_id = schedules.org_id
      AND member_settings.member_id = schedules.member_id)
WHERE status IN ('sending', 'done');

-- What the publisher sent as an account, by when it was made: its ceiling's count.
CREATE INDEX schedules_account ON schedules (org_id, account, status);

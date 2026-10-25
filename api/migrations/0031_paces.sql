-- Each member's pace: how their LinkedIn account paces itself to LinkedIn's limits, learned from
-- the limits it hit through Publora (`xsocial_core::limits::Pace`, applied by src/publisher.rs).
-- No row until their first limit, read as the base pace (10–20 minute gaps, no ceiling, never
-- paused); a member's row goes with them as they leave the org.
CREATE TABLE paces (
    org_id TEXT NOT NULL,
    member_id TEXT NOT NULL,
    -- The gaps between two parts, in percent of 10–20 minutes: 200 is 20–40 minutes.
    stretch INTEGER NOT NULL CHECK (stretch BETWEEN 100 AND 800),
    -- The most sent in any 24 hours, learned at the last limit, and when: it rises by one for
    -- each day since. Both null before any limit, or neither.
    ceiling INTEGER CHECK (ceiling > 0),
    ceiling_set_at INTEGER,
    -- Until when nothing is sent after a limit; null before any.
    paused_until INTEGER,
    -- The limits not yet forgiven, which double the next pause, and the clean sends since the
    -- pace last changed, every tenth of which eases it.
    strikes INTEGER NOT NULL CHECK (strikes >= 0),
    clean INTEGER NOT NULL CHECK (clean >= 0),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (org_id, member_id),
    CHECK ((ceiling IS NULL) = (ceiling_set_at IS NULL)),
    FOREIGN KEY (org_id, member_id) REFERENCES members (org_id, user_id) ON DELETE CASCADE
) STRICT;

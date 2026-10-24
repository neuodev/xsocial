-- Provenance (docs/strategy.md, §8): which versions of the strategies a proposal was written to,
-- the org's and its lead's owner's (0023), so what an older strategy produced can be found and
-- written again. Set as it is written, again each time it is; none before then, for one written
-- before strategies, or once a version is gone.
ALTER TABLE proposals ADD COLUMN strategy_id TEXT REFERENCES strategies (id) ON DELETE SET NULL;
ALTER TABLE proposals ADD COLUMN member_strategy_id TEXT
    REFERENCES strategies (id) ON DELETE SET NULL;

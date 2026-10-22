-- An activity the user snoozed leaves their review until this moment, in milliseconds: the start
-- of the next local day when they snoozed it (src/state.rs, `snooze_activity`), after which it
-- waits in the review again on its own. Null for one never snoozed, or woken since. Snoozing
-- again moves it to the next day after that one.
ALTER TABLE activities ADD COLUMN snoozed_until INTEGER CHECK (snoozed_until > 0);

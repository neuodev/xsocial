-- Archiving (docs/cloud.md): a lead or an activity put aside, out of what the member works on
-- but kept, listed under Archived until they unarchive or delete it.
--
-- | leads.archived_at | leads.removed_at | the lead                                          |
-- | ----------------- | ---------------- | ------------------------------------------------- |
-- | null              | null             | on the list, checked by runs, its activities in   |
-- |                   |                  | its owner's review                                |
-- | Oct 22, 10:00     | null             | archived: off the list and out of runs and the    |
-- |                   |                  | review, under Archived; adding it again keeps it  |
-- |                   |                  | so                                                |
-- | any               | Oct 23, 09:00    | deleted (removed): gone, its history kept; adding |
-- |                   |                  | it again brings it back, unarchived               |
ALTER TABLE leads ADD COLUMN archived_at INTEGER;

-- | activities.archived_at | activities.removed_at | the activity                               |
-- | ---------------------- | --------------------- | ------------------------------------------ |
-- | null                   | null                  | in the review (waiting or snoozed)         |
-- | Oct 22, 10:00          | null                  | out of it, on its Archived shelf           |
-- | any                    | Oct 23, 09:00         | deleted: out of the review, the archive,   |
-- |                        |                       | the feed and its lead's page; its row      |
-- |                        |                       | kept, so a run finding it again adds none  |
ALTER TABLE activities ADD COLUMN archived_at INTEGER;
ALTER TABLE activities ADD COLUMN removed_at INTEGER;

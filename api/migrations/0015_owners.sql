-- Lead owners (docs/cloud.md, stage 11): who the org's new leads go to. A lead is owned by one
-- member, whose review queue its activities go to and whose desktop writes its proposals; an
-- admin reassigns leads, one or many at once (src/leads.rs, `assign`).
--
-- The member new leads go to, whoever adds them; null for whoever adds them. One no longer in
-- the org is passed over, as if none were set: the leads go to whoever adds them again.
ALTER TABLE org_settings ADD COLUMN default_owner_id TEXT REFERENCES users (id) ON DELETE SET NULL;

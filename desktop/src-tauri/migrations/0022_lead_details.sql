-- What the page a lead was added from already says about them, stored as they are added rather
-- than waiting for a run: their headline ("SR HR at Estarta Solutions", as LinkedIn's search or
-- Apollo's header shows it) and where they are ("Cairo, Egypt"). Null when the page did not
-- say. Their name and picture already have columns (leads.name, leads.picture_url), which the
-- page fills the same way when they are still empty.
ALTER TABLE leads ADD COLUMN headline TEXT CHECK (headline IS NULL OR length(headline) > 0);
ALTER TABLE leads ADD COLUMN location TEXT CHECK (location IS NULL OR length(location) > 0);

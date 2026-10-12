-- What the user teaches Claude about engaging with a lead is called a note everywhere: in the
-- window, the prompts and the tools. The table takes the same name, with its index; its rows
-- and columns stay as they are.
ALTER TABLE feedback RENAME TO notes;

DROP INDEX feedback_lead;

CREATE INDEX notes_lead ON notes (lead_id, created_at);

-- What a tool the agent called returned, as text (the tool's JSON, or why it failed), so the
-- user can open a step and see its result as well as what it was given: e.g. why a call failed.
-- Null while it runs, for a tool message recorded before this, and for any other message.
ALTER TABLE messages ADD COLUMN tool_output TEXT CHECK (tool_output IS NULL OR role = 'tool');

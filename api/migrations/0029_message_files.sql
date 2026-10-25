-- A file the member sent with a message to the agent (a PDF, a deck, a spreadsheet, a text), to
-- ask about it, as an image is (`message_images`), its bytes in R2 under its id
-- (`orgs/<org>/members/<member>/files/<id>`). Kept with the message, never in the org's library:
-- a file sent to ask a question is no content of the org's. The agent's desktop writes it into
-- the chat's folder for Claude to read.
CREATE TABLE message_files (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    message_id TEXT NOT NULL REFERENCES messages (id) ON DELETE CASCADE,
    -- Its place among the message's files, from 0.
    position INTEGER NOT NULL CHECK (position >= 0),
    -- Its name as it was sent, "Q3 deck.pdf": no folder in it, at most 200 characters.
    name TEXT NOT NULL
        CHECK (length(name) BETWEEN 1 AND 200 AND instr(name, '/') = 0 AND instr(name, '\') = 0),
    -- Its type, "application/pdf"; "application/octet-stream" when the system gave none.
    media_type TEXT NOT NULL CHECK (length(media_type) > 0),
    -- Its size, at most 10 MB.
    bytes INTEGER NOT NULL CHECK (bytes BETWEEN 1 AND 10485760),
    UNIQUE (message_id, position)
) STRICT;

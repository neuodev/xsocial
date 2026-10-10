-- A message can carry a proposal: the one the user asked to revise (attached to their message,
-- and given to the agent in full), or the one a tool read or rewrote (on the tool's message).
-- The chat shows it as the live proposal card, to edit and approve right there, rather than as
-- text. A proposal deleted later leaves the message, without its card.
ALTER TABLE messages ADD COLUMN proposal_id TEXT REFERENCES proposals (id) ON DELETE SET NULL;

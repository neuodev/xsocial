-- The folders of their own a member has the AI engine read: notes, talks, a bio, each a path on
-- one of their devices, read there where it is and never sent here (the desktop's knowledge.rs).
-- Kept in the cloud so the desktop keeps no data of its own; a device reads those that are on it.
--
-- | folders                                        | means                    |
-- | ---------------------------------------------- | ------------------------ |
-- | null                                           | none                     |
-- | ["/Users/jane/Notes", "C:\\Users\\jane\\Bio"]  | those two, in that order |
--
-- A JSON array of paths, as `xsocial_core::settings::check_folders` lets in: full paths, never
-- Windows' long form ("\\?\C:\…"), each once, at most 20.
ALTER TABLE member_settings ADD COLUMN folders TEXT
    CHECK (json_valid(folders) AND json_type(folders) = 'array');

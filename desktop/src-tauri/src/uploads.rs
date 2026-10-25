//! The files the user sends the Xsocial agent with a chat message, to ask about them: a PDF, a
//! deck, a spreadsheet, a text (images go as images, src/images.rs). Each sits in the message's
//! text as a chip, named by its place among the message's files (`@[Q3 deck.pdf](file:0)`,
//! packages/ui/src/agent/reference.ts). The API keeps them with the message (api/src/chats.rs,
//! never in the org's library); this desktop writes each where Claude reads (`path_of`), and
//! tells the agent where (`files_named`). Claude's Read opens text, PDFs and images, not Word,
//! PowerPoint or Excel files: of those, the app writes the text beside the file
//! (`text_path`, src/office.rs) and points the agent to it.
//!
//! What is checked here is what the API refuses too, so a message is refused before anything is
//! kept: at most [`MAX_FILES`], each at most [`MAX_FILE_BYTES`], named without a folder.

use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The most files a message carries, and the most bytes each holds (api/src/chats.rs).
pub const MAX_FILES: usize = 10;
pub const MAX_FILE_BYTES: usize = 10 * 1024 * 1024;

/// A file to send with a message, its bytes in base64. In JSON:
/// `{ "name": "Q3 deck.pdf", "mediaType": "application/pdf", "data": "JVBERi0…" }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FileToSend {
    /// Its name as the user's system gives it, with no folder: "Q3 deck.pdf".
    pub name: String,
    /// Its type, "application/pdf"; "application/octet-stream" when the system gives none.
    pub media_type: String,
    /// Its bytes, in base64.
    pub data: String,
}

/// A file as its message lists it, without its bytes. In JSON:
/// `{ "id": "…", "name": "Q3 deck.pdf", "mediaType": "application/pdf", "bytes": 482113 }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SentFile {
    pub id: String,
    pub name: String,
    pub media_type: String,
    pub bytes: i64,
}

/// `files` with each one's bytes decoded, in order; refused, saying which and why, for more than
/// [`MAX_FILES`], a name that is blank or names a folder, data that isn't base64, or bytes that
/// are none or more than [`MAX_FILE_BYTES`].
///
/// | files                               | answer                                        |
/// | ----------------------------------- | --------------------------------------------- |
/// | "Q3 deck.pdf", 482 KB               | its bytes                                     |
/// | "notes/q3.md"                       | "file 1, notes/q3.md, names a folder"         |
/// | "big.pdf", 12 MB                    | "file 1, big.pdf, is empty or over 10 MB"     |
/// | 11 files                            | "a message carries at most 10 files"          |
pub fn decoded(files: &[FileToSend]) -> Result<Vec<Vec<u8>>, String> {
    if files.len() > MAX_FILES {
        return Err(format!("a message carries at most {MAX_FILES} files"));
    }
    files
        .iter()
        .zip(1..)
        .map(|(file, number)| {
            let name = file.name.trim();
            if name.is_empty() || name.contains(['/', '\\']) || name == "." || name == ".." {
                return Err(format!("file {number}, {name}, names a folder or nothing"));
            }
            let bytes = STANDARD
                .decode(&file.data)
                .map_err(|_| format!("file {number}, {name}, is not valid base64"))?;
            if bytes.is_empty() || bytes.len() > MAX_FILE_BYTES {
                return Err(format!("file {number}, {name}, is empty or over 10 MB"));
            }
            Ok(bytes)
        })
        .collect()
}

/// Where a message's file is written for Claude to read: in the knowledge folder `root` (where
/// Claude runs, and may read), under the chat and the message, by its name, which the API keeps
/// free of folders.
///
///   root /k, chat c1, message m1, "Q3 deck.pdf" → /k/chats/c1/m1/Q3 deck.pdf
pub fn path_of(root: &Path, chat: &str, message: &str, name: &str) -> PathBuf {
    root.join("chats").join(chat).join(message).join(name)
}

/// A file kept for the agent: as its message lists it, where it was written, and where Claude
/// reads what it says.
pub struct Filed {
    pub file: SentFile,
    pub path: PathBuf,
    pub text: Text,
}

/// Where Claude reads what a kept file says: the file itself (a PDF, a text, an image), its
/// text written beside it (an Office file), or nowhere, and why (an Office file whose text
/// couldn't be taken out).
#[derive(Debug, Clone, PartialEq)]
pub enum Text {
    Itself,
    Beside(PathBuf),
    Unreadable(String),
}

/// Where an Office file's text is written: beside it, its name with ".txt" after it.
///
///   /k/chats/c1/m1/Q3 deck.pptx → /k/chats/c1/m1/Q3 deck.pptx.txt
pub fn text_path(path: &Path) -> PathBuf {
    let mut named = path.as_os_str().to_owned();
    named.push(".txt");
    PathBuf::from(named)
}

/// What the agent is told of the files a message came with, after its text: each by the place
/// its text names it by, with its name, type, size and where to read it (an Office file's text,
/// beside it); nothing for none.
///
///   "The files I sent, which my message names by place (file:0, file:1…); read each with Read:
///    - file:0 \"Q3 deck.pdf\" (application/pdf, 471 KB): /k/chats/c1/m1/Q3 deck.pdf
///    - file:1 \"Plan.docx\" (…, 20 KB): /k/…/Plan.docx; its text: /k/…/Plan.docx.txt"
pub fn files_named(files: &[Filed]) -> Option<String> {
    if files.is_empty() {
        return None;
    }
    let lines: Vec<String> = files
        .iter()
        .enumerate()
        .map(|(place, kept)| {
            let file = &kept.file;
            format!(
                "- file:{place} \"{}\" ({}, {}): {}{}",
                file.name,
                file.media_type,
                size_of(file.bytes),
                kept.path.display(),
                where_said(&kept.text)
            )
        })
        .collect();
    Some(format!(
        "The files I sent, which my message names by place (file:0, file:1…); read each with \
         Read:\n{}",
        lines.join("\n")
    ))
}

/// What follows a file's line, telling where its text is when it isn't the file itself.
///
///   Itself → ""; Beside(/k/Plan.docx.txt) → "; its text: /k/Plan.docx.txt";
///   Unreadable("it has no word/document.xml") → "; its text could not be taken out: it has no …"
fn where_said(text: &Text) -> String {
    match text {
        Text::Itself => String::new(),
        Text::Beside(path) => format!("; its text: {}", path.display()),
        Text::Unreadable(why) => format!("; its text could not be taken out: {why}"),
    }
}

/// A file's size, in whole kilobytes under a megabyte, else in megabytes to a tenth.
///
///   482113 → "471 KB" (482113 / 1024 = 470.8, rounded); 3_500_000 → "3.3 MB"; 10 → "1 KB"
fn size_of(bytes: i64) -> String {
    const KB: f64 = 1024.0;
    let bytes = bytes as f64;
    if bytes < KB * KB {
        return format!("{} KB", (bytes / KB).round().max(1.0));
    }
    format!("{:.1} MB", bytes / (KB * KB))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, data: &str) -> FileToSend {
        FileToSend {
            name: name.to_string(),
            media_type: "application/pdf".to_string(),
            data: data.to_string(),
        }
    }

    #[test]
    fn decodes_the_files_sent_and_refuses_what_wont_do() {
        // "%PDF-1.4", 8 bytes.
        let deck = "JVBERi0xLjQ=";

        assert_eq!(
            decoded(&[file("Q3 deck.pdf", deck)]).unwrap(),
            [b"%PDF-1.4".to_vec()]
        );
        assert!(
            decoded(&[file("notes/q3.md", deck)])
                .unwrap_err()
                .contains("names a folder")
        );
        assert!(decoded(&[file("..", deck)]).is_err());
        assert!(decoded(&[file("q3.pdf", "not base64!")]).is_err());
        assert!(decoded(&[file("empty.pdf", "")]).is_err());
        let many: Vec<FileToSend> = (0..11).map(|_| file("a.pdf", deck)).collect();
        assert_eq!(
            decoded(&many).unwrap_err(),
            "a message carries at most 10 files"
        );
    }

    #[test]
    fn writes_each_file_under_its_chat_and_message() {
        assert_eq!(
            path_of(Path::new("/k"), "c1", "m1", "Q3 deck.pdf"),
            Path::new("/k/chats/c1/m1/Q3 deck.pdf")
        );
    }

    #[test]
    fn tells_the_agent_each_file_by_its_place() {
        let sent = SentFile {
            id: "f1".to_string(),
            name: "Q3 deck.pdf".to_string(),
            media_type: "application/pdf".to_string(),
            bytes: 482_113,
        };
        let plan = SentFile {
            id: "f2".to_string(),
            name: "Plan.docx".to_string(),
            media_type: "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
                .to_string(),
            bytes: 20_000,
        };
        let told = files_named(&[
            Filed {
                file: sent,
                path: PathBuf::from("/k/chats/c1/m1/Q3 deck.pdf"),
                text: Text::Itself,
            },
            Filed {
                file: plan,
                path: PathBuf::from("/k/Plan.docx"),
                text: Text::Beside(text_path(Path::new("/k/Plan.docx"))),
            },
        ])
        .unwrap();

        assert!(told.contains(
            "- file:0 \"Q3 deck.pdf\" (application/pdf, 471 KB): /k/chats/c1/m1/Q3 deck.pdf\n"
        ));
        assert!(told.ends_with(": /k/Plan.docx; its text: /k/Plan.docx.txt"));
        assert_eq!(files_named(&[]), None);
        assert_eq!(size_of(3_500_000), "3.3 MB");
        assert_eq!(size_of(10), "1 KB");
    }
}

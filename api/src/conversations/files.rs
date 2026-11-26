//! The files sent in the org's conversations (routes.rs, docs/chat.md §3), their bytes in R2:
//! uploaded first by a member of the conversation, then attached to the message they write with
//! it (messages.rs), and read back by anyone who sees the conversation.
//!
//! ```text
//! POST /v1/orgs/<org>/conversations/<id>/files?name=plan.pdf   the bytes, their Content-Type
//!                                                              → 201 MessageFile
//! GET  /v1/orgs/<org>/conversations/<id>/files/<file>          the bytes, with their type
//! ```

use worker::{Headers, HttpMetadata, Request, Response};
use xsocial_core::conversations::message::MessageFile;
use xsocial_core::ids::{MessageFileId, OrgId};

use super::conversation::{ConversationPath, enter_conversation};
use super::rules::{check_file_size, check_writing, clean_file_name};
use crate::Call;
use crate::http::{self, Refusal};
use crate::models::conversations::files::NewConversationFile;
use crate::random;

/// The org, conversation and file a route's path names: `acme`, `c1` and `f1` in
/// `/v1/orgs/acme/conversations/c1/files/f1`.
pub struct FilePath<'a> {
    pub org: &'a str,
    pub conversation: &'a str,
    pub file: &'a str,
}

/// The type a file is stored with when its upload names none: bytes of no known kind.
const UNKNOWN_MEDIA_TYPE: &str = "application/octet-stream";

/// Builds where a file's bytes are in R2: `orgs/<org>/conversations/<conversation>/<file>`.
fn build_file_key(org: &OrgId, conversation: &str, file: &MessageFileId) -> String {
    format!("orgs/{org}/conversations/{conversation}/{file}")
}

/// `POST /v1/orgs/<org>/conversations/<id>/files?name=`: uploads a file's bytes for a message
/// to come, by one of the conversation's members; a 400 for a name that won't do, or bytes that
/// are none or over 10 MB. Its bytes go first, then the row saying they are there.
pub async fn upload_file(
    path: &ConversationPath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = enter_conversation(path, request, call).await?;
    let uploader = &entered.chat_member.member;
    check_writing(&entered.conversation, uploader)?;
    let typed_name = http::query(request, "name")?.unwrap_or_default();
    let name = clean_file_name(&typed_name)?;
    let media_type = request
        .headers()
        .get("Content-Type")?
        .filter(|media_type| !media_type.trim().is_empty())
        .unwrap_or_else(|| UNKNOWN_MEDIA_TYPE.to_string());
    let bytes = request.bytes().await?;
    check_file_size(bytes.len())?;

    let file_id = MessageFileId::parse(&random::id()?)
        .ok_or_else(|| Refusal::internal("a new file's id is empty"))?;
    let size = bytes.len();
    let org = &entered.chat_member.org;
    call.files
        .put(build_file_key(org, path.conversation, &file_id), bytes)
        .http_metadata(HttpMetadata {
            content_type: Some(media_type.clone()),
            ..HttpMetadata::default()
        })
        .execute()
        .await?;
    call.db
        .conversation_files()
        .add_file(
            &NewConversationFile {
                conversation: &entered.build_org_conversation(),
                id: &file_id,
                uploader,
                name: &name,
                media_type: &media_type,
                size,
            },
            call.now,
        )
        .await?;
    Ok(http::json(
        201,
        &MessageFile {
            id: file_id,
            name,
            media_type,
            size: u64::try_from(size).unwrap_or(u64::MAX),
        },
    )?)
}

/// `GET /v1/orgs/<org>/conversations/<id>/files/<file>`: a file's bytes, with its type and name,
/// for anyone who sees the conversation; a 404 for one not sent in it, or not sent yet by
/// someone else (an upload is its uploader's alone until they send it).
pub async fn download_file(
    path: &FilePath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let conversation_path = ConversationPath {
        org: path.org,
        conversation: path.conversation,
    };
    let entered = enter_conversation(&conversation_path, request, call).await?;
    let file_id = MessageFileId::parse(path.file).ok_or_else(Refusal::not_found)?;
    let org = &entered.chat_member.org;
    let stored = call
        .db
        .conversation_files()
        .read_file(org, &file_id)
        .await?
        .filter(|stored| stored.conversation == entered.conversation.id)
        .filter(|stored| {
            stored.message.is_some() || stored.uploaded_by == entered.chat_member.member
        })
        .ok_or_else(Refusal::not_found)?;
    let object = call
        .files
        .get(build_file_key(org, path.conversation, &file_id))
        .execute()
        .await?
        .ok_or_else(Refusal::not_found)?;
    let body = object
        .body()
        .ok_or_else(|| Refusal::internal(format!("file {file_id} has no body")))?;
    let headers = Headers::new();
    headers.set("Content-Type", &stored.media_type)?;
    headers.set(
        "Content-Disposition",
        &format!(
            "attachment; filename*=UTF-8''{}",
            encode_header_name(&stored.name)
        ),
    )?;
    Ok(Response::from_body(body.response_body()?)?.with_headers(headers))
}

/// Encodes a file's name for a header, which takes ASCII alone (RFC 5987's `filename*`): its
/// letters, digits and `-._~` as they are, every other byte as `%` and two hex digits.
///
///   "plan.pdf" → "plan.pdf"; "Q3 deck.pdf" → "Q3%20deck.pdf"; "خطة.pdf" → "%D8%AE%D8%B7%D8%A9.pdf"
fn encode_header_name(name: &str) -> String {
    name.bytes()
        .map(|byte| {
            let is_kept = byte.is_ascii_alphanumeric() || b"-._~".contains(&byte);
            if is_kept {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_a_name_as_ascii_for_its_header() {
        assert_eq!(encode_header_name("plan.pdf"), "plan.pdf");
        assert_eq!(encode_header_name("Q3 deck.pdf"), "Q3%20deck.pdf");
        assert_eq!(encode_header_name("خطة.pdf"), "%D8%AE%D8%B7%D8%A9.pdf");
        assert_eq!(encode_header_name("a\"b"), "a%22b");
    }
}

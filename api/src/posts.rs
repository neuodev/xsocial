//! Where the org's publications live, for the routes (src/publications.rs): its Publora, or, for
//! an org developing with the pretend Publora (0016, src/mock.rs), the pretend posts the API keeps
//! itself in D1 (`mock_publications`), answered in Publora's words so the routes read both alike.
//!
//! Every refusal is a [`Refusal`] already in words for the member: Publora's own (a post that
//! went out can't be changed: 400; one going out now: 409) passed on as such, anything else of
//! Publora's a 502.

use futures_util::future::join;
use xsocial_core::publications::{ListedPosts, Pagination, PostGroup};

use crate::Call;
use crate::http::{Refusal, sentence};
use crate::ids::parse_org_id;
use crate::models::Db;
use crate::models::publications::MockFile;
use crate::publora::{self, NewPost, PostChange, Publora, Sending, Span, Upload};
use crate::random;

/// The org's publications: in its Publora, or the pretend Publora's, kept by the API.
pub enum Posts<'a> {
    Publora(Publora),
    Pretend { db: &'a Db, org: &'a str, now: i64 },
}

/// Finds where `org`'s publications live.
///
/// - An org developing with the pretend Publora keeps them in the API's own database.
/// - Any other org keeps them in its Publora, reached with its publishing key.
/// - An org with no Publora key yet is refused with a 409, until an admin saves one.
pub async fn posts_of<'a>(call: &'a Call<'a>, org: &'a str) -> Result<Posts<'a>, Refusal> {
    // The org's settings (whether it uses the pretend Publora) and its key are read at the same
    // time. The key, and any error reading it, only matter when the org uses the real Publora.
    let publisher = call.publisher();
    let org_id = parse_org_id(org)?;
    let (org_settings, publishing_key) =
        join(call.db.settings().read_org(&org_id), publisher.key(org)).await;
    if org_settings?.mock_publora {
        return Ok(Posts::Pretend {
            db: call.db,
            org,
            now: call.now,
        });
    }
    let saved_key = publishing_key?.ok_or_else(|| {
        Refusal::new(
            409,
            "The org has no Publora key yet: an admin saves it in Settings.",
        )
    })?;
    Ok(Posts::Publora(Publora::new(&call.publora_url, saved_key)))
}

/// A refusal of Publora's about a publication, in words: what it refused as a request (400, 409)
/// passed on, the rest (its key, its being down) as Publora's failing, 502.
///
/// | Publora answered          | we answer |
/// | ------------------------- | --------- |
/// | 400 `POST_NOT_EDITABLE`   | 400       |
/// | 403 its plan's limits     | 400       |
/// | 409 publishing            | 409       |
/// | 401 the key               | 502       |
/// | no answer                 | 502       |
pub(crate) fn refused(error: publora::Error) -> Refusal {
    let status = match &error {
        publora::Error::Status {
            code: 400 | 403, ..
        } => 400,
        publora::Error::Status { code: 409, .. } => 409,
        _ => 502,
    };
    Refusal::new(status, sentence(&error.for_posts()))
}

impl Posts<'_> {
    /// Drafts `post`; its id.
    pub async fn create(&self, post: &NewPost<'_>) -> Result<String, Refusal> {
        match self {
            Posts::Publora(publora) => publora.create_post(post).await.map_err(refused),
            Posts::Pretend { db, org, now } => {
                let id = random::id()?;
                db.mock_publications()
                    .create(
                        org,
                        &id,
                        post.content,
                        post.platforms,
                        post.first_comment,
                        *now,
                    )
                    .await?;
                Ok(id)
            }
        }
    }

    /// The publication `id`, in Publora's words; `None` for none of that id.
    pub async fn get(&self, id: &str) -> Result<Option<PostGroup>, Refusal> {
        match self {
            Posts::Publora(publora) => publora.get_post(id).await.map_err(refused),
            // What came due goes out first, as Publora's scheduler would have sent it.
            Posts::Pretend { db, org, now } => {
                let pretend = db.mock_publications();
                pretend.publish_due(org, *now).await?;
                Ok(pretend.get(org, id).await?)
            }
        }
    }

    /// A page of publications, `limit` from the `page`th (1 the first), of `status` (Publora's
    /// word) when given, timed within `span` when given; the scheduled soonest first, any other
    /// the latest made first.
    pub async fn list(
        &self,
        status: Option<&str>,
        (page, limit): (u32, u32),
        span: Option<&Span>,
    ) -> Result<ListedPosts, Refusal> {
        match self {
            Posts::Publora(publora) => publora
                .list_posts(status, (page, limit), span)
                .await
                .map_err(refused),
            Posts::Pretend { db, org, now } => {
                let pretend = db.mock_publications();
                pretend.publish_due(org, *now).await?;
                let (posts, pagination): (_, Pagination) =
                    pretend.list(org, status, (page, limit), span).await?;
                Ok(ListedPosts { posts, pagination })
            }
        }
    }

    /// Changes the publication `id` as `change` says; a 404 for none of that id.
    pub async fn update(&self, id: &str, change: &PostChange<'_>) -> Result<(), Refusal> {
        match self {
            Posts::Publora(publora) => publora.update_post(id, change).await.map_err(|error| {
                if error.is_missing() {
                    return Refusal::not_found();
                }
                refused(error)
            }),
            Posts::Pretend { db, org, now } => {
                let found = db
                    .mock_publications()
                    .update(
                        org,
                        id,
                        change.content,
                        change.platforms,
                        change.first_comment,
                        *now,
                    )
                    .await?;
                if !found {
                    return Err(Refusal::not_found());
                }
                Ok(())
            }
        }
    }

    /// Sends the publication `id` as `sending` says: scheduled at a time, out now, or back to a
    /// draft; a 404 for none of that id. The pretend Publora publishes at once for `Now`, and
    /// when the time comes for `At` (models/publications.rs, `publish_due`).
    pub async fn send(&self, id: &str, sending: Sending) -> Result<(), Refusal> {
        match self {
            Posts::Publora(_) => {
                let change = PostChange {
                    sending: Some(sending),
                    ..PostChange::default()
                };
                self.update(id, &change).await
            }
            Posts::Pretend { db, org, now } => {
                if !db.mock_publications().send(org, id, &sending, *now).await? {
                    return Err(Refusal::not_found());
                }
                Ok(())
            }
        }
    }

    /// Deletes the publication `id`; false for none of that id.
    pub async fn delete(&self, id: &str) -> Result<bool, Refusal> {
        match self {
            Posts::Publora(publora) => publora.delete_post(id).await.map_err(refused),
            Posts::Pretend { db, org, .. } => Ok(db.mock_publications().remove(org, id).await?),
        }
    }

    /// Puts `upload` (of Publora's kind `kind`: "image", "video", "document") into the
    /// publication `id`; the medium's id.
    pub async fn upload(
        &self,
        id: &str,
        upload: Upload<'_>,
        kind: &str,
    ) -> Result<String, Refusal> {
        match self {
            Posts::Publora(publora) => publora.upload(id, upload).await.map_err(refused),
            Posts::Pretend { db, org, now } => {
                let media_id = random::id()?;
                let file = MockFile {
                    name: upload.name,
                    mime: upload.mime,
                    kind: Some(kind),
                };
                let found = db
                    .mock_publications()
                    .attach(org, id, &media_id, &file, *now)
                    .await?;
                if !found {
                    return Err(Refusal::not_found());
                }
                Ok(media_id)
            }
        }
    }

    /// Takes the medium `media_id` off its publication; false for none of that id.
    pub async fn remove_medium(&self, media_id: &str) -> Result<bool, Refusal> {
        match self {
            Posts::Publora(publora) => publora.remove_medium(media_id).await.map_err(refused),
            Posts::Pretend { db, org, now } => {
                Ok(db.mock_publications().detach(org, media_id, *now).await?)
            }
        }
    }
}

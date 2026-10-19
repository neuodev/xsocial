//! The posts the user saved as references for their own, one [`Ref`] per post, as the Chrome
//! extension's panel showed them beside a LinkedIn page that lists posts. The schema is
//! migrations/0051_refs.sql.

use rusqlite::{OptionalExtension, Row, params};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::db::{Database, new_id, now};

/// What a post shows besides its text, as the page showed it. In JSON, by its `kind`:
///
/// ```json
/// { "kind": "image", "url": "https://media.licdn.com/…", "alt": "graphical user interface" }
/// { "kind": "video", "coverUrl": "https://media.licdn.com/…" }
/// { "kind": "document", "title": "Swipe" }
/// ```
///
/// LinkedIn's image links are signed and stop working after a few weeks, so an old ref's
/// images may no longer load.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Media {
    /// A photo; `alt` is LinkedIn's description of it, when it gives one.
    Image { url: String, alt: Option<String> },
    /// A video, by its cover; null when the page had not drawn it yet.
    Video { cover_url: Option<String> },
    /// A document (a carousel of pages), by its title; null when it shows none.
    Document { title: Option<String> },
}

/// Who wrote a post, as the page names them; any of it unknown. In JSON:
///
/// ```json
/// { "name": "Recruitera", "url": "https://www.linkedin.com/company/recruitera-ai/posts",
///   "pictureUrl": "https://media.licdn.com/…", "headline": "5,818 followers" }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Author {
    pub name: Option<String>,
    /// Their profile or company page.
    pub url: Option<String>,
    pub picture_url: Option<String>,
    /// The line under their name: a person's headline, a company's followers.
    pub headline: Option<String>,
}

/// How many reacted, commented and reposted, as the page counted them; each null when it showed
/// no count (LinkedIn hides a zero).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Counts {
    pub reactions: Option<i64>,
    pub comments: Option<i64>,
    pub reposts: Option<i64>,
}

/// About when a post was posted, as precise as the page said it: "2d" read at 10:00 is
/// `{ at: two days before 10:00, precision: 86400000 }` (a day), in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Posted {
    pub at: i64,
    pub precision: i64,
}

/// A post as a LinkedIn page shows it, to save as a ref. In JSON:
///
/// ```json
/// { "urn": "urn:li:activity:7517177661505503232",
///   "url": "https://www.linkedin.com/feed/update/urn:li:activity:7517177661505503232/",
///   "author": { "name": "Recruitera", "url": "…", "pictureUrl": "…", "headline": "5,818 followers" },
///   "context": null, "text": "So, have you checked us out yet? 👀\n\nYour recruitment hub…",
///   "media": [{ "kind": "image", "url": "…", "alt": "graphical user interface, application" }],
///   "counts": { "reactions": 6, "comments": null, "reposts": 1 },
///   "posted": { "at": 1792071206994, "precision": 86400000 },
///   "pageUrl": "https://www.linkedin.com/company/recruitera-ai/posts/" }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Post {
    /// The post: "urn:li:activity:7517177661505503232".
    pub urn: String,
    /// Its own page on LinkedIn.
    pub url: String,
    pub author: Author,
    /// Why the page showed it, as the line above it says: "Recruitera reposted this".
    pub context: Option<String>,
    /// Its words, lines kept.
    pub text: Option<String>,
    pub media: Vec<Media>,
    pub counts: Counts,
    pub posted: Option<Posted>,
    /// The page it was saved from.
    pub page_url: String,
}

/// A saved post, as stored: the post as the page last showed it, the user's note on it, and when
/// they saved it. In JSON, the post's fields beside these:
///
/// ```json
/// { "id": "…", "urn": "urn:li:activity:…", …, "note": "Open with a question, like this.",
///   "createdAt": 1792200000000, "updatedAt": 1792200000000 }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Ref {
    pub id: String,
    #[serde(flatten)]
    pub post: Post,
    /// The user's own note on it: why they saved it, what to take from it. `None` until they
    /// write one.
    pub note: Option<String>,
    /// When the user first saved it.
    pub created_at: i64,
    /// When a page last showed it to them, saved again.
    pub updated_at: i64,
}

impl Ref {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        let posted_at: Option<i64> = row.get("posted_at")?;
        let precision: Option<i64> = row.get("precision")?;
        Ok(Self {
            id: row.get("id")?,
            post: Post {
                urn: row.get("urn")?,
                url: row.get("url")?,
                author: Author {
                    name: row.get("author_name")?,
                    url: row.get("author_url")?,
                    picture_url: row.get("author_picture_url")?,
                    headline: row.get("author_headline")?,
                },
                context: row.get("context")?,
                text: row.get("text")?,
                media: media(row)?,
                counts: Counts {
                    reactions: row.get("reactions")?,
                    comments: row.get("comments")?,
                    reposts: row.get("reposts")?,
                },
                // The table's CHECK keeps the two together.
                posted: posted_at
                    .zip(precision)
                    .map(|(at, precision)| Posted { at, precision }),
                page_url: row.get("page_url")?,
            },
            note: row.get("note")?,
            created_at: row.get("created_at")?,
            updated_at: row.get("updated_at")?,
        })
    }
}

// A ref's media, from its JSON column. The column's CHECK keeps it a JSON array, so anything
// that does not read as media would be a bug in `save`: it fails the read rather than showing
// none.
fn media(row: &Row) -> rusqlite::Result<Vec<Media>> {
    let json: String = row.get("media")?;
    serde_json::from_str(&json).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
    })
}

pub struct Refs<'a> {
    db: &'a Database,
}

impl<'a> Refs<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Saves a post as a ref, or, saved already (by its URN), brings it up to date with what the
    /// page shows now; returns the ref. What the page shows replaces what was kept, but what it
    /// does not show (a field it leaves null, media it shows none of) keeps what an earlier page
    /// showed, and the ref keeps when it was first saved:
    ///
    /// | kept                          | page shows now                 | after                          |
    /// | ----------------------------- | ------------------------------ | ------------------------------ |
    /// | nothing                       | 6 reactions, an image          | 6 reactions, the image         |
    /// | 6 reactions, an image         | 9 reactions, an image          | 9 reactions, the image         |
    /// | 6 reactions, an image         | no count, no media (not drawn) | 6 reactions, the image         |
    ///
    /// Fails, saving nothing, for a URN that is not LinkedIn's or a precision that is not
    /// positive (the table's CHECKs).
    pub fn save(&self, post: &Post) -> rusqlite::Result<Ref> {
        let media = serde_json::to_string(&post.media)
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
        let at = now();
        self.db.connection().query_row(
            "INSERT INTO refs
                 (id, urn, url, author_name, author_url, author_picture_url, author_headline,
                  context, text, media, reactions, comments, reposts, posted_at, precision,
                  page_url, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
                     ?17)
             ON CONFLICT (urn) DO UPDATE SET
                 url = excluded.url,
                 author_name = coalesce(excluded.author_name, author_name),
                 author_url = coalesce(excluded.author_url, author_url),
                 author_picture_url = coalesce(excluded.author_picture_url, author_picture_url),
                 author_headline = coalesce(excluded.author_headline, author_headline),
                 context = coalesce(excluded.context, context),
                 text = coalesce(excluded.text, text),
                 media = CASE WHEN json_array_length(excluded.media) > 0
                              THEN excluded.media ELSE media END,
                 reactions = coalesce(excluded.reactions, reactions),
                 comments = coalesce(excluded.comments, comments),
                 reposts = coalesce(excluded.reposts, reposts),
                 posted_at = coalesce(excluded.posted_at, posted_at),
                 precision = CASE WHEN excluded.posted_at IS NULL
                                  THEN precision ELSE excluded.precision END,
                 page_url = excluded.page_url,
                 updated_at = excluded.updated_at
             RETURNING *",
            params![
                new_id(),
                post.urn,
                post.url,
                post.author.name,
                post.author.url,
                post.author.picture_url,
                post.author.headline,
                post.context,
                post.text,
                media,
                post.counts.reactions,
                post.counts.comments,
                post.counts.reposts,
                post.posted.map(|posted| posted.at),
                post.posted.map(|posted| posted.precision),
                post.page_url,
                at,
            ],
            Ref::from_row,
        )
    }

    /// Every ref, the latest saved first.
    pub fn list(&self) -> rusqlite::Result<Vec<Ref>> {
        let connection = self.db.connection();
        let mut statement =
            connection.prepare("SELECT * FROM refs ORDER BY created_at DESC, rowid DESC")?;
        let rows = statement.query_map([], Ref::from_row)?;
        rows.collect()
    }

    /// The refs among these posts, by their URNs, in no particular order; none for posts never
    /// saved.
    pub fn among(&self, urns: &[String]) -> rusqlite::Result<Vec<Ref>> {
        let urns = serde_json::to_string(urns)
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
        let connection = self.db.connection();
        let mut statement = connection
            .prepare("SELECT * FROM refs WHERE urn IN (SELECT value FROM json_each(?1))")?;
        let rows = statement.query_map([urns], Ref::from_row)?;
        rows.collect()
    }

    /// Writes the user's note on a ref, replacing any before it; `None` takes it off. Returns the
    /// ref, or `None` for an unknown id. When a page last showed the post (`updated_at`) is left
    /// as it was: a note is not a new showing. Fails for an empty note (the table's CHECK).
    pub fn set_note(&self, id: &str, note: Option<&str>) -> rusqlite::Result<Option<Ref>> {
        self.db
            .connection()
            .query_row(
                "UPDATE refs SET note = ?2 WHERE id = ?1 RETURNING *",
                params![id, note],
                Ref::from_row,
            )
            .optional()
    }

    /// Forgets a ref; false when there was none by that id.
    pub fn remove(&self, id: &str) -> rusqlite::Result<bool> {
        let removed = self
            .db
            .connection()
            .execute("DELETE FROM refs WHERE id = ?1", [id])?;
        Ok(removed > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 24 * 60 * 60 * 1000;

    // A post as the company posts page shows it (tmp capture of Recruitera's page).
    fn post(urn: &str) -> Post {
        Post {
            urn: urn.to_string(),
            url: format!("https://www.linkedin.com/feed/update/{urn}/"),
            author: Author {
                name: Some("Recruitera".to_string()),
                url: Some("https://www.linkedin.com/company/recruitera-ai/posts".to_string()),
                picture_url: Some("https://media.licdn.com/logo".to_string()),
                headline: Some("5,818 followers".to_string()),
            },
            context: None,
            text: Some("So, have you checked us out yet? 👀\n\nExplore Recruitera today!".into()),
            media: vec![Media::Image {
                url: "https://media.licdn.com/image".to_string(),
                alt: Some("graphical user interface, application".to_string()),
            }],
            counts: Counts {
                reactions: Some(6),
                comments: None,
                reposts: Some(1),
            },
            posted: Some(Posted {
                at: 1_792_000_000_000 - 2 * DAY,
                precision: DAY,
            }),
            page_url: "https://www.linkedin.com/company/recruitera-ai/posts/".to_string(),
        }
    }

    #[test]
    fn saves_a_post_and_reads_it_back_whole() {
        let db = Database::open_in_memory().unwrap();
        let shown = post("urn:li:activity:7517177661505503232");

        let saved = db.refs().save(&shown).unwrap();

        assert_eq!(saved.post, shown);
        assert_eq!(saved.created_at, saved.updated_at);
        assert_eq!(db.refs().list().unwrap(), [saved]);
    }

    #[test]
    fn saving_again_updates_the_ref_and_keeps_what_the_page_no_longer_shows() {
        let db = Database::open_in_memory().unwrap();
        let first = db
            .refs()
            .save(&post("urn:li:activity:7517177661505503232"))
            .unwrap();

        // A later page: more reactions, but the image and the time not drawn yet.
        let later = Post {
            media: Vec::new(),
            counts: Counts {
                reactions: Some(9),
                comments: Some(2),
                reposts: None,
            },
            posted: None,
            ..post("urn:li:activity:7517177661505503232")
        };
        let again = db.refs().save(&later).unwrap();

        assert_eq!(again.id, first.id);
        assert_eq!(again.created_at, first.created_at);
        assert_eq!(
            again.post.counts,
            Counts {
                reactions: Some(9),
                comments: Some(2),
                reposts: Some(1),
            }
        );
        assert_eq!(again.post.media, first.post.media);
        assert_eq!(again.post.posted, first.post.posted);
        assert_eq!(db.refs().list().unwrap().len(), 1);
    }

    #[test]
    fn keeps_the_users_note_when_the_post_is_saved_again() {
        let db = Database::open_in_memory().unwrap();
        let saved = db.refs().save(&post("urn:li:activity:1")).unwrap();
        assert_eq!(saved.note, None);

        let noted = db
            .refs()
            .set_note(&saved.id, Some("Open with a question, like this."))
            .unwrap()
            .unwrap();
        let again = db.refs().save(&post("urn:li:activity:1")).unwrap();

        assert_eq!(
            noted.note.as_deref(),
            Some("Open with a question, like this.")
        );
        assert_eq!(noted.updated_at, saved.updated_at);
        assert_eq!(again.note, noted.note);
        let cleared = db.refs().set_note(&saved.id, None).unwrap().unwrap();
        assert_eq!(cleared.note, None);
        assert_eq!(db.refs().set_note("nope", Some("Hi")).unwrap(), None);
        assert!(db.refs().set_note(&saved.id, Some("")).is_err());
    }

    #[test]
    fn lists_the_latest_saved_first_and_finds_those_among_a_page() {
        let db = Database::open_in_memory().unwrap();
        let older = db.refs().save(&post("urn:li:activity:1")).unwrap();
        let newer = db.refs().save(&post("urn:li:activity:2")).unwrap();

        let urns: Vec<String> = db
            .refs()
            .list()
            .unwrap()
            .into_iter()
            .map(|saved| saved.post.urn)
            .collect();
        assert_eq!(urns, [newer.post.urn.clone(), older.post.urn.clone()]);

        let shown = ["urn:li:activity:2".to_string(), "urn:li:activity:3".into()];
        assert_eq!(db.refs().among(&shown).unwrap(), [newer]);
        assert!(db.refs().among(&[]).unwrap().is_empty());
    }

    #[test]
    fn removes_a_ref_once() {
        let db = Database::open_in_memory().unwrap();
        let saved = db.refs().save(&post("urn:li:activity:1")).unwrap();

        assert!(db.refs().remove(&saved.id).unwrap());
        assert!(!db.refs().remove(&saved.id).unwrap());
        assert!(db.refs().list().unwrap().is_empty());
    }

    #[test]
    fn saves_nothing_for_a_urn_not_linkedins_or_no_precision() {
        let db = Database::open_in_memory().unwrap();
        let no_precision = Post {
            posted: Some(Posted {
                at: 1,
                precision: 0,
            }),
            ..post("urn:li:activity:1")
        };

        assert!(db.refs().save(&post("7517177661505503232")).is_err());
        assert!(db.refs().save(&no_precision).is_err());
        assert!(db.refs().list().unwrap().is_empty());
    }

    #[test]
    fn reads_media_by_its_kind_and_refuses_an_unknown_one() {
        let video: Media =
            serde_json::from_str(r#"{"kind":"video","coverUrl":"https://media.licdn.com/c"}"#)
                .unwrap();
        assert_eq!(
            video,
            Media::Video {
                cover_url: Some("https://media.licdn.com/c".to_string())
            }
        );
        assert!(serde_json::from_str::<Media>(r#"{"kind":"poll"}"#).is_err());
        assert!(
            serde_json::from_str::<Media>(r#"{"kind":"document","title":"Swipe","pages":3}"#)
                .is_err()
        );
    }
}

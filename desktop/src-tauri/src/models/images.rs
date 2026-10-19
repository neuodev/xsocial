//! The images the user sent the agent with chat messages (`models::messages`), kept so the chat
//! shows them again. A message lists its images by id and type ([`Attached`]); their bytes are
//! read one at a time ([`Images::get`]), as the chat shows each, rather than with every read of
//! the chat.

use rusqlite::{OptionalExtension, params};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::db::{Database, new_id};

/// An image as its message lists it: which one, and its type, without its bytes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Attached {
    pub id: String,
    /// "image/jpeg", "image/png", "image/gif" or "image/webp".
    pub media_type: String,
}

/// An image with its bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    /// "image/jpeg", "image/png", "image/gif" or "image/webp"; the table refuses any other.
    pub media_type: String,
    pub data: Vec<u8>,
}

pub struct Images<'a> {
    db: &'a Database,
}

impl<'a> Images<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Keeps a message's images, in the order given, all or none; returns them as the message
    /// lists them.
    pub fn add(&self, message_id: &str, images: &[Image]) -> rusqlite::Result<Vec<Attached>> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        let mut attached = Vec::new();
        {
            let mut insert = transaction.prepare(
                "INSERT INTO message_images (id, message_id, position, media_type, data)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            // Counted as SQLite's integers are, from 0.
            for (position, image) in (0_i64..).zip(images) {
                let id = new_id();
                insert.execute(params![
                    id,
                    message_id,
                    position,
                    image.media_type,
                    image.data
                ])?;
                attached.push(Attached {
                    id,
                    media_type: image.media_type.clone(),
                });
            }
        }
        transaction.commit()?;
        Ok(attached)
    }

    /// One image with its bytes; `None` for an unknown id.
    pub fn get(&self, id: &str) -> rusqlite::Result<Option<Image>> {
        self.db
            .connection()
            .query_row(
                "SELECT media_type, data FROM message_images WHERE id = ?1",
                [id],
                |row| {
                    Ok(Image {
                        media_type: row.get("media_type")?,
                        data: row.get("data")?,
                    })
                },
            )
            .optional()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::messages::Role;

    fn image(media_type: &str, data: &[u8]) -> Image {
        Image {
            media_type: media_type.to_string(),
            data: data.to_vec(),
        }
    }

    #[test]
    fn keeps_a_messages_images_in_order_and_reads_each_back() {
        let db = Database::open_in_memory().unwrap();
        let chat = db.chats().start().unwrap().id;
        let message = db
            .messages()
            .add(&chat, Role::User, "What is in these?")
            .unwrap()
            .unwrap();

        db.images()
            .add(
                &message.id,
                &[image("image/png", b"first"), image("image/jpeg", b"second")],
            )
            .unwrap();

        let listed = db.messages().for_chat(&chat).unwrap().pop().unwrap().images;
        let types: Vec<&str> = listed.iter().map(|it| it.media_type.as_str()).collect();
        assert_eq!(types, ["image/png", "image/jpeg"]);
        let second = db.images().get(&listed[1].id).unwrap();
        assert_eq!(second, Some(image("image/jpeg", b"second")));
        assert_eq!(db.images().get("nope").unwrap(), None);
    }

    #[test]
    fn refuses_a_type_claude_cannot_read_and_keeps_none_of_the_message() {
        let db = Database::open_in_memory().unwrap();
        let chat = db.chats().start().unwrap().id;
        let message = db.messages().add(&chat, Role::User, "Hi").unwrap().unwrap();

        let refused = db.images().add(
            &message.id,
            &[
                image("image/png", b"fine"),
                image("image/svg+xml", b"<svg/>"),
            ],
        );

        assert!(refused.is_err());
        let listed = db.messages().for_chat(&chat).unwrap().pop().unwrap().images;
        assert!(listed.is_empty());
    }

    #[test]
    fn deleting_a_chat_deletes_its_images() {
        let db = Database::open_in_memory().unwrap();
        let chat = db.chats().start().unwrap().id;
        let message = db.messages().add(&chat, Role::User, "Hi").unwrap().unwrap();
        db.images()
            .add(&message.id, &[image("image/png", b"one")])
            .unwrap();
        let id = db.messages().for_chat(&chat).unwrap()[0].images[0]
            .id
            .clone();

        db.chats().delete(&chat).unwrap();

        assert_eq!(db.images().get(&id).unwrap(), None);
    }
}

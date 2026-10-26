//! What comments on the org's things share (docs/issues.md, §6), an issue's and an idea's alike,
//! each subject keeping its own table: the rules of a comment's text, and of the threads they
//! make, Linear's: a comment opens a thread, the replies to it follow in it, one level deep.

/// The longest comment, in characters, as the tables' CHECKs allow.
pub const MAX_COMMENT: usize = 10_000;

/// A comment's text as it is kept: trimmed, 1 to [`MAX_COMMENT`] characters; why not otherwise.
///
/// | text                | result                                         |
/// | ------------------- | ---------------------------------------------- |
/// | `" Looks good "`    | `Ok("Looks good")`                             |
/// | `"  "`              | "a comment needs a few words"                  |
/// | 10,001 characters   | "a comment is at most 10000 characters"        |
pub fn body_of(text: &str) -> Result<&str, String> {
    let body = text.trim();
    if body.is_empty() {
        return Err("a comment needs a few words".to_string());
    }
    if body.chars().count() > MAX_COMMENT {
        return Err(format!("a comment is at most {MAX_COMMENT} characters"));
    }
    Ok(body)
}

/// The comment a reply answers, as far as a reply needs it: what it is on (its issue, its idea),
/// and the comment it answers itself, if it is a reply.
pub struct Replied<'a> {
    pub subject: &'a str,
    pub parent_id: Option<&'a str>,
}

/// Why `parent` can't be replied to on the subject `subject`, or `None` when it can: it must open
/// a thread on the same subject.
///
/// | parent                         | subject | problem                                    |
/// | ------------------------------ | ------- | ------------------------------------------ |
/// | on i1, opens a thread          | i1      | none                                       |
/// | on i1, a reply (parent c1)     | i1      | "Reply in its thread, to the comment …"    |
/// | on i2                          | i1      | "That comment is on something else."       |
pub fn reply_problem(parent: &Replied<'_>, subject: &str) -> Option<&'static str> {
    if parent.subject != subject {
        return Some("That comment is on something else.");
    }
    if parent.parent_id.is_some() {
        return Some("Reply in its thread, to the comment that opened it, not to a reply.");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_a_comment_of_a_few_words_trimmed() {
        assert_eq!(body_of(" Looks good "), Ok("Looks good"));
        assert_eq!(
            body_of("  \n"),
            Err("a comment needs a few words".to_string())
        );
        assert!(body_of(&"x".repeat(MAX_COMMENT)).is_ok());
        assert!(body_of(&"x".repeat(MAX_COMMENT + 1)).is_err());
    }

    #[test]
    fn replies_to_a_comment_opening_a_thread_on_the_same_subject() {
        let opener = Replied {
            subject: "i1",
            parent_id: None,
        };
        assert_eq!(reply_problem(&opener, "i1"), None);
    }

    #[test]
    fn refuses_a_reply_to_a_reply_or_to_a_comment_on_something_else() {
        let reply = Replied {
            subject: "i1",
            parent_id: Some("c1"),
        };
        assert!(reply_problem(&reply, "i1").is_some_and(|why| why.contains("not to a reply")));

        let elsewhere = Replied {
            subject: "i2",
            parent_id: None,
        };
        assert!(reply_problem(&elsewhere, "i1").is_some_and(|why| why.contains("something else")));
    }
}

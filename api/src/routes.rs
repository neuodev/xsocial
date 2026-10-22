//! Which answer each request gets, decided from its method and path alone. Kept apart from the
//! fetch handler (lib.rs), which only turns an `Answer` into a `Response`, so the routing is
//! tested natively with `cargo test`: a `Response` is a JavaScript object, which only exists
//! inside the Workers runtime.
//!
//! There are no routes yet: every request is answered 404. The account routes come next
//! (docs/cloud.md, stage 4).

use worker::Method;

/// What to answer: a status and a plain-text body.
#[derive(Debug, PartialEq, Eq)]
pub struct Answer {
    pub status: u16,
    pub body: &'static str,
}

impl Answer {
    const fn new(status: u16, body: &'static str) -> Self {
        Self { status, body }
    }
}

/// The answer to `method` on `path`: `GET /anything` → 404 "not found".
pub fn answer(_method: &Method, _path: &str) -> Answer {
    Answer::new(404, "not found")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_404_for_any_path() {
        assert_eq!(answer(&Method::Get, "/"), Answer::new(404, "not found"));
        assert_eq!(answer(&Method::Post, "/health").status, 404);
    }
}

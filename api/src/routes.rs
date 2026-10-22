//! Which answer each request gets, decided from its method and path alone. Kept apart from the
//! fetch handler (lib.rs), which only turns an `Answer` into a `Response`, so the routing is
//! tested natively with `cargo test`: a `Response` is a JavaScript object, which only exists
//! inside the Workers runtime.
//!
//! `GET /health` → 200 "ok", `POST /health` → 405, `GET /x` → 404.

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

/// The answer to `method` on `path`.
pub fn answer(method: &Method, path: &str) -> Answer {
    match path {
        "/health" => health(method),
        _ => Answer::new(404, "not found"),
    }
}

/// Liveness probe for deploy checks and the desktop app's connectivity indicator.
fn health(method: &Method) -> Answer {
    if *method != Method::Get {
        return Answer::new(405, "method not allowed");
    }
    Answer::new(200, "ok")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_the_health_check() {
        assert_eq!(answer(&Method::Get, "/health"), Answer::new(200, "ok"));
    }

    #[test]
    fn refuses_other_methods_on_the_health_check() {
        assert_eq!(answer(&Method::Post, "/health").status, 405);
    }

    #[test]
    fn answers_404_for_unknown_paths() {
        assert_eq!(answer(&Method::Get, "/nope").status, 404);
        assert_eq!(answer(&Method::Get, "/health/").status, 404);
    }
}

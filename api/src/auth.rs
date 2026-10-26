//! Who a request is from: the session its `Authorization: Bearer <token>` header opens
//! (docs/cloud.md, §3). No header, a token no session has, or a session that ended is a 401,
//! the same for all three, so the answer tells nothing about which tokens exist.

use worker::Request;

use crate::http::Refusal;
use crate::models::Db;
use crate::models::members::Role;
use crate::models::sessions::TOUCH_EVERY_MS;
use crate::secrets;

/// The signed-in user of a request, and the session they're signed in with.
#[derive(Debug)]
pub struct Signed {
    pub session: String,
    pub user: String,
    pub email: String,
}

/// The signed-in user of `request` at `now`. Using a session pushes its end back, at most once
/// an hour ([`TOUCH_EVERY_MS`]).
pub async fn signed_in(request: &Request, db: &Db, now: i64) -> Result<Signed, Refusal> {
    let (signed, _) = signed_in_to(request, db, now, None).await?;
    Ok(signed)
}

/// The signed-in user of `request` at `now`, as [`signed_in`], with their role in `org` read in
/// the same query (`None` when they aren't a member): orgs.rs, `enter`, on every route on an
/// org's data.
pub async fn signed_in_to(
    request: &Request,
    db: &Db,
    now: i64,
    org: Option<&str>,
) -> Result<(Signed, Option<Role>), Refusal> {
    let header = request.headers().get("Authorization")?;
    let token = header
        .as_deref()
        .and_then(bearer)
        .ok_or_else(Refusal::signed_out)?;
    let session = db
        .sessions()
        .by_token(&secrets::hash(token), org)
        .await?
        .ok_or_else(Refusal::signed_out)?;
    if session.expires_at <= now {
        return Err(Refusal::signed_out());
    }
    if now - session.used_at >= TOUCH_EVERY_MS {
        db.sessions().touch(&session.id, now).await?;
    }
    let signed = Signed {
        session: session.id,
        user: session.user_id,
        email: session.email,
    };
    Ok((signed, session.role))
}

/// The token of an `Authorization` header: "Bearer q3Z…" → "q3Z…". The scheme's case doesn't
/// matter ("bearer q3Z…" too); anything else, or no token after it, is `None`.
fn bearer(header: &str) -> Option<&str> {
    let (scheme, token) = header.trim().split_once(' ')?;
    let token = token.trim();
    (scheme.eq_ignore_ascii_case("bearer") && !token.is_empty()).then_some(token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_token_of_a_bearer_header() {
        assert_eq!(bearer("Bearer q3Z"), Some("q3Z"));
        assert_eq!(bearer("bearer  q3Z "), Some("q3Z"));
    }

    #[test]
    fn reads_no_token_from_anything_else() {
        for header in ["", "Bearer", "Bearer ", "Basic q3Z", "q3Z"] {
            assert_eq!(bearer(header), None, "{header:?}");
        }
    }
}

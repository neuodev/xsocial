//! Which action a request asks for, decided from its method and path alone, apart from the
//! actions themselves (accounts.rs), so the routing is tested natively with `cargo test`.
//!
//! ```text
//! POST   /v1/accounts           create an account with an invitation code   (no session)
//! POST   /v1/sessions           sign in                                      (no session)
//! GET    /v1/sessions           the user's sessions
//! DELETE /v1/sessions/current   sign out
//! DELETE /v1/sessions/<id>      end one of the user's sessions
//! GET    /v1/me                 who is signed in
//! PUT    /v1/me/password        change one's password
//! ```

use worker::Method;

/// An action of the API.
#[derive(Debug, PartialEq, Eq)]
pub enum Route<'a> {
    CreateAccount,
    SignIn,
    Sessions,
    SignOut,
    EndSession(&'a str),
    Me,
    ChangePassword,
}

/// Where a request goes: an action, or why none.
#[derive(Debug, PartialEq, Eq)]
pub enum Routed<'a> {
    To(Route<'a>),
    /// The path exists, but not with this method: `GET /v1/accounts` → 405.
    MethodNotAllowed,
    /// No such path: `GET /v1/nope`, or `/v1/me/` with its trailing slash → 404.
    NotFound,
}

/// Where `method` on `path` goes. `DELETE /v1/sessions/0d6b…` →
/// `To(EndSession("0d6b…"))`; `PUT /v1/sessions` → `MethodNotAllowed`.
pub fn route<'a>(method: &Method, path: &'a str) -> Routed<'a> {
    // "/v1/sessions/current" → ["v1", "sessions", "current"]; an empty segment (a doubled or
    // trailing slash) matches no route.
    let segments: Vec<&str> = path.split('/').skip(1).collect();

    match segments.as_slice() {
        ["v1", "accounts"] => only(method, Method::Post, Route::CreateAccount),
        ["v1", "sessions"] => match method {
            Method::Post => Routed::To(Route::SignIn),
            Method::Get => Routed::To(Route::Sessions),
            _ => Routed::MethodNotAllowed,
        },
        ["v1", "sessions", "current"] => only(method, Method::Delete, Route::SignOut),
        ["v1", "sessions", id] if !id.is_empty() => {
            only(method, Method::Delete, Route::EndSession(id))
        }
        ["v1", "me"] => only(method, Method::Get, Route::Me),
        ["v1", "me", "password"] => only(method, Method::Put, Route::ChangePassword),
        _ => Routed::NotFound,
    }
}

/// `route` if `method` is the one its path takes, else `MethodNotAllowed`.
fn only<'a>(method: &Method, expected: Method, route: Route<'a>) -> Routed<'a> {
    if *method != expected {
        return Routed::MethodNotAllowed;
    }
    Routed::To(route)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_each_action() {
        let cases = [
            (Method::Post, "/v1/accounts", Route::CreateAccount),
            (Method::Post, "/v1/sessions", Route::SignIn),
            (Method::Get, "/v1/sessions", Route::Sessions),
            (Method::Delete, "/v1/sessions/current", Route::SignOut),
            (Method::Delete, "/v1/sessions/abc", Route::EndSession("abc")),
            (Method::Get, "/v1/me", Route::Me),
            (Method::Put, "/v1/me/password", Route::ChangePassword),
        ];

        for (method, path, expected) in cases {
            assert_eq!(
                route(&method, path),
                Routed::To(expected),
                "{method:?} {path}"
            );
        }
    }

    #[test]
    fn refuses_a_method_its_path_does_not_take() {
        assert_eq!(
            route(&Method::Get, "/v1/accounts"),
            Routed::MethodNotAllowed
        );
        assert_eq!(
            route(&Method::Put, "/v1/sessions"),
            Routed::MethodNotAllowed
        );
        assert_eq!(
            route(&Method::Get, "/v1/sessions/abc"),
            Routed::MethodNotAllowed
        );
    }

    #[test]
    fn finds_nothing_at_other_paths() {
        for path in [
            "/",
            "/v1",
            "/v1/me/",
            "/v1//me",
            "/v1/sessions/",
            "/v2/me",
            "/health",
        ] {
            assert_eq!(route(&Method::Get, path), Routed::NotFound, "{path}");
        }
    }
}

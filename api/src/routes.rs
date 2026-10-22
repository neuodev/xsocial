//! Which action a request asks for, decided from its method and path alone, apart from the
//! actions themselves (accounts.rs, orgs.rs), so the routing is tested natively with
//! `cargo test`.
//!
//! ```text
//! POST   /v1/accounts                         create an account with a code      (no session)
//! POST   /v1/sessions                         sign in                            (no session)
//! GET    /v1/sessions                         the user's sessions
//! DELETE /v1/sessions/current                 sign out
//! DELETE /v1/sessions/<id>                    end one of the user's sessions
//! GET    /v1/me                               who is signed in
//! PUT    /v1/me/password                      change one's password
//!
//! POST   /v1/orgs                             create an org
//! GET    /v1/orgs                             the user's orgs
//! POST   /v1/invitations/accept               join an org with its code
//! GET    /v1/orgs/<org>                       the org
//! GET    /v1/orgs/<org>/members               its members
//! PUT    /v1/orgs/<org>/members/<user>        change a member's role             (admins)
//! DELETE /v1/orgs/<org>/members/<user>        remove a member, or leave
//! POST   /v1/orgs/<org>/invitations           invite: make a code                (admins)
//! GET    /v1/orgs/<org>/invitations           its open invitations               (admins)
//! DELETE /v1/orgs/<org>/invitations/<id>      revoke one                         (admins)
//! ```

use worker::Method;

/// An action of the API, with the ids its path names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route<'a> {
    CreateAccount,
    SignIn,
    Sessions,
    SignOut,
    EndSession(&'a str),
    Me,
    ChangePassword,

    CreateOrg,
    Orgs,
    JoinOrg,
    Org(&'a str),
    Members(&'a str),
    SetRole { org: &'a str, user: &'a str },
    RemoveMember { org: &'a str, user: &'a str },
    Invite(&'a str),
    Invitations(&'a str),
    Revoke { org: &'a str, invitation: &'a str },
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
    // "/v1/sessions/current" → ["v1", "sessions", "current"]. An empty segment (a doubled or
    // trailing slash) is no id, so it matches no route.
    let segments: Vec<&str> = path.split('/').skip(1).collect();
    if segments.iter().any(|segment| segment.is_empty()) {
        return Routed::NotFound;
    }

    let to = |routes: &[(Method, Route<'a>)]| -> Routed<'a> { pick(method, routes) };
    match segments.as_slice() {
        ["v1", "accounts"] => to(&[(Method::Post, Route::CreateAccount)]),
        ["v1", "sessions"] => to(&[
            (Method::Post, Route::SignIn),
            (Method::Get, Route::Sessions),
        ]),
        ["v1", "sessions", "current"] => to(&[(Method::Delete, Route::SignOut)]),
        ["v1", "sessions", id] => to(&[(Method::Delete, Route::EndSession(id))]),
        ["v1", "me"] => to(&[(Method::Get, Route::Me)]),
        ["v1", "me", "password"] => to(&[(Method::Put, Route::ChangePassword)]),

        ["v1", "orgs"] => to(&[(Method::Post, Route::CreateOrg), (Method::Get, Route::Orgs)]),
        ["v1", "invitations", "accept"] => to(&[(Method::Post, Route::JoinOrg)]),
        ["v1", "orgs", org] => to(&[(Method::Get, Route::Org(org))]),
        ["v1", "orgs", org, "members"] => to(&[(Method::Get, Route::Members(org))]),
        ["v1", "orgs", org, "members", user] => to(&[
            (Method::Put, Route::SetRole { org, user }),
            (Method::Delete, Route::RemoveMember { org, user }),
        ]),
        ["v1", "orgs", org, "invitations"] => to(&[
            (Method::Post, Route::Invite(org)),
            (Method::Get, Route::Invitations(org)),
        ]),
        ["v1", "orgs", org, "invitations", invitation] => {
            to(&[(Method::Delete, Route::Revoke { org, invitation })])
        }
        _ => Routed::NotFound,
    }
}

/// The route of `routes` that takes `method`, else `MethodNotAllowed`: the path exists.
fn pick<'a>(method: &Method, routes: &[(Method, Route<'a>)]) -> Routed<'a> {
    routes
        .iter()
        .find(|(taken, _)| taken == method)
        .map_or(Routed::MethodNotAllowed, |(_, route)| {
            Routed::To(route.clone())
        })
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
            (Method::Post, "/v1/orgs", Route::CreateOrg),
            (Method::Get, "/v1/orgs", Route::Orgs),
            (Method::Post, "/v1/invitations/accept", Route::JoinOrg),
            (Method::Get, "/v1/orgs/o", Route::Org("o")),
            (Method::Get, "/v1/orgs/o/members", Route::Members("o")),
            (
                Method::Put,
                "/v1/orgs/o/members/u",
                Route::SetRole {
                    org: "o",
                    user: "u",
                },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/members/u",
                Route::RemoveMember {
                    org: "o",
                    user: "u",
                },
            ),
            (Method::Post, "/v1/orgs/o/invitations", Route::Invite("o")),
            (
                Method::Get,
                "/v1/orgs/o/invitations",
                Route::Invitations("o"),
            ),
            (
                Method::Delete,
                "/v1/orgs/o/invitations/i",
                Route::Revoke {
                    org: "o",
                    invitation: "i",
                },
            ),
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
        for (method, path) in [
            (Method::Get, "/v1/accounts"),
            (Method::Put, "/v1/sessions"),
            (Method::Get, "/v1/sessions/abc"),
            (Method::Delete, "/v1/orgs"),
            (Method::Get, "/v1/invitations/accept"),
            (Method::Delete, "/v1/orgs/o"),
            (Method::Get, "/v1/orgs/o/members/u"),
            (Method::Get, "/v1/orgs/o/invitations/i"),
        ] {
            assert_eq!(
                route(&method, path),
                Routed::MethodNotAllowed,
                "{method:?} {path}"
            );
        }
    }

    #[test]
    fn finds_nothing_at_other_paths() {
        for path in [
            "/",
            "/v1",
            "/v1/me/",
            "/v1//me",
            "/v1/sessions/",
            "/v1/orgs//members",
            "/v1/orgs/o/leads",
            "/v1/invitations",
            "/v2/me",
            "/health",
        ] {
            assert_eq!(route(&Method::Get, path), Routed::NotFound, "{path}");
        }
    }
}

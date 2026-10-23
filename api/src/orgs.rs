//! The org actions (routes.rs): creating an org, the user's orgs, joining one with its code,
//! its members and their roles, and its invitations (docs/cloud.md, §2 and §3).
//!
//! Every action on an org (`/v1/orgs/<org>/…`) goes through [`membership`] first: the user's
//! role there, read from their membership, never from the request. An org they aren't a member
//! of is a 404, as if it didn't exist, so ids can't be probed; an admin's action asked by a
//! member is a 403.
//!
//! ```json
//! POST /v1/orgs                     { "name": "Acme" }
//! 201                               { "id": "…", "name": "Acme", "role": "admin" }
//! POST /v1/orgs/<org>/invitations   { "email": "omar@example.com", "role": "member" }
//! 201                               { "id": "…", "code": "04821", "email": "omar@example.com",
//!                                     "role": "member", "expiresAt": 1791604800000 }
//! ```

use serde::{Deserialize, Serialize};
use worker::{Request, Response};

use crate::Call;
use crate::accounts::{Code, clean_email, open_invitation};
use crate::auth::{self, Signed};
use crate::http::{self, Refusal};
use crate::models::invitations::{LIFETIME_MS, Listed, NewInvitation};
use crate::models::members::{Member, Role, Unchanged};
use crate::models::orgs::Joined;
use crate::{random, secrets};

/// `POST /v1/orgs`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewOrg {
    name: String,
}

/// `PUT /v1/orgs/<org>/members/<user>`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WithRole {
    role: Role,
}

/// `POST /v1/orgs/<org>/invitations`: whom to invite, and as what.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewInvite {
    email: String,
    role: Role,
}

#[derive(Serialize)]
struct OrgList {
    orgs: Vec<Joined>,
}

#[derive(Serialize)]
struct MemberList {
    members: Vec<Member>,
}

#[derive(Serialize)]
struct InvitationList {
    invitations: Vec<Listed>,
}

/// A new invitation, with its code: the only time the code is ever sent.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Made {
    id: String,
    code: String,
    email: String,
    role: Role,
    expires_at: i64,
}

/// `POST /v1/orgs`: creates an org, whose admin its creator becomes.
pub async fn create(request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let signed = auth::signed_in(request, call.db, call.now).await?;
    let body: NewOrg = http::body(request).await?;
    let name = org_name(&body.name)?;

    let id = random::id()?;
    let db = call.db;
    db.batch(vec![
        db.orgs().add(&id, &name, call.now)?,
        db.members().add_admin(&id, &signed.user, call.now)?,
    ])
    .await?;

    Ok(http::json(
        201,
        &Joined {
            id,
            name,
            role: Role::Admin,
        },
    )?)
}

/// `GET /v1/orgs`: the orgs the user belongs to, with their role in each.
pub async fn list(request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let signed = auth::signed_in(request, call.db, call.now).await?;
    let orgs = call.db.orgs().of_user(&signed.user).await?;
    Ok(http::json(200, &OrgList { orgs })?)
}

/// `POST /v1/invitations/accept`: joins the org of an org's invitation, with its role, if it is
/// made out to the signed-in user's email. The code is used up, once; accepting it while already
/// a member is refused without using it.
pub async fn join(request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let signed = auth::signed_in(request, call.db, call.now).await?;
    let body: Code = http::body(request).await?;

    let invitation = open_invitation(call, &body.code).await?;
    let Some(org) = invitation.org_id.as_deref() else {
        return Err(Refusal::bad_request(
            "This code creates an account, and you have one. Ask an org's admin for its invitation.",
        ));
    };
    if invitation.email != signed.email {
        return Err(Refusal::new(
            403,
            format!(
                "This invitation is for {}. Sign in as them to accept it.",
                invitation.email
            ),
        ));
    }
    if call.db.members().role(org, &signed.user).await?.is_some() {
        return Err(Refusal::new(409, "You're already a member of this org."));
    }

    // Together: the invitation is marked accepted only while it is open, and the membership is
    // added only for whoever it was accepted by. So if someone used the code in the meantime,
    // neither happens for this user, however close together.
    let db = call.db;
    db.batch(vec![
        db.invitations()
            .accept(&invitation.id, &signed.user, call.now)?,
        db.members()
            .add_by_invitation(&invitation.id, &signed.user, call.now)?,
    ])
    .await?;

    let Some(joined) = db.orgs().joined(org, &signed.user).await? else {
        // Someone used the code in between: it is no longer open.
        return Err(Refusal::new(410, "This invitation was already used."));
    };
    Ok(http::json(200, &joined)?)
}

/// `GET /v1/orgs/<org>`: the org, with the user's role in it.
pub async fn show(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let signed = auth::signed_in(request, call.db, call.now).await?;
    let joined = call
        .db
        .orgs()
        .joined(org, &signed.user)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &joined)?)
}

/// `GET /v1/orgs/<org>/members`: its members, in the order they joined; any member may see them.
pub async fn members(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let signed = auth::signed_in(request, call.db, call.now).await?;
    membership(call, &signed, org).await?;
    let members = call.db.members().of_org(org).await?;
    Ok(http::json(200, &MemberList { members })?)
}

/// `PUT /v1/orgs/<org>/members/<user>`: gives a member a role; admins only. The org keeps at
/// least one admin.
pub async fn set_role(
    org: &str,
    user: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let signed = auth::signed_in(request, call.db, call.now).await?;
    admin(call, &signed, org).await?;
    let body: WithRole = http::body(request).await?;

    let set = call
        .db
        .members()
        .set_role(org, user, body.role, call.now)
        .await?;
    unchanged(
        set,
        "An org needs an admin: make someone else an admin first.",
    )?;
    Ok(http::done()?)
}

/// `DELETE /v1/orgs/<org>/members/<user>`: removes a member, which only an admin may do, or
/// leaves the org, which any member may. The org keeps at least one admin.
pub async fn remove(
    org: &str,
    user: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let signed = auth::signed_in(request, call.db, call.now).await?;
    if user == signed.user {
        membership(call, &signed, org).await?;
    } else {
        admin(call, &signed, org).await?;
    }

    let removed = call.db.members().remove(org, user).await?;
    unchanged(
        removed,
        "An org needs an admin: make someone else an admin first.",
    )?;
    Ok(http::done()?)
}

/// `POST /v1/orgs/<org>/invitations`: makes an invitation to the org for one email with a role,
/// and answers its code, once; admins only. It works once, for 7 days, for that email only. An
/// email already a member is a 409.
pub async fn invite(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let signed = auth::signed_in(request, call.db, call.now).await?;
    admin(call, &signed, org).await?;
    let body: NewInvite = http::body(request).await?;
    let email = clean_email(&body.email)?;
    if call.db.members().has_email(org, &email).await? {
        return Err(Refusal::new(409, format!("{email} is already a member.")));
    }

    let id = random::id()?;
    // A code no open invitation has: a draw meets an open one's 1 time in 100,000 per open
    // invitation, so a few tries always find one.
    for _ in 0..CODE_TRIES {
        let code = secrets::code()?;
        let new = NewInvitation {
            id: &id,
            code_hash: &code.hash,
            email: &email,
            org,
            role: body.role,
            by: &signed.user,
        };
        if call.db.invitations().add(&new, call.now).await? {
            return Ok(http::json(
                201,
                &Made {
                    id,
                    code: code.text,
                    email,
                    role: body.role,
                    expires_at: call.now + LIFETIME_MS,
                },
            )?);
        }
    }
    Err(Refusal::internal("every code drawn was taken"))
}

/// How many codes [`invite`] draws before giving up.
const CODE_TRIES: usize = 5;

/// `GET /v1/orgs/<org>/invitations`: the org's open invitations, the newest first, without their
/// codes; admins only.
pub async fn invitations(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let signed = auth::signed_in(request, call.db, call.now).await?;
    admin(call, &signed, org).await?;
    let invitations = call.db.invitations().open_of_org(org, call.now).await?;
    Ok(http::json(200, &InvitationList { invitations })?)
}

/// `DELETE /v1/orgs/<org>/invitations/<id>`: takes back an open invitation; admins only. One
/// already used, revoked or expired, or another org's, is a 404.
pub async fn revoke(
    org: &str,
    invitation: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let signed = auth::signed_in(request, call.db, call.now).await?;
    admin(call, &signed, org).await?;
    if !call
        .db
        .invitations()
        .revoke(invitation, org, call.now)
        .await?
    {
        return Err(Refusal::not_found());
    }
    Ok(http::done()?)
}

// --- What the actions share -----------------------------------------------------------------

/// Who is in an org's route: the signed-in user, and their role in the org.
pub struct Entered {
    pub user: String,
    pub role: Role,
}

/// The signed-in user of `request` and their role in `org`, for a route on the org's data
/// (leads.rs, tags.rs, notes.rs): a 401 when signed out, a 404 when not a member.
pub async fn enter(request: &Request, call: &Call<'_>, org: &str) -> Result<Entered, Refusal> {
    let signed = auth::signed_in(request, call.db, call.now).await?;
    let role = membership(call, &signed, org).await?;
    Ok(Entered {
        user: signed.user,
        role,
    })
}

/// The signed-in user's role in `org`, or a 404 if they aren't a member: as if it didn't exist.
async fn membership(call: &Call<'_>, signed: &Signed, org: &str) -> Result<Role, Refusal> {
    call.db
        .members()
        .role(org, &signed.user)
        .await?
        .ok_or_else(Refusal::not_found)
}

/// Like [`membership`], and a 403 if the user is a member but not an admin.
async fn admin(call: &Call<'_>, signed: &Signed, org: &str) -> Result<(), Refusal> {
    if membership(call, signed, org).await? != Role::Admin {
        return Err(Refusal::new(403, "Only an org's admins can do this."));
    }
    Ok(())
}

/// An org's name, trimmed: 1 to 100 characters, or a 400.
fn org_name(text: &str) -> Result<String, Refusal> {
    let name = text.trim();
    let length = name.chars().count();
    if length == 0 || length > 100 {
        return Err(Refusal::bad_request("Name the org in 1 to 100 characters."));
    }
    Ok(name.to_string())
}

/// A change to a membership that didn't happen, as its refusal: no such member is a 404, the
/// last admin a 409 saying `last_admin`.
fn unchanged(result: Result<(), Unchanged>, last_admin: &str) -> Result<(), Refusal> {
    result.map_err(|unchanged| match unchanged {
        Unchanged::NotAMember => Refusal::not_found(),
        Unchanged::LastAdmin => Refusal::new(409, last_admin),
    })
}

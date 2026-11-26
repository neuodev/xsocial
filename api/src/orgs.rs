//! The org actions (routes.rs): creating an org, the user's orgs, joining one with its code,
//! its members and their roles, and its invitations (docs/cloud.md, §2 and §3).
//!
//! Every action on an org (`/v1/orgs/<org>/…`) goes through [`enter_as_member`] first: the
//! user's role there, read from their membership, never from the request. An org they aren't a
//! member of is a 404, as if it didn't exist, so ids can't be probed; an admin's action asked by
//! a member is a 403.
//!
//! An org is made with its `#general` channel, and every member joins it as they join the org
//! (docs/chat.md, §2), in the same batch as their membership.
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
use xsocial_core::conversations::access::ChannelAccess;
use xsocial_core::conversations::name::GENERAL;

use crate::Call;
use crate::accounts::{Code, clean_email, open_invitation};
use crate::auth::{self, Signed};
use crate::http::{self, Refusal};
use crate::ids::{parse_conversation_id, parse_org_id, parse_user_id};
use crate::models::conversations::conversation::{NewChannel, OrgConversation};
use crate::models::invitations::{LIFETIME_MS, Listed, NewInvitation};
use crate::models::members::{Member, Role, Unchanged};
use crate::models::orgs::Joined;
use crate::{random, secrets};

/// The longest an org's name is, in characters.
const MAX_ORG_NAME_CHARS: usize = 100;

/// How many codes [`invite_member`] draws before giving up.
const MAX_CODE_DRAWS: usize = 5;

/// The org and the member a route's path names: `acme` and `u1` in `/v1/orgs/acme/members/u1`.
pub struct MemberPath<'a> {
    pub org: &'a str,
    pub user: &'a str,
}

/// The org and the invitation a route's path names: `acme` and `i1` in
/// `/v1/orgs/acme/invitations/i1`.
pub struct InvitationPath<'a> {
    pub org: &'a str,
    pub invitation: &'a str,
}

/// `POST /v1/orgs`: the org to create.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OrgToCreate {
    name: String,
}

/// `PUT /v1/orgs/<org>/members/<user>`: the role to give.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RoleToGive {
    role: Role,
}

/// `POST /v1/orgs/<org>/invitations`: whom to invite, and as what.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InvitationToMake {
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
struct MadeInvitation {
    id: String,
    code: String,
    email: String,
    role: Role,
    expires_at: i64,
}

/// `POST /v1/orgs`: creates an org, whose admin its creator becomes, with its `#general`, which
/// they are in.
pub async fn create_org(request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let signed = auth::signed_in(request, call.db, call.now).await?;
    let body: OrgToCreate = http::body(request).await?;
    let name = clean_org_name(&body.name)?;

    let org_id = random::id()?;
    let org = parse_org_id(&org_id)?;
    let creator = parse_user_id(&signed.user)?;
    let general_id = parse_conversation_id(&random::id()?)?;
    let general = NewChannel {
        org: &org,
        id: &general_id,
        name: GENERAL,
        topic: None,
        access: ChannelAccess::Public,
        creator: &creator,
    };
    let general_in_org = OrgConversation {
        org: &org,
        id: &general_id,
    };
    // Together: the org, its admin, its #general and the admin in it, or none of them.
    let db = call.db;
    db.batch(vec![
        db.orgs().add(&org_id, &name, call.now)?,
        db.members().add_admin(&org_id, &signed.user, call.now)?,
        db.conversations().add_channel(&general, call.now)?,
        db.conversation_members().add_members(
            &general_in_org,
            std::slice::from_ref(&creator),
            call.now,
        )?,
    ])
    .await?;

    Ok(http::json(
        201,
        &Joined {
            id: org_id,
            name,
            role: Role::Admin,
        },
    )?)
}

/// `GET /v1/orgs`: the orgs the user belongs to, with their role in each.
pub async fn list_orgs(request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let signed = auth::signed_in(request, call.db, call.now).await?;
    let orgs = call.db.orgs().of_user(&signed.user).await?;
    Ok(http::json(200, &OrgList { orgs })?)
}

/// `POST /v1/invitations/accept`: joins the org of an org's invitation, with its role, if it is
/// made out to the signed-in user's email, and its `#general`. The code is used up, once;
/// accepting it while already a member is refused without using it.
pub async fn join_org(request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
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

    // Together: the invitation is marked accepted only while it is open, and the membership and
    // #general are added only for whoever it was accepted by. So if someone used the code in the
    // meantime, none of it happens for this user, however close together.
    let joiner = parse_user_id(&signed.user)?;
    let db = call.db;
    db.batch(vec![
        db.invitations()
            .accept(&invitation.id, &signed.user, call.now)?,
        db.members()
            .add_by_invitation(&invitation.id, &signed.user, call.now)?,
        db.conversation_members()
            .join_general_by_invitation(&invitation.id, &joiner, call.now)?,
    ])
    .await?;

    let Some(joined) = db.orgs().joined(org, &signed.user).await? else {
        // Someone used the code in between: it is no longer open.
        return Err(Refusal::new(410, "This invitation was already used."));
    };
    Ok(http::json(200, &joined)?)
}

/// `GET /v1/orgs/<org>`: the org, with the user's role in it.
pub async fn read_org(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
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
pub async fn list_members(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    enter_as_member(request, call, org).await?;
    let members = call.db.members().of_org(org).await?;
    Ok(http::json(200, &MemberList { members })?)
}

/// `PUT /v1/orgs/<org>/members/<user>`: gives a member a role; admins only. The org keeps at
/// least one admin.
pub async fn set_member_role(
    path: &MemberPath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    enter_as_admin(request, call, path.org).await?;
    let body: RoleToGive = http::body(request).await?;

    let role_change = call
        .db
        .members()
        .set_role(path.org, path.user, body.role, call.now)
        .await?;
    refuse_unchanged(
        role_change,
        "An org needs an admin: make someone else an admin first.",
    )?;
    Ok(http::done()?)
}

/// `DELETE /v1/orgs/<org>/members/<user>`: removes a member, which only an admin may do, or
/// leaves the org, which any member may. The org keeps at least one admin. The member leaves
/// every conversation with it (docs/chat.md, §2).
pub async fn remove_member(
    path: &MemberPath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    // Any member leaves; only an admin removes another.
    let (signed, role) = enter_as_member(request, call, path.org).await?;
    if path.user != signed.user && role != Role::Admin {
        return Err(Refusal::new(403, "Only an org's admins can do this."));
    }

    let removal = call.db.members().remove(path.org, path.user).await?;
    refuse_unchanged(
        removal,
        "An org needs an admin: make someone else an admin first.",
    )?;
    Ok(http::done()?)
}

/// `POST /v1/orgs/<org>/invitations`: makes an invitation to the org for one email with a role,
/// and answers its code, once; admins only. It works once, for 7 days, for that email only. An
/// email already a member is a 409.
pub async fn invite_member(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let signed = enter_as_admin(request, call, org).await?;
    let body: InvitationToMake = http::body(request).await?;
    let email = clean_email(&body.email)?;
    if call.db.members().has_email(org, &email).await? {
        return Err(Refusal::new(409, format!("{email} is already a member.")));
    }

    let id = random::id()?;
    // A code no open invitation has: a draw meets an open one's 1 time in 100,000 per open
    // invitation, so a few tries always find one.
    for _ in 0..MAX_CODE_DRAWS {
        let code = secrets::code()?;
        let new_invitation = NewInvitation {
            id: &id,
            code_hash: &code.hash,
            email: &email,
            org,
            role: body.role,
            by: &signed.user,
        };
        if call.db.invitations().add(&new_invitation, call.now).await? {
            return Ok(http::json(
                201,
                &MadeInvitation {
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

/// `GET /v1/orgs/<org>/invitations`: the org's open invitations, the newest first, without their
/// codes; admins only.
pub async fn list_invitations(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    enter_as_admin(request, call, org).await?;
    let invitations = call.db.invitations().open_of_org(org, call.now).await?;
    Ok(http::json(200, &InvitationList { invitations })?)
}

/// `DELETE /v1/orgs/<org>/invitations/<id>`: takes back an open invitation; admins only. One
/// already used, revoked or expired, or another org's, is a 404.
pub async fn revoke_invitation(
    path: &InvitationPath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    enter_as_admin(request, call, path.org).await?;
    let is_revoked = call
        .db
        .invitations()
        .revoke(path.invitation, path.org, call.now)
        .await?;
    if !is_revoked {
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

/// Enters `org` as the signed-in user of `request`, for a route on the org's data (leads.rs,
/// tags.rs, notes.rs): their id and role, a 401 when signed out, a 404 when not a member.
pub async fn enter(request: &Request, call: &Call<'_>, org: &str) -> Result<Entered, Refusal> {
    let (signed, role) = enter_as_member(request, call, org).await?;
    Ok(Entered {
        user: signed.user,
        role,
    })
}

/// Enters `org` as the signed-in user of `request`, reading their role in one query (auth.rs,
/// `signed_in_to`): a 401 when signed out, a 404 when not a member, as if it didn't exist.
async fn enter_as_member(
    request: &Request,
    call: &Call<'_>,
    org: &str,
) -> Result<(Signed, Role), Refusal> {
    let (signed, role) = auth::signed_in_to(request, call.db, call.now, Some(org)).await?;
    let role = role.ok_or_else(Refusal::not_found)?;
    Ok((signed, role))
}

/// Enters `org` as [`enter_as_member`] does, and a 403 if the user is a member but not an admin.
async fn enter_as_admin(request: &Request, call: &Call<'_>, org: &str) -> Result<Signed, Refusal> {
    let (signed, role) = enter_as_member(request, call, org).await?;
    if role != Role::Admin {
        return Err(Refusal::new(403, "Only an org's admins can do this."));
    }
    Ok(signed)
}

/// Trims an org's name: 1 to [`MAX_ORG_NAME_CHARS`] characters, or a 400.
fn clean_org_name(typed: &str) -> Result<String, Refusal> {
    let name = typed.trim();
    let length = name.chars().count();
    if length == 0 || length > MAX_ORG_NAME_CHARS {
        return Err(Refusal::bad_request(format!(
            "Name the org in 1 to {MAX_ORG_NAME_CHARS} characters."
        )));
    }
    Ok(name.to_string())
}

/// Refuses a change to a membership that didn't happen: no such member is a 404, the last admin
/// a 409 saying `last_admin`.
fn refuse_unchanged(result: Result<(), Unchanged>, last_admin: &str) -> Result<(), Refusal> {
    result.map_err(|unchanged| match unchanged {
        Unchanged::NotAMember => Refusal::not_found(),
        Unchanged::LastAdmin => Refusal::new(409, last_admin),
    })
}

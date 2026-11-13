//! The account actions (routes.rs): reading an invitation's code, creating an account with it,
//! signing in and out, the user's sessions, and changing one's password or name (docs/cloud.md,
//! §3).
//!
//! Bodies and answers are JSON, their fields camelCase. An invitation is made out to one email,
//! so creating an account takes only its code and a password: the code is read first, to show
//! whom it is for and what it joins, then used. Signing in and creating an account answer the
//! session's token, the only time it is ever sent:
//!
//! ```json
//! POST /v1/invitations/lookup  { "code": "04821" }
//! 200                          { "email": "jane@example.com", "org": { "id": "…", "name": "Acme" },
//!                                "role": "member", "hasAccount": false }
//! POST /v1/accounts            { "code": "04821", "password": "…", "device": "Jane's Mac" }
//! 201                          { "token": "q3Z…", "user": { "id": "…", "email": "jane@example.com",
//!                                "name": "jane" }, "orgId": "…" }
//! PUT /v1/me                   { "name": "Jane Doe" }
//! 200                          { "id": "…", "email": "jane@example.com", "name": "Jane Doe" }
//! ```

use serde::{Deserialize, Serialize};
use worker::{HttpMetadata, Request, Response, console_error};
use xsocial_core::changes::Topic;

use crate::Call;
use crate::auth;
use crate::http::{self, Refusal};
use crate::models::invitations::{Invitation, Standing};
use crate::models::members::Role;
use crate::models::sessions::Listed;
use crate::models::throttles::{code_key, email_key, ip_key};
use crate::models::users::{NewUser, User, UserChange};
use crate::{email, names, object, password, pictures, random, secrets, throttle};

/// `POST /v1/accounts`: the account's email is its invitation's.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewAccount {
    code: String,
    password: String,
    device: String,
}

/// `POST /v1/invitations/lookup`, and `POST /v1/invitations/accept` (orgs.rs).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Code {
    pub code: String,
}

/// What an open invitation's code is for, as its holder sees it before using it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Lookup {
    /// Whom it is for: the account it creates, or the one that may accept it.
    email: String,
    /// The org it joins; `None` for an account invitation, whose holder creates their own.
    org: Option<OrgNamed>,
    role: Option<Role>,
    /// Whether `email` already has an account: then its holder signs in and joins, rather than
    /// creating one.
    has_account: bool,
}

#[derive(Serialize)]
struct OrgNamed {
    id: String,
    name: String,
}

/// `POST /v1/sessions`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Credentials {
    email: String,
    password: String,
    device: String,
}

/// `PUT /v1/me/password`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewPassword {
    current: String,
    password: String,
}

/// A new session: its token, its user, and the org an org's invitation made them a member of.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Started {
    token: String,
    user: Account,
    org_id: Option<String>,
}

/// `PUT /v1/me`: the details to change, each `None` (left out) kept. A new one is a field here,
/// checked in `update`, and in `UserChange` (models/users.rs).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AccountChange {
    name: Option<String>,
}

/// Who is signed in.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Account {
    id: String,
    email: String,
    /// What the org sees them by (names.rs).
    name: String,
    /// When their picture was last set, the `v` of its address; `None`: their initials show.
    picture_at: Option<i64>,
}

impl From<User> for Account {
    /// The account as its user sees it: all but the password's hash.
    fn from(user: User) -> Self {
        Account {
            id: user.id,
            email: user.email,
            name: user.name,
            picture_at: user.picture_at,
        }
    }
}

/// The user's sessions, the one asking marked `current`.
#[derive(Serialize)]
struct SessionList {
    sessions: Vec<SessionItem>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionItem {
    #[serde(flatten)]
    session: Listed,
    current: bool,
}

/// `POST /v1/invitations/lookup`: what an open invitation's code is for, with no session: whom it
/// is for, the org it joins, and whether that email has an account yet. A code no invitation has
/// counts against the asker's IP, as a guess (throttle.rs, `CODE_LIMIT`).
pub async fn lookup(request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let body: Code = http::body(request).await?;
    let invitation = open_invitation(call, &body.code).await?;
    let has_account = call.db.users().by_email(&invitation.email).await?.is_some();
    let org = invitation
        .org_id
        .zip(invitation.org_name)
        .map(|(id, name)| OrgNamed { id, name });
    Ok(http::json(
        200,
        &Lookup {
            email: invitation.email,
            org,
            role: invitation.role,
            has_account,
        },
    )?)
}

/// `POST /v1/accounts`: creates the account an invitation is made out to, with its email and the
/// password given, makes it a member of the invitation's org if it has one, and signs it in. The
/// invitation is used up. An email that already has an account is a 409: its owner signs in and
/// accepts the code instead (`POST /v1/invitations/accept`).
pub async fn create(request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let body: NewAccount = http::body(request).await?;
    password::check(&body.password).map_err(|problem| Refusal::bad_request(problem.message()))?;
    let device = device_name(&body.device)?;

    let invitation = open_invitation(call, &body.code).await?;
    let code_hash = secrets::hash(body.code.trim());
    let email = invitation.email.clone();
    if call.db.users().by_email(&email).await?.is_some() {
        return Err(email_taken());
    }

    let user = random::id()?;
    let session = random::id()?;
    let token = secrets::token()?;
    let stored = password::hash(&body.password, &random::bytes()?)?;
    // Named by its email until its user changes it: jane@acme.com → "jane".
    let name = names::from_email(&email);
    let new = NewUser {
        id: &user,
        email: &email,
        name: &name,
        password: &stored,
    };

    // One batch, so the account, the invitation used, the membership and the session land
    // together or not at all. The account is added only while the invitation is still open; if
    // someone used it in the meantime, nothing is added, and the membership and the session,
    // which reference the account, fail and take the whole batch with them. So a code can never
    // make two accounts, however close together they are made.
    let db = call.db;
    let batch = db
        .batch(vec![
            db.users()
                .add_by_invitation(&new, &invitation.id, call.now)?,
            db.invitations().accept(&invitation.id, &user, call.now)?,
            db.members()
                .add_by_invitation(&invitation.id, &user, call.now)?,
            db.sessions()
                .add(&session, &user, &token.hash, &device, call.now)?,
        ])
        .await;
    if let Err(error) = batch {
        return Err(lost_race(call, &code_hash, &email, error).await);
    }

    Ok(http::json(
        201,
        &Started {
            token: token.text,
            // A new account has no picture yet: its initials show.
            user: Account {
                id: user,
                email,
                name,
                picture_at: None,
            },
            org_id: invitation.org_id,
        },
    )?)
}

/// `POST /v1/sessions`: signs in. A wrong password and an unknown email are the same 401, in the
/// same time; failures in a row hold further attempts back (throttle.rs).
pub async fn sign_in(request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let body: Credentials = http::body(request).await?;
    let device = device_name(&body.device)?;
    // What can't be an address can't be an account: it signs in as an unknown email does.
    let email = email::clean(&body.email);
    let keys = throttle_keys(email.as_deref(), call.ip.as_deref());
    hold_back(call, &keys).await?;

    let user = match &email {
        Some(email) => call.db.users().by_email(email).await?,
        None => None,
    };
    // One Argon2id check either way: against the account's hash, or, for an unknown email,
    // against the dummy one, which nothing matches. Both take the same time, so the answer's
    // timing doesn't tell which emails have accounts.
    let matches = match &user {
        Some(user) => password::verify(&body.password, &user.password),
        None => {
            // Spent for its time only: nothing matches the dummy hash.
            password::verify(&body.password, password::DUMMY);
            false
        }
    };
    let (true, Some(user)) = (matches, user) else {
        let refusal = Refusal::new(401, "The email or password is incorrect.");
        return Err(failed(call, &keys, refusal).await?);
    };

    call.db.throttles().clear(&email_key(&user.email)).await?;
    let session = random::id()?;
    let token = secrets::token()?;
    let db = call.db;
    let mut statements = vec![
        db.sessions().end_expired(&user.id, call.now)?,
        db.sessions()
            .add(&session, &user.id, &token.hash, &device, call.now)?,
    ];
    // Hashed with older parameters: again with the current ones, now that the password is known.
    if !password::is_current(&user.password) {
        let stored = password::hash(&body.password, &random::bytes()?)?;
        statements.push(db.users().set_password(&user.id, &stored, call.now)?);
    }
    db.batch(statements).await?;

    Ok(http::json(
        201,
        &Started {
            token: token.text,
            user: Account::from(user),
            org_id: None,
        },
    )?)
}

/// `GET /v1/me`: who is signed in.
pub async fn me(request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let signed = auth::signed_in(request, call.db, call.now).await?;
    let user = account(call, &signed.user).await?;
    Ok(http::json(200, &Account::from(user))?)
}

/// `PUT /v1/me`: changes the user's details, each one left out kept, and answers the account as
/// `GET /v1/me` does: `{ "name": "  Jane Doe " }` renames them "Jane Doe"; `{}` changes nothing.
/// A 400 for a blank name or one over 100 characters, or a field it doesn't know. Each of their
/// orgs' desktops is told its members changed, to show the new details.
pub async fn update(request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let signed = auth::signed_in(request, call.db, call.now).await?;
    let body: AccountChange = http::body(request).await?;

    // Each field given, checked: a name trimmed, in 1 to 100 characters.
    let name = body
        .name
        .map(|name| names::check(&name))
        .transpose()
        .map_err(|problem| Refusal::bad_request(problem.message()))?;

    let change = UserChange {
        name: name.as_deref(),
    };
    call.db
        .users()
        .update(&signed.user, &change, call.now)
        .await?;
    tell_orgs(call, &signed.user).await?;

    let user = account(call, &signed.user).await?;
    Ok(http::json(200, &Account::from(user))?)
}

/// `PUT /v1/me/picture`: sets the user's picture to the request's bytes, in place of the one they
/// had, and answers the account as `GET /v1/me` does, its `pictureAt` now. The type is read from
/// the bytes (pictures.rs), whatever the `Content-Type` says. A 400 for no bytes or what is not
/// a PNG, JPEG, GIF or WebP; a 413 over 2 MB, refused by its `Content-Length` before it is read.
pub async fn set_picture(request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let signed = auth::signed_in(request, call.db, call.now).await?;
    let refused = |problem: pictures::Problem| Refusal::new(problem.status(), problem.message());

    // Too large by what it says it holds: refused before the bytes are read. 3 MB → 413.
    let announced = request
        .headers()
        .get("Content-Length")?
        .and_then(|header| header.trim().parse::<usize>().ok());
    if announced.is_some_and(|bytes| bytes > pictures::MAX_BYTES) {
        return Err(refused(pictures::Problem::TooLarge));
    }
    let bytes = request.bytes().await?;
    let mime = pictures::check(&bytes).map_err(refused)?;

    // The bytes first, then the row saying they are there: a failure between leaves the old
    // address, which serves the new picture until the next one.
    call.files
        .put(pictures::key(&signed.user), bytes)
        .http_metadata(HttpMetadata {
            content_type: Some(mime.to_string()),
            ..HttpMetadata::default()
        })
        .execute()
        .await?;
    call.db
        .users()
        .set_picture(&signed.user, Some(call.now), call.now)
        .await?;
    tell_orgs(call, &signed.user).await?;

    let user = account(call, &signed.user).await?;
    Ok(http::json(200, &Account::from(user))?)
}

/// `DELETE /v1/me/picture`: takes the user's picture off, so their initials show, and answers
/// the account as `GET /v1/me` does. With none, it changes nothing and answers the same.
pub async fn remove_picture(request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let signed = auth::signed_in(request, call.db, call.now).await?;

    // The row first, so no address points at bytes that are gone.
    call.db
        .users()
        .set_picture(&signed.user, None, call.now)
        .await?;
    call.files.delete(pictures::key(&signed.user)).await?;
    tell_orgs(call, &signed.user).await?;

    let user = account(call, &signed.user).await?;
    Ok(http::json(200, &Account::from(user))?)
}

/// Tells each org `user` belongs to that its members changed. One that can't be told is only
/// logged: its desktops show the old details until its members next change.
async fn tell_orgs(call: &Call<'_>, user: &str) -> Result<(), Refusal> {
    for org in call.db.orgs().of_user(user).await? {
        if let Err(error) = object::tell_changed(call.objects, &org.id, &[Topic::Members]).await {
            console_error!(
                "org {}'s desktops weren't told of a member's new details: {error}",
                org.id
            );
        }
    }
    Ok(())
}

/// The account `user`, signed in; gone since (removed while asking), a 401.
async fn account(call: &Call<'_>, user: &str) -> Result<User, Refusal> {
    call.db
        .users()
        .by_id(user)
        .await?
        .ok_or_else(Refusal::signed_out)
}

/// `GET /v1/sessions`: the user's open sessions, the most recently used first.
pub async fn sessions(request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let signed = auth::signed_in(request, call.db, call.now).await?;
    let sessions = call
        .db
        .sessions()
        .of_user(&signed.user, call.now)
        .await?
        .into_iter()
        .map(|session| SessionItem {
            current: session.id == signed.session,
            session,
        })
        .collect();
    Ok(http::json(200, &SessionList { sessions })?)
}

/// `DELETE /v1/sessions/current`: signs out.
pub async fn sign_out(request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let signed = auth::signed_in(request, call.db, call.now).await?;
    call.db
        .sessions()
        .end(&signed.session, &signed.user)
        .await?;
    Ok(http::done()?)
}

/// `DELETE /v1/sessions/<id>`: ends one of the user's sessions; another's is a 404, as if there
/// were none.
pub async fn end_session(
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let signed = auth::signed_in(request, call.db, call.now).await?;
    if !call.db.sessions().end(id, &signed.user).await? {
        return Err(Refusal::not_found());
    }
    Ok(http::done()?)
}

/// `PUT /v1/me/password`: changes the password, given the current one, and ends every other
/// session, so a device someone else signed in on is signed out.
pub async fn change_password(request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let signed = auth::signed_in(request, call.db, call.now).await?;
    let body: NewPassword = http::body(request).await?;
    let keys = throttle_keys(Some(&signed.email), call.ip.as_deref());
    hold_back(call, &keys).await?;

    let user = account(call, &signed.user).await?;
    if !password::verify(&body.current, &user.password) {
        let refusal = Refusal::new(403, "The current password is incorrect.");
        return Err(failed(call, &keys, refusal).await?);
    }
    password::check(&body.password).map_err(|problem| Refusal::bad_request(problem.message()))?;

    let stored = password::hash(&body.password, &random::bytes()?)?;
    let db = call.db;
    db.batch(vec![
        db.users().set_password(&signed.user, &stored, call.now)?,
        db.sessions().end_others(&signed.user, &signed.session)?,
    ])
    .await?;
    call.db.throttles().clear(&email_key(&signed.email)).await?;
    Ok(http::done()?)
}

// --- What the actions share -----------------------------------------------------------------

/// `text` as an email address, or a 400.
pub fn clean_email(text: &str) -> Result<String, Refusal> {
    email::clean(text)
        .ok_or_else(|| Refusal::bad_request("This doesn't look like an email address."))
}

/// The name a device gives itself, trimmed: 1 to 100 characters, or a 400.
fn device_name(text: &str) -> Result<String, Refusal> {
    let name = text.trim();
    let length = name.chars().count();
    if length == 0 || length > 100 {
        return Err(Refusal::bad_request(
            "Name the device in 1 to 100 characters.",
        ));
    }
    Ok(name.to_string())
}

/// The invitation `code` opens, if it can still be used, or why not. A code no invitation has
/// counts as a guess against the asker's IP, and once there have been too many, any code waits
/// (a 429), whether it is right or not.
pub async fn open_invitation(call: &Call<'_>, code: &str) -> Result<Invitation, Refusal> {
    let keys: Vec<(String, i64)> = call
        .ip
        .as_deref()
        .map(|ip| (code_key(ip), throttle::CODE_LIMIT))
        .into_iter()
        .collect();
    hold_back(call, &keys).await?;
    match invitation(call, &secrets::hash(code.trim())).await {
        Err(refusal) if refusal.status == 404 => Err(failed(call, &keys, refusal).await?),
        found => found,
    }
}

/// The invitation whose code hashes to `code_hash`, if it can still be used, or why not; with no
/// throttle, for a code already let through.
async fn invitation(call: &Call<'_>, code_hash: &str) -> Result<Invitation, Refusal> {
    let invitation = call
        .db
        .invitations()
        .by_code(code_hash, call.now)
        .await?
        .ok_or_else(|| Refusal::new(404, "No invitation has this code. Check all 5 digits."))?;
    unusable(&invitation, call.now).map_or(Ok(invitation), Err)
}

/// Why `invitation` can't be used at `now`; `None` if it can.
fn unusable(invitation: &Invitation, now: i64) -> Option<Refusal> {
    let message = match invitation.standing(now) {
        Standing::Open => return None,
        Standing::Accepted => "This invitation was already used.",
        Standing::Revoked => "This invitation was taken back. Ask for a new one.",
        Standing::Expired => "This invitation expired. Ask for a new one.",
    };
    Some(Refusal::new(410, message))
}

fn email_taken() -> Refusal {
    Refusal::new(
        409,
        "An account with this email already exists. Sign in, then accept the code.",
    )
}

/// Why creating an account failed after its checks passed: someone used the invitation, or took
/// the email, in between; or, if neither, a failure of our own.
async fn lost_race(call: &Call<'_>, code_hash: &str, email: &str, error: worker::Error) -> Refusal {
    if let Err(refusal) = invitation(call, code_hash).await {
        return refusal;
    }
    match call.db.users().by_email(email).await {
        Ok(Some(_)) => email_taken(),
        _ => Refusal::internal(format!("creating an account: {error}")),
    }
}

/// The throttles a sign-in counts against: its email address's, if it has one, and its IP's, if
/// it is known.
fn throttle_keys(email: Option<&str>, ip: Option<&str>) -> Vec<(String, i64)> {
    let email = email.map(|email| (email_key(email), throttle::EMAIL_LIMIT));
    let ip = ip.map(|ip| (ip_key(ip), throttle::IP_LIMIT));
    email.into_iter().chain(ip).collect()
}

/// A 429 if any of `keys` has failed too often lately to try again yet.
async fn hold_back(call: &Call<'_>, keys: &[(String, i64)]) -> Result<(), Refusal> {
    for (key, limit) in keys {
        let Some(failures) = call.db.throttles().get(key).await? else {
            continue;
        };
        if let Some(wait) = throttle::wait(*limit, failures.failures, failures.failed_at, call.now)
        {
            return Err(Refusal::too_many_attempts(wait));
        }
    }
    Ok(())
}

/// Counts a failed attempt against each of `keys`, and answers it with `refusal`.
async fn failed(
    call: &Call<'_>,
    keys: &[(String, i64)],
    refusal: Refusal,
) -> Result<Refusal, Refusal> {
    for (key, _) in keys {
        call.db.throttles().fail(key, call.now).await?;
    }
    Ok(refusal)
}

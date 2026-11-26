//! The routes setting and clearing a member's marks on a lead (docs/warm.md, §1): that they sent
//! it the first message (`messaged`), or that it became a customer (`converted`). Any member of
//! the org may set or clear either, on any of its leads; each route enters the org first
//! (orgs.rs, `enter`), and refreshes the lead's stage after.
//!
//! ```text
//! PUT    /v1/orgs/<org>/leads/<lead>/marks/messaged     204
//! DELETE /v1/orgs/<org>/leads/<lead>/marks/converted    204
//! ```

use worker::{Request, Response};
use xsocial_core::ids::{LeadId, OrgId};
use xsocial_core::stages::mark::Mark;

use crate::Call;
use crate::http::{self, Refusal};
use crate::ids::{parse_lead_id, parse_org_id, parse_user_id};
use crate::models::stages::mark::MarkToSet;
use crate::models::stages::relationship::LeadSelection;
use crate::orgs;
use crate::stages::refresh::{LeadsToRefresh, refresh_stages};

/// The lead and mark a route's path names.
pub struct MarkPath<'a> {
    pub org: &'a str,
    pub lead: &'a str,
    pub mark: &'a str,
}

/// `PUT /v1/orgs/<org>/leads/<lead>/marks/<mark>`: sets the mark on the lead, as the signed-in
/// member's when not set already; a 404 for no such lead or mark.
pub async fn set_lead_mark(
    path: &MarkPath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, path.org).await?;
    let (org_id, lead_id, mark) = check_lead_mark_path(path, call).await?;
    let member_id = parse_user_id(&entered.user)?;
    let mark_to_set = MarkToSet {
        lead: &lead_id,
        mark,
        member: &member_id,
    };
    call.db
        .marks()
        .prepare_set_mark(&org_id, &mark_to_set, call.now)?
        .run()
        .await?;
    refresh_lead_stage(call, &org_id, &lead_id).await?;
    Ok(http::done()?)
}

/// `DELETE /v1/orgs/<org>/leads/<lead>/marks/<mark>`: clears the mark from the lead, whoever set
/// it; a 404 for no such lead or mark.
pub async fn clear_lead_mark(
    path: &MarkPath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, path.org).await?;
    let (org_id, lead_id, mark) = check_lead_mark_path(path, call).await?;
    call.db
        .marks()
        .prepare_clear_mark(&org_id, &lead_id, mark)?
        .run()
        .await?;
    refresh_lead_stage(call, &org_id, &lead_id).await?;
    Ok(http::done()?)
}

/// Reads the org, lead and mark `path` names: a 404 when the org has no such lead, removed ones
/// included, or the mark is none of [`Mark`]'s texts.
async fn check_lead_mark_path(
    path: &MarkPath<'_>,
    call: &Call<'_>,
) -> Result<(OrgId, LeadId, Mark), Refusal> {
    let mark = parse_mark(path.mark).ok_or_else(Refusal::not_found)?;
    call.db
        .leads()
        .get(path.org, path.lead)
        .await?
        .filter(|lead| lead.removed_at.is_none())
        .ok_or_else(Refusal::not_found)?;
    Ok((parse_org_id(path.org)?, parse_lead_id(path.lead)?, mark))
}

/// Refreshes `org`'s lead `lead`'s stage, after its mark changed.
async fn refresh_lead_stage(call: &Call<'_>, org: &OrgId, lead: &LeadId) -> worker::Result<()> {
    let lead_ids = [lead.clone()];
    let leads_to_refresh = LeadsToRefresh {
        org,
        selection: LeadSelection::Picked(&lead_ids),
    };
    refresh_stages(call.db, &leads_to_refresh, call.now).await?;
    Ok(())
}

/// Parses a mark from a path's text: "messaged" → messaged; "Messaged" or "lukewarm" → `None`.
fn parse_mark(text: &str) -> Option<Mark> {
    serde_json::from_value(serde_json::Value::String(text.to_string())).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_only_a_mark_s_own_text() {
        assert_eq!(parse_mark("messaged"), Some(Mark::Messaged));
        assert_eq!(parse_mark("converted"), Some(Mark::Converted));
        assert_eq!(parse_mark("Messaged"), None);
        assert_eq!(parse_mark("lukewarm"), None);
    }
}

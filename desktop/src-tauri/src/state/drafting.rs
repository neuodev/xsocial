//! One item of a strategy, the org's or a member's, set or removed in its draft (docs/strategy.md,
//! §7): what the agent changes when the user names one thing ("make the category shorter", "add
//! an audience", "drop the third goal", "add payroll law to what I know"), rather than a whole
//! part (`StrategyChange`, `OwnStrategyChange`, strategy.rs). Pure, so it is tested without the
//! API: the strategy goes in and comes out; AppState saves it as the draft.
//!
//! An item of a list is named by its place in it, from 0, as the draft lists it; one with an id
//! (an audience, a pillar, an org pillar a member picked) or a member's goal or area of expertise
//! also by itself, a new one replacing the one already there. The strategy's limits (at most 4
//! audiences, a category of at most 120 characters, …) are not checked here: a draft is not held
//! to them, publishing is.

use schemars::JsonSchema;
use serde::Deserialize;
use xsocial_core::strategy::examples::Example;
use xsocial_core::strategy::member::{Aim, Fact, MemberStrategy, Pick};
use xsocial_core::strategy::org::{
    Alternative, Audience, ChannelNote, Differentiator, Goal, Message, Strategy,
};
use xsocial_core::strategy::pillars::Pillar;

/// One item of the org's strategy to set, by its kind. In JSON, its kind and its value:
///
/// ```json
/// { "kind": "category", "value": "AI hiring agent" }
/// { "kind": "audience", "value": { "id": "recruiters", "name": "In-house tech recruiters", … } }
/// { "kind": "goal", "value": { "what": "demo requests", "measure": "40 a quarter" } }
/// ```
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(tag = "kind", content = "value", rename_all = "kebab-case")]
pub enum OrgItem {
    /// The positioning's one line: what the org does, for whom. Empty clears it.
    OneLiner(String),
    /// The positioning's category, as buyers name it. Empty clears it.
    Category(String),
    /// The messaging's value proposition. Empty clears it.
    ValueProposition(String),
    /// What customers would use instead, and why.
    Alternative(Alternative),
    /// What only the org does, and what it gives.
    Differentiator(Differentiator),
    /// One kind of reader; one with the id of one there replaces it.
    Audience(Audience),
    /// A key message with its proof.
    Message(Message),
    /// What the org posts about; one with the id of one there replaces it.
    Pillar(Pillar),
    /// A post that gets it right, or wrong, and why.
    Example(Example),
    /// What posting is for.
    Goal(Goal),
    /// How often, and how, on one channel.
    Channel(ChannelNote),
}

/// A list of the org's strategy's items, to remove one from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum OrgList {
    Alternatives,
    Differentiators,
    Audiences,
    Messages,
    Pillars,
    Examples,
    Goals,
    Channels,
}

/// One item of a member's own strategy to set, by its kind. In JSON, its kind and its value:
///
/// ```json
/// { "kind": "role", "value": "Head of Payroll Compliance" }
/// { "kind": "expertise", "value": "payroll law in the Gulf" }
/// { "kind": "org-pillar", "value": { "id": "fear", "share": 50 } }
/// ```
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(tag = "kind", content = "value", rename_all = "kebab-case")]
pub enum MemberItem {
    /// Their role, as they would put it under their name. Empty clears it.
    Role(String),
    /// Anything else to keep in mind writing for them. Empty clears it.
    Instructions(String),
    /// One thing they know best; one already there stays where it is.
    Expertise(String),
    /// A fact about them that may be stated, and where it comes from.
    Fact(Fact),
    /// Why they post: "thought-leadership", "hiring", "sales" or "community"; one already there
    /// stays where it is.
    Goal(Aim),
    /// One of the org's pillars they speak to, by its id, with their share of it; one with the id
    /// of one there replaces it.
    OrgPillar(Pick),
    /// A pillar of their own; one with the id of one there replaces it.
    Pillar(Pillar),
    /// A post of theirs that gets it right, or wrong, and why.
    Example(Example),
}

/// A list of a member's own strategy's items, to remove one from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum MemberList {
    Expertise,
    Facts,
    Goals,
    OrgPillars,
    Pillars,
    Examples,
}

/// `strategy` with `item` set: a text in place of the one there; a list's item at `at` in place
/// of the one there, or, with no `at`, added at the end (an audience or a pillar in place of the
/// one with its id, if any). Refused, with why, for an `at` past the list's end.
///
/// | item                         | at   | list before        | list after         |
/// | ---------------------------- | ---- | ------------------ | ------------------ |
/// | goal "leads"                 | none | [demos]            | [demos, leads]     |
/// | goal "leads"                 | 0    | [demos]            | [leads]            |
/// | audience id "cfo"            | none | [founders, cfo]    | [founders, cfo′]   |
/// | goal "leads"                 | 3    | [demos]            | refused            |
/// | category ""                  | —    | "payroll software" | none               |
pub fn set_org(
    mut strategy: Strategy,
    item: OrgItem,
    at: Option<usize>,
) -> Result<Strategy, String> {
    match item {
        OrgItem::OneLiner(text) => strategy.positioning.one_liner = cleared(text),
        OrgItem::Category(text) => strategy.positioning.category = cleared(text),
        OrgItem::ValueProposition(text) => strategy.messaging.value_proposition = cleared(text),
        OrgItem::Alternative(alternative) => placed(
            &mut strategy.positioning.alternatives,
            alternative,
            at,
            "alternative",
        )?,
        OrgItem::Differentiator(differentiator) => placed(
            &mut strategy.positioning.differentiators,
            differentiator,
            at,
            "differentiator",
        )?,
        OrgItem::Audience(audience) => {
            // A new audience with the id of one there replaces it, wherever it is.
            let named = strategy
                .audiences
                .iter()
                .position(|had| had.id == audience.id);
            placed(&mut strategy.audiences, audience, at.or(named), "audience")?
        }
        OrgItem::Message(message) => {
            placed(&mut strategy.messaging.messages, message, at, "message")?
        }
        OrgItem::Pillar(pillar) => {
            let named = strategy.pillars.iter().position(|had| had.id == pillar.id);
            placed(&mut strategy.pillars, pillar, at.or(named), "pillar")?
        }
        OrgItem::Example(example) => placed(&mut strategy.examples, example, at, "example")?,
        OrgItem::Goal(goal) => placed(&mut strategy.goals, goal, at, "goal")?,
        OrgItem::Channel(note) => placed(&mut strategy.channels, note, at, "channel note")?,
    }
    Ok(strategy)
}

/// `strategy` without the item at `at` in `list`. Refused, with why, for an `at` past its end.
///
///   goals [demos, leads], 0 → [leads]; goals [demos], 1 → refused
pub fn remove_org(mut strategy: Strategy, list: OrgList, at: usize) -> Result<Strategy, String> {
    match list {
        OrgList::Alternatives => taken(&mut strategy.positioning.alternatives, at, "alternative")?,
        OrgList::Differentiators => taken(
            &mut strategy.positioning.differentiators,
            at,
            "differentiator",
        )?,
        OrgList::Audiences => taken(&mut strategy.audiences, at, "audience")?,
        OrgList::Messages => taken(&mut strategy.messaging.messages, at, "message")?,
        OrgList::Pillars => taken(&mut strategy.pillars, at, "pillar")?,
        OrgList::Examples => taken(&mut strategy.examples, at, "example")?,
        OrgList::Goals => taken(&mut strategy.goals, at, "goal")?,
        OrgList::Channels => taken(&mut strategy.channels, at, "channel note")?,
    }
    Ok(strategy)
}

/// A member's `strategy` with `item` set, as [`set_org`] sets the org's: a text in place of the
/// one there; a list's item at `at`, or added at the end, in place of the one it names, if any
/// (an org pillar or a pillar by its id, a goal or an area of expertise by itself).
///
/// | item                  | at   | list before          | list after             |
/// | --------------------- | ---- | -------------------- | ---------------------- |
/// | expertise "tax"       | none | [payroll]            | [payroll, tax]         |
/// | goal hiring           | none | [sales, hiring]      | [sales, hiring]        |
/// | org pillar fear 30    | none | [fear 50, trust 50]  | [fear 30, trust 50]    |
/// | fact "12 years"       | 2    | [one]                | refused                |
/// | role ""               | —    | "Head of Payroll"    | none                   |
pub fn set_member(
    mut strategy: MemberStrategy,
    item: MemberItem,
    at: Option<usize>,
) -> Result<MemberStrategy, String> {
    match item {
        MemberItem::Role(text) => strategy.role = cleared(text),
        MemberItem::Instructions(text) => strategy.instructions = cleared(text),
        MemberItem::Expertise(area) => {
            // Trimmed as a text is; one already there keeps its place rather than coming twice.
            let area = area.trim().to_string();
            let named = strategy.expertise.iter().position(|had| *had == area);
            placed(
                &mut strategy.expertise,
                area,
                at.or(named),
                "area of expertise",
            )?
        }
        MemberItem::Fact(fact) => placed(&mut strategy.facts, fact, at, "fact")?,
        MemberItem::Goal(aim) => {
            let named = strategy.goals.iter().position(|had| *had == aim);
            placed(&mut strategy.goals, aim, at.or(named), "goal")?
        }
        MemberItem::OrgPillar(pick) => {
            let named = strategy
                .org_pillars
                .iter()
                .position(|had| had.id == pick.id);
            placed(&mut strategy.org_pillars, pick, at.or(named), "org pillar")?
        }
        MemberItem::Pillar(pillar) => {
            let named = strategy.pillars.iter().position(|had| had.id == pillar.id);
            placed(&mut strategy.pillars, pillar, at.or(named), "pillar")?
        }
        MemberItem::Example(example) => placed(&mut strategy.examples, example, at, "example")?,
    }
    Ok(strategy)
}

/// A member's `strategy` without the item at `at` in `list`, as [`remove_org`] does the org's.
///
///   facts [cv, talk], 1 → [cv]; goals [], 0 → refused
pub fn remove_member(
    mut strategy: MemberStrategy,
    list: MemberList,
    at: usize,
) -> Result<MemberStrategy, String> {
    match list {
        MemberList::Expertise => taken(&mut strategy.expertise, at, "area of expertise")?,
        MemberList::Facts => taken(&mut strategy.facts, at, "fact")?,
        MemberList::Goals => taken(&mut strategy.goals, at, "goal")?,
        MemberList::OrgPillars => taken(&mut strategy.org_pillars, at, "org pillar")?,
        MemberList::Pillars => taken(&mut strategy.pillars, at, "pillar")?,
        MemberList::Examples => taken(&mut strategy.examples, at, "example")?,
    }
    Ok(strategy)
}

/// A text as set: trimmed, or none when nothing is left. "  AI hiring agent " → "AI hiring
/// agent"; " " → none.
fn cleared(text: String) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// Puts `item` in `list` at `at` in place of the one there, or at its end without `at`.
fn placed<T>(list: &mut Vec<T>, item: T, at: Option<usize>, what: &str) -> Result<(), String> {
    let Some(at) = at else {
        list.push(item);
        return Ok(());
    };
    let Some(slot) = list.get_mut(at) else {
        return Err(past(at, list.len(), what));
    };
    *slot = item;
    Ok(())
}

/// Takes the item at `at` out of `list`.
fn taken<T>(list: &mut Vec<T>, at: usize, what: &str) -> Result<(), String> {
    if at >= list.len() {
        return Err(past(at, list.len(), what));
    }
    list.remove(at);
    Ok(())
}

/// Why `at` names no item of a list `len` long, places counted from 0:
/// "There is no goal at 3: the draft has 1 (0 to 0)."; "… has none." for an empty list.
fn past(at: usize, len: usize, what: &str) -> String {
    if len == 0 {
        return format!("There is no {what} at {at}: the draft has none.");
    }
    format!(
        "There is no {what} at {at}: the draft has {len} (0 to {}).",
        len - 1
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn goal(what: &str) -> Goal {
        Goal {
            what: what.into(),
            measure: None,
        }
    }

    fn audience(id: &str, name: &str) -> Audience {
        Audience {
            id: id.into(),
            name: name.into(),
            ..Audience::default()
        }
    }

    fn whats(strategy: &Strategy) -> Vec<&str> {
        strategy
            .goals
            .iter()
            .map(|goal| goal.what.as_str())
            .collect()
    }

    fn pick(id: &str, share: u8) -> Pick {
        Pick {
            id: id.into(),
            share: Some(share),
        }
    }

    #[test]
    fn adds_an_item_at_the_end_or_replaces_the_one_at_a_place() {
        let strategy = Strategy {
            goals: vec![goal("demos")],
            ..Strategy::default()
        };

        let added = set_org(strategy.clone(), OrgItem::Goal(goal("leads")), None).unwrap();
        let replaced = set_org(strategy, OrgItem::Goal(goal("leads")), Some(0)).unwrap();

        assert_eq!(whats(&added), ["demos", "leads"]);
        assert_eq!(whats(&replaced), ["leads"]);
    }

    #[test]
    fn replaces_an_audience_by_its_id() {
        let strategy = Strategy {
            audiences: vec![audience("founders", "Founders"), audience("cfo", "CFOs")],
            ..Strategy::default()
        };

        let set = set_org(
            strategy,
            OrgItem::Audience(audience("cfo", "Finance leads")),
            None,
        )
        .unwrap();

        let names: Vec<&str> = set.audiences.iter().map(|one| one.name.as_str()).collect();
        assert_eq!(names, ["Founders", "Finance leads"]);
    }

    #[test]
    fn sets_a_text_trimmed_and_clears_an_empty_one() {
        let strategy = Strategy::default();

        let set_one = set_org(
            strategy,
            OrgItem::Category("  AI hiring agent ".into()),
            None,
        )
        .unwrap();
        let cleared = set_org(set_one.clone(), OrgItem::Category(" ".into()), None).unwrap();

        assert_eq!(
            set_one.positioning.category.as_deref(),
            Some("AI hiring agent")
        );
        assert_eq!(cleared.positioning.category, None);
    }

    #[test]
    fn removes_the_item_at_a_place() {
        let strategy = Strategy {
            goals: vec![goal("demos"), goal("leads")],
            ..Strategy::default()
        };

        let removed = remove_org(strategy, OrgList::Goals, 0).unwrap();

        assert_eq!(whats(&removed), ["leads"]);
    }

    #[test]
    fn refuses_a_place_past_the_end_saying_why() {
        let strategy = Strategy {
            goals: vec![goal("demos")],
            ..Strategy::default()
        };

        assert_eq!(
            set_org(strategy.clone(), OrgItem::Goal(goal("leads")), Some(3)).unwrap_err(),
            "There is no goal at 3: the draft has 1 (0 to 0)."
        );
        assert_eq!(
            remove_org(Strategy::default(), OrgList::Pillars, 0).unwrap_err(),
            "There is no pillar at 0: the draft has none."
        );
        assert_eq!(
            remove_org(strategy, OrgList::Goals, 1).unwrap_err(),
            "There is no goal at 1: the draft has 1 (0 to 0)."
        );
    }

    #[test]
    fn reads_an_item_by_its_kind() {
        let item: OrgItem =
            serde_json::from_str(r#"{ "kind": "category", "value": "AI hiring agent" }"#).unwrap();
        let goal: OrgItem = serde_json::from_str(
            r#"{ "kind": "goal", "value": { "what": "demo requests", "measure": "40 a quarter" } }"#,
        )
        .unwrap();
        let pick: MemberItem = serde_json::from_str(
            r#"{ "kind": "org-pillar", "value": { "id": "fear", "share": 50 } }"#,
        )
        .unwrap();

        assert!(matches!(item, OrgItem::Category(text) if text == "AI hiring agent"));
        assert!(
            matches!(goal, OrgItem::Goal(goal) if goal.measure.as_deref() == Some("40 a quarter"))
        );
        assert!(matches!(pick, MemberItem::OrgPillar(pick) if pick.share == Some(50)));
    }

    #[test]
    fn adds_a_members_item_once_replacing_the_one_it_names() {
        let strategy = MemberStrategy {
            expertise: vec!["payroll".into()],
            goals: vec![Aim::Sales, Aim::Hiring],
            org_pillars: vec![pick("fear", 50), pick("trust", 50)],
            ..MemberStrategy::default()
        };

        let set = [
            MemberItem::Expertise(" tax ".into()),
            MemberItem::Expertise("payroll".into()),
            MemberItem::Goal(Aim::Hiring),
            MemberItem::OrgPillar(pick("fear", 30)),
        ]
        .into_iter()
        .try_fold(strategy, |strategy, item| set_member(strategy, item, None))
        .unwrap();

        assert_eq!(set.expertise, ["payroll", "tax"]);
        assert_eq!(set.goals, [Aim::Sales, Aim::Hiring], "hiring not twice");
        assert_eq!(set.org_pillars, [pick("fear", 30), pick("trust", 50)]);
    }

    #[test]
    fn sets_and_clears_a_members_text_and_removes_an_item() {
        let strategy = MemberStrategy {
            facts: vec![Fact {
                text: "12 years at PwC Cairo".into(),
                source: None,
            }],
            ..MemberStrategy::default()
        };

        let set = set_member(strategy, MemberItem::Role(" Head of Payroll ".into()), None).unwrap();
        let cleared = set_member(set.clone(), MemberItem::Role("".into()), None).unwrap();
        let removed = remove_member(set.clone(), MemberList::Facts, 0).unwrap();

        assert_eq!(set.role.as_deref(), Some("Head of Payroll"));
        assert_eq!(cleared.role, None);
        assert!(removed.facts.is_empty());
        assert_eq!(
            remove_member(set, MemberList::Goals, 0).unwrap_err(),
            "There is no goal at 0: the draft has none."
        );
    }
}

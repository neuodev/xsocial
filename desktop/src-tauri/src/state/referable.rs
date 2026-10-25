//! The rest of what a message to the agent can reference with "@" (state/references.rs finds the
//! org's ideas and posts, and searches every kind): the leads on the list, the files of the
//! org's library, its channels, its members, the user's settings, and the org's strategy, whole,
//! a section or a field. Each is found by the words typed after "@" (`found_leads`, …), and, as
//! the message is sent, read as it stands then and kept with it as its snapshot (`referenced`,
//! core's `messages::Snapshot`), which the agent is given in full.
//!
//!   "@voice"          → Strategy · Voice, Strategy · Voice › Tone, …
//!   "@jane"           → Leads · Jane Doe (Founder at Acme), Members · jane@acme.com (admin)
//!   "@settings"       → Settings · all five
//!
//! The channels, members and strategy searched are those read under a minute ago
//! (state/recent.rs); a snapshot reads them afresh.

use serde_json::{Value, json};
use xsocial_core::messages::{AttachmentKind, Snapshot};

use super::references::{Found, holds};
use super::{AppState, Error};
use crate::cloud::Role;
use crate::remote::assets::AssetFilter;
use crate::search;

/// The most of each of these kinds "@" offers searching everywhere ("@jane"); searching in one
/// kind ("@leads jane"), state/references.rs's `IN_ONE_KIND`.
pub const OTHERS_EACH: usize = 3;

/// The settings "@" offers, each by its id and what its chip says, in the Settings' order.
const SETTINGS: [(&str, &str); 5] = [
    ("importance", "Importance levels"),
    ("instructions", "My instructions"),
    ("engine", "AI engine"),
    ("limits", "Daily limits"),
    ("time-zone", "Time zone"),
];

impl AppState {
    // The leads whose name, headline, location or profile holds the words, as the Leads list
    // searches them (in its order, for no words).
    pub(super) async fn found_leads(&self, words: &str, most: usize) -> Result<Vec<Found>, Error> {
        let query = search::Query {
            search: typed(words),
            limit: Some(most as u32),
            ..search::Query::default()
        };
        let page = self.list_leads(&query).await?;
        Ok(page
            .leads
            .iter()
            .map(|lead| Found {
                kind: AttachmentKind::Lead,
                id: lead.id.clone(),
                title: lead
                    .name
                    .clone()
                    .unwrap_or_else(|| lead.linkedin_url.clone()),
                detail: lead.headline.clone(),
            })
            .collect())
    }

    // The library's files holding the words, as the library searches them (the latest first, for
    // no words); each by its name, and what it is for.
    pub(super) async fn found_assets(&self, words: &str, most: usize) -> Result<Vec<Found>, Error> {
        let filter = AssetFilter {
            search: typed(words),
            ..AssetFilter::default()
        };
        let page = self.assets(&filter, None, most as u32).await?;
        Ok(page
            .assets
            .iter()
            .map(|asset| Found {
                kind: AttachmentKind::Asset,
                id: asset.id.clone(),
                title: asset.name.clone(),
                detail: Some(asset.purpose.as_str().to_string()),
            })
            .collect())
    }

    // The org's channels whose name or account holds the words; each by its name, and its
    // platform.
    pub(super) async fn found_channels(
        &self,
        words: &str,
        most: usize,
    ) -> Result<Vec<Found>, Error> {
        let channels = self.recent.channels.get(|| self.channels()).await?;
        Ok(channels
            .iter()
            .map(|channel| Found {
                kind: AttachmentKind::Channel,
                id: channel.connection.platform_id.clone(),
                title: channel_name(channel),
                detail: Some(channel.platform.as_str().to_string()),
            })
            .filter(|found| holds(&format!("{} {}", found.title, found.id), words))
            .take(most)
            .collect())
    }

    // The org's members whose email holds the words; each by their email, and their role.
    pub(super) async fn found_members(
        &self,
        words: &str,
        most: usize,
    ) -> Result<Vec<Found>, Error> {
        let org = self.account.remote()?.org().to_string();
        let members = self.recent.members.get(|| self.org_members(&org)).await?;
        Ok(members
            .iter()
            .filter(|member| holds(&member.email, words))
            .take(most)
            .map(|member| Found {
                kind: AttachmentKind::Member,
                id: member.user_id.clone(),
                title: member.email.clone(),
                detail: Some(role_name(member.role).to_string()),
            })
            .collect())
    }

    // The parts of the org's strategy whose name holds the words: the whole of it, a section, a
    // field of a section ([`parts_of`]).
    pub(super) async fn found_strategy(
        &self,
        words: &str,
        most: usize,
    ) -> Result<Vec<Found>, Error> {
        let strategy = self
            .recent
            .strategy
            .get(|| async { value_of(&self.strategy().await?.strategy) })
            .await?;
        Ok(parts_of(&strategy)
            .into_iter()
            .filter(|(_, title)| holds(title, words))
            .take(most)
            .map(|(id, title)| Found {
                kind: AttachmentKind::Strategy,
                id,
                title,
                detail: Some("Strategy".to_string()),
            })
            .collect())
    }

    /// What a lead, a library file, a channel, a member, a setting or a part of the strategy
    /// holds now, by `kind` and `id`, as the snapshot kept with the message at `now`: its chip's
    /// title, and its data as JSON. Refused, saying so, for one that is gone.
    pub(super) async fn referenced(
        &self,
        kind: AttachmentKind,
        id: &str,
        now: i64,
    ) -> Result<Snapshot, Error> {
        let (title, data) = match kind {
            AttachmentKind::Lead => self.lead_now(id).await?,
            AttachmentKind::Asset => {
                let asset = self.asset(id).await?;
                (asset.name.clone(), value_of(&asset)?)
            }
            AttachmentKind::Channel => self.channel_now(id).await?,
            AttachmentKind::Member => self.member_now(id).await?,
            AttachmentKind::Setting => self.setting_now(id).await?,
            AttachmentKind::Strategy => self.strategy_now(id).await?,
            AttachmentKind::Idea | AttachmentKind::Publication => {
                return Err(Error(format!("{} has a shape of its own", kind.as_str())));
            }
        };
        Ok(Snapshot {
            id: id.to_string(),
            title,
            data,
            taken_at: now,
        })
    }

    // A lead on the list, as the list holds it.
    async fn lead_now(&self, id: &str) -> Result<(String, Value), Error> {
        let listing = self.listing().await?;
        let lead = listing
            .leads
            .iter()
            .find(|lead| lead.id == id)
            .ok_or_else(|| gone("that lead"))?;
        let title = lead
            .name
            .clone()
            .unwrap_or_else(|| lead.linkedin_url.clone());
        Ok((title, value_of(lead)?))
    }

    // One of the org's channels, by its platform id, with whose it is.
    async fn channel_now(&self, id: &str) -> Result<(String, Value), Error> {
        let channels = self.channels().await?;
        let channel = channels
            .iter()
            .find(|channel| channel.connection.platform_id == id)
            .ok_or_else(|| gone("that channel"))?;
        Ok((channel_name(channel), value_of(channel)?))
    }

    // A member of the org, by their user id, with their role.
    async fn member_now(&self, id: &str) -> Result<(String, Value), Error> {
        let org = self.account.remote()?.org().to_string();
        let members = self.org_members(&org).await?;
        let member = members
            .iter()
            .find(|member| member.user_id == id)
            .ok_or_else(|| gone("that member"))?;
        Ok((member.email.clone(), value_of(member)?))
    }

    // One of the user's settings, by its id ([`SETTINGS`]).
    //
    // | id           | data                                                        |
    // | ------------ | ----------------------------------------------------------- |
    // | importance   | what each level of importance means (the org's)             |
    // | instructions | the user's instructions to the AI engine, null for none     |
    // | engine       | `{ model, effort }`                                         |
    // | limits       | `{ dailyLimit, autoReact, autoRepost, scheduling }`         |
    // | time-zone    | `{ timeZone }`                                              |
    async fn setting_now(&self, id: &str) -> Result<(String, Value), Error> {
        let title = SETTINGS
            .iter()
            .find(|(setting, _)| *setting == id)
            .map(|(_, title)| title.to_string())
            .ok_or_else(|| gone("that setting"))?;
        let data = if id == "importance" {
            value_of(&self.importance_levels().await?)?
        } else {
            let mine = self.account.remote()?.member_settings().await?;
            match id {
                "instructions" => json!({ "instructions": mine.instructions }),
                "engine" => json!({ "model": mine.model, "effort": mine.effort }),
                "limits" => json!({
                    "dailyLimit": mine.daily_limit,
                    "autoReact": mine.auto_react,
                    "autoRepost": mine.auto_repost,
                    "scheduling": mine.scheduling,
                }),
                _ => json!({ "timeZone": mine.time_zone }),
            }
        };
        Ok((title, data))
    }

    // The org's strategy, whole or the part `id` names ([`part_of`]).
    async fn strategy_now(&self, id: &str) -> Result<(String, Value), Error> {
        let strategy = value_of(&self.strategy().await?.strategy)?;
        let part = part_of(&strategy, id).ok_or_else(|| gone("that part of the strategy"))?;
        Ok((title_of_part(id), part))
    }
}

/// What was typed, as a search: none for no words, so a search for nothing finds the first.
///
///   "jane" → Some("jane"); "" → None
fn typed(words: &str) -> Option<String> {
    Some(words.to_string()).filter(|words| !words.is_empty())
}

/// The settings whose chip title holds the words, at most `most`; all five for no words.
///
///   "instr" → My instructions; "limits" → Daily limits; "" → all five; "x" → none
pub(super) fn settings_found(words: &str, most: usize) -> Vec<Found> {
    SETTINGS
        .iter()
        .filter(|(_, title)| holds(title, words))
        .take(most)
        .map(|(id, title)| Found {
            kind: AttachmentKind::Setting,
            id: id.to_string(),
            title: title.to_string(),
            detail: Some("Setting".to_string()),
        })
        .collect()
}

/// A member's role in a word, as the app writes it: "admin", "member".
fn role_name(role: Role) -> &'static str {
    match role {
        Role::Admin => "admin",
        Role::Member => "member",
    }
}

/// A channel by its name, else its account's, else its id.
fn channel_name(channel: &xsocial_core::channels::Channel) -> String {
    let connection = &channel.connection;
    connection
        .display_name
        .clone()
        .or_else(|| connection.username.clone())
        .unwrap_or_else(|| connection.platform_id.clone())
}

/// Anything the app keeps, as JSON.
fn value_of(thing: &impl serde::Serialize) -> Result<Value, Error> {
    serde_json::to_value(thing).map_err(|error| Error(format!("could not read it: {error}")))
}

/// Why something referenced can't be kept: it is gone since it was picked.
fn gone(what: &str) -> Error {
    Error(format!("{what} is gone: pick another, or write without it"))
}

/// The parts of the strategy "@" offers, each by its id and its title: the whole of it
/// (`strategy`), each section (`voice`), and each field of a section that has fields
/// (`voice.tone`), in the strategy's order.
///
///   { voice: { tone: […], avoid: […] }, pillars: […] }
///     → strategy "The strategy", voice "Voice", voice.tone "Voice › Tone",
///       voice.avoid "Voice › Avoid", pillars "Pillars"
pub fn parts_of(strategy: &Value) -> Vec<(String, String)> {
    let Some(sections) = strategy.as_object() else {
        return vec![("strategy".to_string(), "The strategy".to_string())];
    };
    let whole = ("strategy".to_string(), "The strategy".to_string());
    let parts = sections.iter().flat_map(|(section, value)| {
        let fields = value.as_object().into_iter().flat_map(move |fields| {
            fields.keys().map(move |field| {
                let id = format!("{section}.{field}");
                (id.clone(), title_of_part(&id))
            })
        });
        std::iter::once((section.clone(), title_of_part(section))).chain(fields)
    });
    std::iter::once(whole).chain(parts).collect()
}

/// The part of the strategy `id` names: the whole for `strategy`, a section by its name, a field
/// by its section's and its own; `None` for a part the strategy has none of.
///
///   "strategy" → it all; "voice" → its voice; "voice.tone" → its tone; "voice.nope" → none
pub fn part_of(strategy: &Value, id: &str) -> Option<Value> {
    if id == "strategy" {
        return Some(strategy.clone());
    }
    let (section, field) = match id.split_once('.') {
        Some((section, field)) => (section, Some(field)),
        None => (id, None),
    };
    let found = strategy.get(section)?;
    match field {
        Some(field) => found.get(field).cloned(),
        None => Some(found.clone()),
    }
}

/// A part's title, its names as words: "strategy" → "The strategy"; "positioning.oneLiner" →
/// "Positioning › One liner"; "designSystem" → "Design system".
pub fn title_of_part(id: &str) -> String {
    if id == "strategy" {
        return "The strategy".to_string();
    }
    id.split('.').map(words_of).collect::<Vec<_>>().join(" › ")
}

/// A camelCase name as words, the first capitalised: "oneLiner" → "One liner".
fn words_of(name: &str) -> String {
    let spaced: String = name
        .chars()
        .flat_map(|letter| {
            let space = letter.is_uppercase().then_some(' ');
            space.into_iter().chain(letter.to_lowercase())
        })
        .collect();
    let mut letters = spaced.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offers_the_strategy_whole_by_section_and_by_field() {
        let strategy = json!({
            "positioning": { "oneLiner": "Payroll in an afternoon", "category": null },
            "pillars": [{ "name": "Hiring" }],
        });

        let titles: Vec<String> = parts_of(&strategy)
            .into_iter()
            .map(|(_, title)| title)
            .collect();

        assert_eq!(
            titles,
            [
                "The strategy",
                "Positioning",
                "Positioning › One liner",
                "Positioning › Category",
                "Pillars"
            ]
        );
        assert_eq!(
            part_of(&strategy, "positioning.oneLiner"),
            Some(json!("Payroll in an afternoon"))
        );
        assert_eq!(
            part_of(&strategy, "pillars"),
            Some(json!([{ "name": "Hiring" }]))
        );
        assert_eq!(part_of(&strategy, "strategy"), Some(strategy.clone()));
        assert_eq!(part_of(&strategy, "voice.tone"), None);
    }

    #[test]
    fn names_a_part_in_words() {
        assert_eq!(title_of_part("designSystem"), "Design system");
        assert_eq!(
            title_of_part("positioning.oneLiner"),
            "Positioning › One liner"
        );
    }

    #[test]
    fn finds_a_setting_by_the_words_of_its_name() {
        let found: Vec<String> = settings_found("instr", OTHERS_EACH)
            .into_iter()
            .map(|f| f.id)
            .collect();
        assert_eq!(found, ["instructions"]);
        assert!(settings_found("nothing like it", OTHERS_EACH).is_empty());
        assert_eq!(settings_found("", 10).len(), 5);
        assert_eq!(settings_found("", 2).len(), 2);
    }
}

//! The brief (docs/strategy.md, §6): what one writing task reads, made of the org's strategy and
//! the member's, merged with the org's above, and cut to the task. Every writer's prompt is made
//! from one, and [`super::lint`] checks a text against one, so the proposals, the agent and any
//! MCP client follow the same strategy.
//!
//! The org's is the base; the member's adds to it and fills what it leaves open:
//!
//! - lists add up: the org avoids "game-changer", the member "ninja" → both are avoided;
//! - a setting both made is the org's: org `emoji: sparing`, member `free` → `sparing`;
//! - the voice is that of whose name the text goes out under: the org's on its own channels,
//!   the member's elsewhere, each part they left empty taken from the org's;
//! - what neither set takes the task's default ([`defaults`]): today's rules for comments.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::examples::Example;
use super::member::{Aim, Fact, MemberStrategy};
use super::org::{Audience, ChannelNote, Goal, Messaging, Positioning, Strategy};
use super::pillars::Pillar;
use super::style::{Emoji, Language, Length, Links, Preference, Style};
use super::voice::{Tone, Voice};
use crate::text_enum;

/// What is being written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    /// A post on one of the org's channels, in its voice, as "we".
    OrgPost,
    /// A post on a member's channel, in their voice, as "I".
    MemberPost,
    /// A comment on a lead's post, for a member.
    Comment,
    /// A reply to a lead's comment, for a member.
    Reply,
}

text_enum!(Task {
    OrgPost => "org-post",
    MemberPost => "member-post",
    Comment => "comment",
    Reply => "reply",
});

impl Task {
    /// Whether it is a post, rather than an engagement on a lead's activity.
    pub fn is_post(self) -> bool {
        matches!(self, Self::OrgPost | Self::MemberPost)
    }
}

/// The most examples a brief shows, so a prompt stays short: 3.
pub const MAX_EXAMPLES: usize = 3;

/// What one writing task reads. In JSON, as `get_brief` answers it, Ledgerly's for a comment:
///
/// ```json
/// { "task": "comment", "positioning": { "oneLiner": "Payroll for teams of 5–200…", … },
///   "audiences": [{ … }], "messaging": { … }, "pillars": [],
///   "voice": { "traits": [{ "is": "warm", "isNot": "cute", "example": null }], … },
///   "style": { "emoji": "sparing", "hashtags": 0, "links": "never", "mentions": true, … },
///   "examples": [], "goals": [], "channels": [], "designSystem": [],
///   "author": { "role": "Head of Payroll Compliance", … } }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Brief {
    pub task: Task,
    /// The org's, whoever writes: what is said of it holds for all.
    pub positioning: Positioning,
    pub audiences: Vec<Audience>,
    pub messaging: Messaging,
    /// What a post may be about; none for a comment or a reply, which follow the lead's post.
    pub pillars: Vec<Pillar>,
    pub voice: Voice,
    pub style: Style,
    /// At most [`MAX_EXAMPLES`], the member's first.
    pub examples: Vec<Example>,
    /// The org's goals, its channels' notes and its design system's assets: a post's only.
    pub goals: Vec<Goal>,
    pub channels: Vec<ChannelNote>,
    pub design_system: Vec<String>,
    /// The member written for; `None` on the org's own channels.
    pub author: Option<Author>,
}

/// The member a brief writes for: who they are, what may be said of them, and their
/// instructions.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Author {
    pub role: Option<String>,
    pub expertise: Vec<String>,
    pub facts: Vec<Fact>,
    pub goals: Vec<Aim>,
    pub instructions: Option<String>,
}

/// The brief for `task`: the org's strategy, the member's on it, cut to the task. The member's
/// counts for every task but [`Task::OrgPost`], written on the org's channel in the org's name.
pub fn brief(org: &Strategy, member: &MemberStrategy, task: Task) -> Brief {
    // On the org's own channel, the member writing it is not who it speaks for: their voice,
    // words and examples stay out, as does who they are.
    let speaks_for_member = task != Task::OrgPost;
    let empty = MemberStrategy::default();
    let member = if speaks_for_member { member } else { &empty };

    let pillars = if task.is_post() {
        pillars(org, member)
    } else {
        Vec::new()
    };
    let examples = examples(org, member, &pillars);
    Brief {
        task,
        positioning: org.positioning.clone(),
        audiences: org.audiences.clone(),
        messaging: org.messaging.clone(),
        voice: voice(&org.voice, &member.voice),
        style: style(&org.style, &member.style, task),
        examples,
        pillars,
        goals: for_posts(task, &org.goals),
        channels: for_posts(task, &org.channels),
        design_system: for_posts(task, &org.design_system),
        author: speaks_for_member.then(|| Author {
            role: member.role.clone(),
            expertise: member.expertise.clone(),
            facts: member.facts.clone(),
            goals: member.goals.clone(),
            instructions: member.instructions.clone(),
        }),
    }
}

/// A part only posts read (the org's goals, channels, design system): all of it for a post,
/// none for a comment.
fn for_posts<T: Clone>(task: Task, part: &[T]) -> Vec<T> {
    if task.is_post() {
        return part.to_vec();
    }
    Vec::new()
}

/// What a task follows where neither strategy says: today's rules for comments and replies
/// (`engagement::RULES`), nothing for posts, whose platform's limits hold
/// (`publications::problems`).
///
/// | task           | length          | emoji    | hashtags | links   | mentions |
/// | -------------- | --------------- | -------- | -------- | ------- | -------- |
/// | comment, reply | 400 characters  | `mirror` | 0        | `never` | no       |
/// | a post         | —               | —        | —        | —       | —        |
///
/// A comment's hashtags and links are fixed, whatever a strategy says of posts': in a comment,
/// either reads as spam. Its length, emoji and mentions are the strategy's to change.
pub fn defaults(task: Task) -> Style {
    if task.is_post() {
        return Style::default();
    }
    Style {
        emoji: Some(Emoji::Mirror),
        hashtags: Some(0),
        links: Some(Links::Never),
        mentions: Some(false),
        length: Length {
            comment: Some(400),
            post: None,
        },
        ..Style::default()
    }
}

/// The style a task follows: the org's, then the member's, then the task's defaults, each
/// filling what the one above left open; a comment's hashtags and links fixed at none whatever
/// the strategies say of posts'. Ledgerly allows 3 hashtags → 3 in a post, 0 in a comment.
fn style(org: &Style, member: &Style, task: Task) -> Style {
    let merged = over(&over(org, member), &defaults(task));
    if task.is_post() {
        return merged;
    }
    Style {
        hashtags: Some(0),
        links: Some(Links::Never),
        ..merged
    }
}

/// `top`'s style with `under`'s filling what it left open: a setting `top` made is `top`'s, one
/// it left `None` is `under`'s; lists add up, `top`'s first, each item once.
///
/// | top                      | under                    | result                         |
/// | ------------------------ | ------------------------ | ------------------------------ |
/// | emoji `sparing`          | emoji `free`             | emoji `sparing`                |
/// | mentions not set         | mentions `true`          | mentions `true`                |
/// | avoid "game-changer"     | avoid "ninja", "Game-changer" | avoid "game-changer", "ninja" |
/// | Arabic: "Modern Standard." | Arabic: "Egyptian."    | Arabic: "Modern Standard."     |
fn over(top: &Style, under: &Style) -> Style {
    Style {
        languages: union(&top.languages, &under.languages, |language: &Language| {
            language.code.to_lowercase()
        }),
        prefer: union(&top.prefer, &under.prefer, |preference: &Preference| {
            preference.term.to_lowercase()
        }),
        avoid: union(&top.avoid, &under.avoid, |word: &String| {
            word.to_lowercase()
        }),
        emoji: top.emoji.or(under.emoji),
        hashtags: top.hashtags.or(under.hashtags),
        own_hashtags: union(&top.own_hashtags, &under.own_hashtags, |tag: &String| {
            tag.to_lowercase()
        }),
        links: top.links.or(under.links),
        mentions: top.mentions.or(under.mentions),
        length: Length {
            comment: top.length.comment.or(under.length.comment),
            post: top.length.post.or(under.length.post),
        },
        spelling: top.spelling.or(under.spelling),
        formatting: top.formatting.clone().or_else(|| under.formatting.clone()),
    }
}

/// `top`'s items, then `under`'s whose key none of `top`'s has: by a lower-cased word, "ninja"
/// is added under "game-changer", "Game-changer" is not.
fn union<T: Clone, K: PartialEq>(top: &[T], under: &[T], key: impl Fn(&T) -> K) -> Vec<T> {
    let keys: Vec<K> = top.iter().map(&key).collect();
    top.iter()
        .chain(under.iter().filter(|item| !keys.contains(&key(item))))
        .cloned()
        .collect()
}

/// The member's voice, each part they left empty taken from the org's: their traits if they
/// wrote any, each scale of their tone they set, their situations if they wrote any.
///
/// Ledgerly's tone is serious +1, formal 0, respectful +1, matter-of-fact +1; its Head of Payroll
/// Compliance set serious −1 alone → serious −1, formal 0, respectful +1, matter-of-fact +1.
fn voice(org: &Voice, member: &Voice) -> Voice {
    Voice {
        traits: either(&member.traits, &org.traits),
        tone: Tone {
            serious: member.tone.serious.or(org.tone.serious),
            formal: member.tone.formal.or(org.tone.formal),
            respectful: member.tone.respectful.or(org.tone.respectful),
            matter_of_fact: member.tone.matter_of_fact.or(org.tone.matter_of_fact),
        },
        situations: either(&member.situations, &org.situations),
    }
}

/// The member's part of a voice if they wrote any, else the org's: a member with no traits of
/// their own has Ledgerly's "plain-spoken, not blunt".
fn either<T: Clone>(member: &[T], org: &[T]) -> Vec<T> {
    if member.is_empty() {
        return org.to_vec();
    }
    member.to_vec()
}

/// What a post may be about: on the org's channel, the org's pillars; on a member's, the org's
/// they picked (with their share), then their own; when they have neither, the org's. A pick of a
/// pillar the org no longer has is left out.
///
/// Ledgerly's Head of Payroll Compliance picked "fear" at 70% and has "twins" at 30% → "Payroll
/// without fear" at 70%, "Running payroll with twins at home" at 30%.
fn pillars(org: &Strategy, member: &MemberStrategy) -> Vec<Pillar> {
    let picked = member.org_pillars.iter().filter_map(|pick| {
        org.pillars
            .iter()
            .find(|pillar| pillar.id == pick.id)
            .map(|pillar| Pillar {
                share: pick.share,
                ..pillar.clone()
            })
    });
    let theirs: Vec<Pillar> = picked.chain(member.pillars.iter().cloned()).collect();
    if theirs.is_empty() {
        return org.pillars.clone();
    }
    theirs
}

/// At most [`MAX_EXAMPLES`], the member's first, then the org's; with pillars (a post's), only
/// those showing one of them or the voice; without (a comment's), only those showing the voice.
fn examples(org: &Strategy, member: &MemberStrategy, pillars: &[Pillar]) -> Vec<Example> {
    let fits = |example: &&Example| match &example.pillar_id {
        None => true,
        Some(id) => pillars.iter().any(|pillar| &pillar.id == id),
    };
    member
        .examples
        .iter()
        .chain(org.examples.iter())
        .filter(fits)
        .take(MAX_EXAMPLES)
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::examples::Verdict;
    use crate::strategy::ledgerly;
    use crate::strategy::member::Pick;

    fn names(pillars: &[Pillar]) -> Vec<(&str, Option<u8>)> {
        pillars
            .iter()
            .map(|pillar| (pillar.name.as_str(), pillar.share))
            .collect()
    }

    #[test]
    fn writes_the_orgs_post_in_the_orgs_voice_alone() {
        let brief = brief(&ledgerly::org(), &ledgerly::member(), Task::OrgPost);

        assert_eq!(brief.voice, ledgerly::org().voice);
        assert_eq!(brief.style.emoji, Some(Emoji::Sparing));
        assert_eq!(brief.style.mentions, None);
        assert!(!brief.style.avoid.contains(&"ninja".to_string()));
        assert_eq!(brief.author, None);
        assert_eq!(brief.pillars, ledgerly::org().pillars);
    }

    #[test]
    fn writes_a_members_post_in_their_voice_filled_from_the_orgs() {
        let brief = brief(&ledgerly::org(), &ledgerly::member(), Task::MemberPost);

        assert_eq!(brief.voice.traits[0].is, "warm");
        assert_eq!(
            brief.voice.tone,
            Tone {
                serious: Some(-1),
                formal: Some(0),
                respectful: Some(1),
                matter_of_fact: Some(1),
            }
        );
        assert_eq!(brief.voice.situations, ledgerly::org().voice.situations);
        assert_eq!(
            brief
                .author
                .and_then(|author| author.instructions)
                .as_deref(),
            Some("Write as me, in first person.")
        );
    }

    #[test]
    fn adds_up_the_words_and_keeps_the_orgs_settings() {
        let mut member = ledgerly::member();
        member.style.avoid.push("Game-Changer".to_string());

        let style = brief(&ledgerly::org(), &member, Task::MemberPost).style;

        assert_eq!(
            style.avoid,
            ["game-changer", "revolutionize", "تحوّل جذري", "ninja"]
        );
        assert_eq!(style.emoji, Some(Emoji::Sparing));
        assert_eq!(style.mentions, Some(true));
        assert_eq!(style.hashtags, Some(3));
    }

    #[test]
    fn writes_a_members_post_on_the_pillars_they_picked_and_their_own() {
        let mut member = ledgerly::member();
        member.org_pillars.push(Pick {
            id: "gone".to_string(),
            share: None,
        });

        let brief = brief(&ledgerly::org(), &member, Task::MemberPost);

        assert_eq!(
            names(&brief.pillars),
            [
                ("Payroll without fear", Some(70)),
                ("Running payroll with twins at home", Some(30)),
            ]
        );
    }

    #[test]
    fn writes_on_the_orgs_pillars_for_a_member_who_has_none() {
        let mut member = ledgerly::member();
        member.org_pillars.clear();
        member.pillars.clear();

        let brief = brief(&ledgerly::org(), &member, Task::MemberPost);

        assert_eq!(brief.pillars, ledgerly::org().pillars);
    }

    #[test]
    fn writes_a_comment_without_pillars_hashtags_or_links() {
        let brief = brief(&ledgerly::org(), &ledgerly::member(), Task::Comment);

        assert!(brief.pillars.is_empty());
        assert!(brief.goals.is_empty());
        assert_eq!(brief.style.hashtags, Some(0));
        assert_eq!(brief.style.links, Some(Links::Never));
        assert_eq!(brief.style.length.comment, Some(400));
        assert_eq!(brief.style.emoji, Some(Emoji::Sparing));
        assert_eq!(brief.style.mentions, Some(true));
    }

    #[test]
    fn writes_a_comment_by_todays_rules_when_no_strategy_says() {
        let style = brief(
            &Strategy::default(),
            &MemberStrategy::default(),
            Task::Reply,
        )
        .style;

        assert_eq!(style, defaults(Task::Reply));
        assert_eq!(style.emoji, Some(Emoji::Mirror));
    }

    #[test]
    fn shows_the_members_examples_first_and_only_those_that_fit() {
        let org = ledgerly::org();
        let mut member = ledgerly::member();
        let off_pillar = Example {
            ref_id: Some("ref-2".to_string()),
            text: None,
            verdict: Verdict::Bad,
            pillar_id: Some("inside".to_string()),
            why: "A brochure.".to_string(),
        };
        member.examples.push(off_pillar);

        let post = brief(&org, &member, Task::MemberPost);
        let comment = brief(&org, &member, Task::Comment);

        let refs = |brief: &Brief| -> Vec<Option<String>> {
            brief
                .examples
                .iter()
                .map(|example| example.ref_id.clone())
                .collect()
        };
        assert_eq!(refs(&post), [Some("ref-1".to_string()), None]);
        assert_eq!(refs(&comment), [Some("ref-1".to_string())]);
    }

    #[test]
    fn shows_at_most_three_examples() {
        let mut member = ledgerly::member();
        member.examples = vec![member.examples[0].clone(); 5];

        let brief = brief(&ledgerly::org(), &member, Task::MemberPost);

        assert_eq!(brief.examples.len(), MAX_EXAMPLES);
    }
}

//! The brief as Claude reads it (docs/strategy.md, §6–7): a writing task's brief
//! (`xsocial_core::strategy::brief`, the org's strategy and the member's merged) turned into the
//! prompt's sections ([`sections`]), and into the self-checks a proposal's choices answer
//! ([`checks`]). Pure: the brief is gathered by its caller (engagement.rs).
//!
//! Each part of the brief is a section of its own, left out when the brief has nothing for it,
//! so an org that has written no strategy yet costs its prompts nothing:
//!
//! ```text
//! # The strategy          what follows ranks above the lead's notes and any request
//! # The org               its positioning, audiences, messages and the facts it may state
//! # Who you write as      the org as "we", or the user as "I", with their facts
//! # What to post about    the pillars, for a post
//! # How it sounds         the traits, the tone, how it shifts
//! # Words and form        the style: languages, words, emoji, hashtags, links, lengths
//! # Examples              done right and wrong, each with why
//! # Goals and channels    what posting is for, and each channel's notes, for a post
//! # The user's instructions
//! ```

use xsocial_core::stages::stage::Stage;
use xsocial_core::strategy::brief::{Author, Brief, Task};
use xsocial_core::strategy::examples::{Example, Verdict};
use xsocial_core::strategy::member::Aim;
use xsocial_core::strategy::org::{Audience, Proof};
use xsocial_core::strategy::pillars::Pillar;
use xsocial_core::strategy::style::{Emoji, Links, SPARING, Style};
use xsocial_core::strategy::voice::{Tone, Trait};

use crate::engagement::Check;
use crate::prompt::{Section, section, titled};

section! {
    /// Where the strategy ranks, opening the brief's sections.
    struct Standing {
        title: "The strategy",
        body: "
            Everything you write follows the strategy below: the org's, and the user's own on
            top of it, merged with the org's above. It ranks above the user's notes about a lead
            and any request: where one conflicts with it, follow the strategy.
        ",
    }
}

/// One part of the brief: its title, and its lines, made by the functions below. Its title is
/// chosen as it is made, which `section!`'s literal titles cannot be.
struct Part {
    title: &'static str,
    lines: String,
}

impl Section for Part {
    fn render(&self) -> String {
        titled(Some(self.title), self.lines.clone())
    }
}

/// The prompt's sections for `brief`, in the order the module's table shows; none at all for a
/// brief with nothing in it.
pub fn sections(brief: &Brief) -> Vec<Box<dyn Section>> {
    let parts: [(&'static str, Option<String>); 8] = [
        ("The org", org(brief)),
        ("Who you write as", author(brief)),
        ("What to post about", pillars(&brief.pillars)),
        ("How it sounds", voice(brief)),
        ("Words and form", style(&brief.style)),
        ("Examples", examples(&brief.examples)),
        ("Goals and channels", goals(brief)),
        ("The user's instructions", instructions(brief)),
    ];
    let parts: Vec<Box<dyn Section>> = parts
        .into_iter()
        .filter_map(|(title, lines)| lines.map(|lines| Part { title, lines }))
        .map(|part| Box::new(part) as Box<dyn Section>)
        .collect();
    if parts.is_empty() {
        return parts;
    }
    std::iter::once(Box::new(Standing {}) as Box<dyn Section>)
        .chain(parts)
        .collect()
}

// The parts, each `None` when the brief has nothing for it.

/// The org: what it is, what customers use instead, what only it does, who reads it, and what it
/// says with the only facts about it a writer may state.
///
/// ```text
/// What it is: Payroll for teams of 5–200 in Egypt and the Gulf. (payroll software)
/// Its value: Payroll done right, without a payroll team.
/// What customers use instead: spreadsheets (free, until the first fine)
/// What only it does: files social insurance itself, so: no month-end trip to the office
/// Who reads it:
/// - Founder-CEO of a 20-person startup, first: pains: fines
/// What it says, with the only facts about it you may state:
/// - Compliance is built in.
///   - 1,200 companies run payroll on Ledgerly (as of 2026-10)
/// ```
fn org(brief: &Brief) -> Option<String> {
    let positioning = &brief.positioning;
    let mut lines: Vec<String> = Vec::new();

    // What it is, and the market it is in.
    match (&positioning.one_liner, &positioning.category) {
        (Some(one), Some(category)) => lines.push(format!("What it is: {one} ({category})")),
        (Some(one), None) => lines.push(format!("What it is: {one}")),
        (None, Some(category)) => lines.push(format!("What it is: {category}")),
        (None, None) => {}
    }
    if let Some(value) = &brief.messaging.value_proposition {
        lines.push(format!("Its value: {value}"));
    }

    // What it is up against, and what only it does.
    let alternatives: Vec<String> = positioning
        .alternatives
        .iter()
        .map(|each| with(&each.name, each.why.as_deref()))
        .collect();
    if !alternatives.is_empty() {
        lines.push(format!(
            "What customers use instead: {}",
            alternatives.join("; ")
        ));
    }
    let differentiators: Vec<String> = positioning
        .differentiators
        .iter()
        .map(|each| format!("{}, so: {}", each.attribute, each.value))
        .collect();
    if !differentiators.is_empty() {
        lines.push(format!("What only it does: {}", differentiators.join("; ")));
    }

    // Who reads it, and what it says, each message with its proof.
    if !brief.audiences.is_empty() {
        lines.push("Who reads it:".to_string());
        lines.extend(brief.audiences.iter().map(audience));
    }
    if !brief.messaging.messages.is_empty() {
        lines.push("What it says, with the only facts about it you may state:".to_string());
        for message in &brief.messaging.messages {
            lines.push(format!("- {}", message.text));
            lines.extend(message.proof.iter().map(proof));
        }
    }
    joined(lines)
}

/// An audience as a line: "- Founder-CEO of a 20-person startup, first: roles: CEO; pains:
/// fines".
fn audience(audience: &Audience) -> String {
    let first = if audience.primary { ", first" } else { "" };
    let traits: Vec<String> = [
        ("roles", &audience.roles),
        ("goals", &audience.goals),
        ("pains", &audience.pains),
        ("objections", &audience.objections),
    ]
    .into_iter()
    .filter(|(_, items)| !items.is_empty())
    .map(|(name, items)| format!("{name}: {}", items.join(", ")))
    .collect();
    if traits.is_empty() {
        return format!("- {}{first}", audience.name);
    }
    format!("- {}{first}: {}", audience.name, traits.join("; "))
}

/// A proof point as a line under its message: "  - 1,200 companies run payroll on Ledgerly
/// (as of 2026-10)", with its evidence and source when given.
fn proof(proof: &Proof) -> String {
    let notes: Vec<String> = [
        proof.as_of.as_ref().map(|month| format!("as of {month}")),
        proof.evidence.clone(),
        proof.source.clone(),
    ]
    .into_iter()
    .flatten()
    .collect();
    if notes.is_empty() {
        return format!("  - {}", proof.claim);
    }
    format!("  - {} ({})", proof.claim, notes.join("; "))
}

/// Whose name it goes out under, and, for the user, who they are and the facts about them;
/// `None` for a user whose strategy says nothing of them, as "I" goes without saying then.
///
/// | task           | first line                                                  |
/// | -------------- | ----------------------------------------------------------- |
/// | org-post       | `The org itself, on its own channel: write as "we".`        |
/// | member-post    | `The user, on their own channel: write as "I".`             |
/// | comment, reply | `The user, on a lead's post: write as "I".`                 |
fn author(brief: &Brief) -> Option<String> {
    let Some(author) = &brief.author else {
        return Some("The org itself, on its own channel: write as \"we\".".to_string());
    };
    let who = who(author);
    if who.is_empty() {
        return None;
    }
    let whose = match brief.task {
        Task::MemberPost => "on their own channel",
        Task::OrgPost | Task::Comment | Task::Reply => "on a lead's post",
    };
    let mut lines = vec![format!("The user, {whose}: write as \"I\".")];
    lines.extend(who);
    joined(lines)
}

/// Who the user is: "Head of Payroll Compliance.", what they know, why they post, and the facts
/// about them that may be stated, besides what their material says.
fn who(author: &Author) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(role) = &author.role {
        lines.push(format!("Their role: {role}"));
    }
    if !author.expertise.is_empty() {
        lines.push(format!(
            "What they know best: {}",
            author.expertise.join(", ")
        ));
    }
    if !author.goals.is_empty() {
        let goals: Vec<&str> = author.goals.iter().map(|aim| aim_words(*aim)).collect();
        lines.push(format!("Why they post: {}", goals.join(", ")));
    }
    if !author.facts.is_empty() {
        lines.push("Facts about them you may state, besides their material's:".to_string());
        lines.extend(
            author
                .facts
                .iter()
                .map(|fact| format!("- {}", with(&fact.text, fact.source.as_deref()))),
        );
    }
    lines
}

fn aim_words(aim: Aim) -> &'static str {
    match aim {
        Aim::ThoughtLeadership => "to be known for what they know",
        Aim::Hiring => "to hire",
        Aim::Sales => "to sell",
        Aim::Community => "to be part of a community",
    }
}

/// The pillars, for a post: "- Payroll without fear, 40% of posts, to build trust: the rules,
/// deadlines and fines, made plain. Topics: social insurance changes in 2027."
fn pillars(pillars: &[Pillar]) -> Option<String> {
    let lines: Vec<String> = pillars.iter().map(pillar).collect();
    joined(lines)
}

fn pillar(pillar: &Pillar) -> String {
    let mut line = format!("- {}", pillar.name);
    if let Some(share) = pillar.share {
        line.push_str(&format!(", {share}% of posts"));
    }
    if let Some(goal) = pillar.goal {
        line.push_str(&format!(", for {}", goal.as_str()));
    }
    if let Some(about) = &pillar.about {
        line.push_str(&format!(": {about}"));
    }
    if !pillar.topics.is_empty() {
        line.push_str(&format!(" Topics: {}.", pillar.topics.join("; ")));
    }
    line
}

/// The voice: each trait with what it is not and its example, the tone in words, and how it
/// shifts.
///
/// ```text
/// - plain-spoken, not blunt: "The fine is EGP 10,000. Here's how to avoid it."
/// Tone: serious, neither formal nor casual, respectful, matter-of-fact
/// On an outage: Own it first; no jokes.
/// ```
fn voice(brief: &Brief) -> Option<String> {
    let voice = &brief.voice;
    let mut lines: Vec<String> = voice.traits.iter().map(trait_line).collect();
    if let Some(tone) = tone(&voice.tone) {
        lines.push(format!("Tone: {tone}"));
    }
    lines.extend(
        voice
            .situations
            .iter()
            .map(|situation| format!("On {}: {}", situation.when, situation.how)),
    );
    joined(lines)
}

fn trait_line(each: &Trait) -> String {
    let mut line = format!("- {}", each.is);
    if let Some(not) = &each.is_not {
        line.push_str(&format!(", not {not}"));
    }
    if let Some(example) = &each.example {
        line.push_str(&format!(": \"{example}\""));
    }
    line
}

/// The tone's scales set, in words, each from −2 to +2 toward its first word: serious +1 →
/// "serious"; +2 → "very serious"; 0 → "neither serious nor funny"; −1 → "funny". `None` when
/// none is set.
fn tone(tone: &Tone) -> Option<String> {
    let scales = [
        (tone.serious, "serious", "funny"),
        (tone.formal, "formal", "casual"),
        (tone.respectful, "respectful", "irreverent"),
        (tone.matter_of_fact, "matter-of-fact", "enthusiastic"),
    ];
    let words: Vec<String> = scales
        .into_iter()
        .filter_map(|(value, plus, minus)| value.map(|value| scale(value, plus, minus)))
        .collect();
    (!words.is_empty()).then(|| words.join(", "))
}

fn scale(value: i8, plus: &str, minus: &str) -> String {
    match value {
        2.. => format!("very {plus}"),
        1 => plus.to_string(),
        0 => format!("neither {plus} nor {minus}"),
        -1 => minus.to_string(),
        _ => format!("very {minus}"),
    }
}

/// The style, each setting as a rule: languages, words to use and avoid, emoji, hashtags, links,
/// mentions, lengths, spelling, layout.
///
/// ```text
/// In Arabic: Modern Standard.
/// Say "customers", not "users".
/// Never write: game-changer, revolutionize
/// Emoji: at most 2.
/// ```
fn style(style: &Style) -> Option<String> {
    let mut lines: Vec<String> = style
        .languages
        .iter()
        .map(|language| with(&format!("In {}", language.code), language.notes.as_deref()))
        .collect();
    lines.extend(style.prefer.iter().map(|preference| {
        let replaced: Vec<String> = preference
            .instead_of
            .iter()
            .map(|term| format!("\"{term}\""))
            .collect();
        format!(
            "Say \"{}\", not {}.",
            preference.term,
            replaced.join(" or ")
        )
    }));
    if !style.avoid.is_empty() {
        lines.push(format!("Never write: {}", style.avoid.join(", ")));
    }
    lines.extend(
        style
            .emoji
            .map(|emoji| format!("Emoji: {}.", emoji_words(emoji))),
    );
    lines.extend(style.hashtags.map(|most| match most {
        0 => "No hashtags.".to_string(),
        most if style.own_hashtags.is_empty() => format!("Hashtags: at most {most}."),
        most => format!(
            "Hashtags: at most {most}, these first: {}.",
            hashtags(&style.own_hashtags)
        ),
    }));
    lines.extend(style.links.map(|links| {
        match links {
            Links::InPost => "Links: in the post.",
            Links::FirstComment => "Links: in the first comment, never in the post.",
            Links::Never => "No links.",
        }
        .to_string()
    }));
    if style.mentions == Some(false) {
        lines.push("No @-mentions.".to_string());
    }
    lines.extend(
        style
            .length
            .comment
            .map(|most| format!("A comment or reply: at most {most} characters.")),
    );
    lines.extend(
        style
            .length
            .post
            .map(|most| format!("A post: at most {most} characters.")),
    );
    lines.extend(
        style
            .spelling
            .map(|spelling| format!("English spelling: {}.", spelling.as_str().to_uppercase())),
    );
    lines.extend(
        style
            .formatting
            .as_ref()
            .map(|layout| format!("Layout: {layout}")),
    );
    joined(lines)
}

fn emoji_words(emoji: Emoji) -> String {
    match emoji {
        Emoji::Never => "none".to_string(),
        Emoji::Mirror => "only if what you answer has some".to_string(),
        Emoji::Sparing => format!("at most {SPARING}"),
        Emoji::Free => "as you see fit".to_string(),
    }
}

/// Hashtags as written: ["LedgerlyPayroll", "Payroll"] → "#LedgerlyPayroll #Payroll".
fn hashtags(tags: &[String]) -> String {
    tags.iter()
        .map(|tag| format!("#{tag}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The examples, each a line: "- Done right, for fear: "The fine is EGP 10,000…" Why: One
/// fine, one fix." A ref's is named by its id, to read with get_ref.
fn examples(examples: &[Example]) -> Option<String> {
    let lines: Vec<String> = examples.iter().map(example).collect();
    joined(lines)
}

fn example(example: &Example) -> String {
    let verdict = match example.verdict {
        Verdict::Good => "Done right",
        Verdict::Bad => "Done wrong",
    };
    let pillar = example
        .pillar_id
        .as_ref()
        .map(|id| format!(", for {id}"))
        .unwrap_or_default();
    let shown = match (&example.text, &example.ref_id) {
        (Some(text), _) => format!("\"{text}\""),
        (None, Some(id)) => format!("the ref {id} (read it with get_ref)"),
        (None, None) => String::new(),
    };
    format!("- {verdict}{pillar}: {shown} Why: {}", example.why)
}

/// The org's goals and each channel's notes, for a post: "- demo requests from LinkedIn: 40 a
/// quarter", "- linkedin-Tz9W5i6ZYG: 3 a week. Documents do best."
fn goals(brief: &Brief) -> Option<String> {
    let goals = brief
        .goals
        .iter()
        .map(|goal| format!("- {}", with(&goal.what, goal.measure.as_deref())));
    let channels = brief.channels.iter().map(|note| {
        let said: Vec<&str> = [note.cadence.as_deref(), note.notes.as_deref()]
            .into_iter()
            .flatten()
            .collect();
        format!("- {}: {}", note.channel, said.join(". "))
    });
    joined(goals.chain(channels).collect())
}

/// The user's instructions, last of theirs: followed within everything above.
fn instructions(brief: &Brief) -> Option<String> {
    let text = brief.author.as_ref()?.instructions.as_ref()?;
    Some(format!(
        "The user wrote these for everything written for them; follow them within the \
         strategy above:\n\n{text}"
    ))
}

/// `text`, then what is said of it in brackets when there is something: ("spreadsheets",
/// Some("free, until the first fine")) → "spreadsheets (free, until the first fine)".
fn with(text: &str, said: Option<&str>) -> String {
    match said {
        Some(said) => format!("{text} ({said})"),
        None => text.to_string(),
    }
}

/// Lines as a part's body, one per line; `None` for none.
fn joined(lines: Vec<String>) -> Option<String> {
    (!lines.is_empty()).then(|| lines.join("\n"))
}

// The self-checks a proposal's choices answer, besides the app's rules and the user's notes
// (engagement.rs, `checks`).

/// The checks `brief` adds to every choice: one per trait, then one per style rule set, each
/// keyed for the answer's `selfCheck`. What a program can also tell (words, length, emoji,
/// hashtags, links, mentions) is linted after, in engagement.rs; the check makes Claude weigh
/// it as it writes rather than be refused for it.
///
/// | brief                              | key               | question                                   |
/// | ---------------------------------- | ----------------- | ------------------------------------------ |
/// | trait plain-spoken, not blunt      | `trait1`          | It sounds plain-spoken, not blunt.         |
/// | a comment, 400 at most             | `length`          | It is at most 400 characters.              |
/// | emoji `mirror`                     | `emoji`           | It has no emoji, unless the lead uses them in their activity. |
/// | hashtags 0, links `never`          | `noHashtagsOrLinks` | It has no hashtags or links.             |
/// | mentions `false`                   | `noMentions`      | It has no @-mentions.                      |
/// | avoid game-changer                 | `avoidedWords`    | It uses none of these: game-changer.       |
/// | prefer customers to users          | `preferredTerms`  | It says "customers", not "users".          |
pub fn checks(brief: &Brief) -> Vec<Check> {
    let check = |key: &str, question: String| Check {
        key: key.to_string(),
        question,
    };
    let traits = (1..).zip(&brief.voice.traits).map(|(number, each)| {
        let not = each
            .is_not
            .as_ref()
            .map(|not| format!(", not {not}"))
            .unwrap_or_default();
        check(
            &format!("trait{number}"),
            format!("It sounds {}{not}.", each.is),
        )
    });

    let style = &brief.style;
    let most = if brief.task.is_post() {
        style.length.post
    } else {
        style.length.comment
    };
    let length = most.map(|most| check("length", format!("It is at most {most} characters.")));
    let emoji = style.emoji.and_then(|emoji| {
        let question = match emoji {
            Emoji::Never => "It has no emoji.".to_string(),
            Emoji::Mirror => {
                "It has no emoji, unless the lead uses them in their activity.".to_string()
            }
            Emoji::Sparing => format!("It has at most {SPARING} emoji."),
            Emoji::Free => return None,
        };
        Some(check("emoji", question))
    });
    let bare = style.hashtags == Some(0) && style.links == Some(Links::Never);
    let hashtags_and_links = bare.then(|| {
        check(
            "noHashtagsOrLinks",
            "It has no hashtags or links.".to_string(),
        )
    });
    let mentions = (style.mentions == Some(false))
        .then(|| check("noMentions", "It has no @-mentions.".to_string()));
    let avoided = (!style.avoid.is_empty()).then(|| {
        check(
            "avoidedWords",
            format!("It uses none of these: {}.", style.avoid.join(", ")),
        )
    });
    let preferred = (!style.prefer.is_empty()).then(|| {
        let said: Vec<String> = style
            .prefer
            .iter()
            .map(|preference| {
                format!(
                    "\"{}\", not \"{}\"",
                    preference.term,
                    preference.instead_of.join("\" or \"")
                )
            })
            .collect();
        check("preferredTerms", format!("It says {}.", said.join("; ")))
    });

    traits
        .chain(length)
        .chain(emoji)
        .chain(hashtags_and_links)
        .chain(mentions)
        .chain(avoided)
        .chain(preferred)
        .collect()
}

/// Writes where the lead stands with the user (docs/warm.md, §2), and how a comment or reply to
/// them should read in that stage, for "The lead" section of a proposal's question: a warm lead
/// can be spoken to more personally; an invited one is never pitched the invitation; nothing
/// private ever goes in a public comment. Xsocial never connects or sends a message itself: the
/// user does, so the writer never asks to connect either.
///
/// | stage     | line                                                                         |
/// | --------- | ---------------------------------------------------------------------------- |
/// | none      | `Where they stand: not decided yet; write as to a lead you haven't engaged.` |
/// | warm      | `Where they stand: warm. They answered you lately: …`                        |
/// | invited   | `Where they stand: invited. … Never mention or pitch the invitation.`        |
pub fn write_stage_guidance(stage: &Option<Stage>) -> String {
    let guidance = match stage {
        None => "not decided yet; write as to a lead you haven't engaged.",
        Some(Stage::New) => {
            "new. You haven't engaged them yet, or they haven't answered. Make a first impression \
             on this post alone: specific to what they wrote, with no familiarity you haven't \
             earned."
        }
        Some(Stage::Warming) => {
            "warming. They have started to answer you. Build on it, warmer than to a stranger, \
             but refer to an exchange only if it shows in what follows; never invent one."
        }
        Some(Stage::Warm) => {
            "warm. They answered you lately, more than once. Be more personal and \
             conversational: it is the moment to get to know them. The user connects with them \
             themselves: never ask to connect."
        }
        Some(Stage::Invited) => {
            "invited. The user sent them an invitation to connect, still pending. Engage lightly \
             and genuinely, on the post alone. Never mention or pitch the invitation."
        }
        Some(Stage::Connected) => {
            "connected. You are contacts on LinkedIn now. Write as to a contact; anything private, \
             or a first message, belongs in LinkedIn's messages, never in a comment."
        }
        Some(Stage::Messaged) => {
            "messaged. The user has written to them in private. Keep the comment about the post; \
             never refer to the private conversation."
        }
        Some(Stage::Converted) => {
            "converted: a customer. Support them as a valued customer would be: warm, on their \
             side, never selling."
        }
        Some(Stage::Cold) => {
            "cold. Many of the user's comments went unanswered. Keep it short and genuine; never \
             push, and never remark on their silence."
        }
        Some(Stage::Abandoned) => {
            "abandoned: the user put them aside. Keep it short and genuine, as to a stranger."
        }
    };
    format!("Where they stand: {guidance}")
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use xsocial_core::strategy::brief::brief;
    use xsocial_core::strategy::member::MemberStrategy;
    use xsocial_core::strategy::org::Strategy;

    use super::*;
    use crate::prompt::compose;

    /// Ledgerly's strategy (docs/strategy.md) and its Head of Payroll Compliance's.
    fn ledgerly() -> (Strategy, MemberStrategy) {
        let org = serde_json::from_value(json!({
            "positioning": {
                "oneLiner": "Payroll for teams of 5–200 in Egypt and the Gulf.",
                "category": "payroll software",
                "alternatives": [{ "name": "spreadsheets", "why": "free, until the first fine" }]
            },
            "messaging": {
                "messages": [{
                    "text": "Compliance is built in.",
                    "proof": [{ "claim": "1,200 companies run payroll on Ledgerly", "asOf": "2026-10" }]
                }]
            },
            "pillars": [{ "id": "fear", "name": "Payroll without fear", "share": 100 }],
            "voice": {
                "traits": [{ "is": "plain-spoken", "isNot": "blunt" }],
                "tone": { "serious": 1, "formal": 0 }
            },
            "style": { "avoid": ["game-changer"], "prefer": [{ "term": "customers", "insteadOf": ["users"] }] },
            "examples": [{ "text": "The fine is EGP 10,000…", "verdict": "good", "why": "One fine, one fix." }]
        }))
        .unwrap();
        let member = serde_json::from_value(json!({
            "role": "Head of Payroll Compliance",
            "facts": [{ "text": "12 years at PwC Cairo" }],
            "instructions": "Write as me."
        }))
        .unwrap();
        (org, member)
    }

    fn rendered(task: Task) -> String {
        let (org, member) = ledgerly();
        let brief = brief(&org, &member, task);
        let sections = sections(&brief);
        let sections: Vec<&dyn Section> = sections.iter().map(|section| section.as_ref()).collect();
        compose(&sections)
    }

    #[test]
    fn writes_each_part_of_the_brief_as_a_section() {
        let text = rendered(Task::MemberPost);

        for line in [
            "# The strategy",
            "What it is: Payroll for teams of 5–200 in Egypt and the Gulf. (payroll software)",
            "What customers use instead: spreadsheets (free, until the first fine)",
            "  - 1,200 companies run payroll on Ledgerly (as of 2026-10)",
            "The user, on their own channel: write as \"I\".",
            "Their role: Head of Payroll Compliance",
            "- 12 years at PwC Cairo",
            "- Payroll without fear, 100% of posts",
            "- plain-spoken, not blunt",
            "Tone: serious, neither formal nor casual",
            "Say \"customers\", not \"users\".",
            "Never write: game-changer",
            "- Done right: \"The fine is EGP 10,000…\" Why: One fine, one fix.",
            "# The user's instructions",
            "Write as me.",
        ] {
            assert!(text.contains(line), "{line:?} in:\n{text}");
        }
    }

    #[test]
    fn writes_the_orgs_post_as_we_without_the_user() {
        let text = rendered(Task::OrgPost);

        assert!(text.contains("The org itself, on its own channel: write as \"we\"."));
        assert!(!text.contains("Head of Payroll Compliance"));
        assert!(!text.contains("# The user's instructions"));
    }

    #[test]
    fn writes_a_comment_by_the_defaults_without_pillars() {
        let text = rendered(Task::Comment);

        assert!(text.contains("A comment or reply: at most 400 characters."));
        assert!(text.contains("No hashtags."));
        assert!(!text.contains("# What to post about"));
    }

    #[test]
    fn leaves_out_an_empty_brief_whole() {
        let empty = brief(
            &Strategy::default(),
            &MemberStrategy::default(),
            Task::MemberPost,
        );

        assert!(sections(&empty).is_empty());
    }

    #[test]
    fn checks_each_trait_and_style_rule_a_comment_follows() {
        let (org, member) = ledgerly();
        let brief = brief(&org, &member, Task::Comment);

        let keys: Vec<String> = checks(&brief).into_iter().map(|check| check.key).collect();

        assert_eq!(
            keys,
            [
                "trait1",
                "length",
                "emoji",
                "noHashtagsOrLinks",
                "noMentions",
                "avoidedWords",
                "preferredTerms"
            ]
        );
        assert_eq!(
            checks(&brief)[0].question,
            "It sounds plain-spoken, not blunt."
        );
    }

    #[test]
    fn writes_a_tone_in_words() {
        assert_eq!(scale(2, "serious", "funny"), "very serious");
        assert_eq!(scale(0, "formal", "casual"), "neither formal nor casual");
        assert_eq!(scale(-2, "serious", "funny"), "very funny");
        assert_eq!(tone(&Tone::default()), None);
    }

    #[test]
    fn tells_the_writer_where_the_lead_stands() {
        assert_eq!(
            write_stage_guidance(&None),
            "Where they stand: not decided yet; write as to a lead you haven't engaged."
        );
        assert!(write_stage_guidance(&Some(Stage::Warm)).contains("Be more personal"));
        assert!(
            write_stage_guidance(&Some(Stage::Invited))
                .ends_with("Never mention or pitch the invitation.")
        );
        assert!(write_stage_guidance(&Some(Stage::Cold)).contains("never remark on their silence"));
    }
}

//! Writing engagement proposals. For a lead's new post, Claude recommends one of three actions,
//! reacting to it, reposting it or commenting on it, and writes three comments to choose from,
//! its pick marked; for a lead's comment, three replies. Each in the language of what it
//! answers.
//!
//! Claude sees the whole picture, not just the one activity: the lead's recent activity, the
//! user's notes about this lead ([`crate::models::notes`]), and what came of its earlier
//! proposals to them: what it proposed, and what was actually done on LinkedIn (engagements,
//! [`crate::models::engagements`]), which is the truth it learns from. The prompt is split the
//! way Claude Code takes it:
//!
//! - the system prompt ([`system`]): who Claude is and how it answers, the same for every
//!   proposal;
//! - the question ([`question`]): this lead and this activity.
//!
//! Building the prompt and reading the answer are pure ([`question`], [`read`]); [`write`]
//! gathers the context from the database, asks Claude (src/agent.rs) and stores its choices.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use chrono::DateTime;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use xsocial_core::proposals::{self, MAX_SUMMARY_CHARS, Proposed};
use xsocial_core::strategy::{
    self,
    brief::{Brief, Task},
    lint::lint,
};
// What the app makes on its own of a post just written for; shared with the API.

use crate::agent::{self, Reading, Request};
use crate::brief;
use crate::images;
use crate::knowledge::{self, Knowledge};
use crate::media::{Card, CardKind, ImageKind, Media};
use crate::models::activities::{Activity, Kind as ActivityKind};
use crate::models::engagements::{Content, Engagement};
use crate::models::leads::Stage;
use crate::models::notes::Note;
use crate::models::proposals::{Action, Kind, Proposal, Status, Suggestion, Written};
use crate::models::settings::Engine;
use crate::prompt::{Section, compose, render, section};
use crate::ranking::{self, Criteria, Ranked};
use crate::remote::proposals::Leased;
use crate::remote::{self, Remote};
use crate::skills::mirror::Mirror;
use crate::skills::prompt::Offered;

/// How many of the lead's recent activities Claude reads besides the one it answers: enough to
/// know what they care about lately, few enough to keep the prompt small (each is clipped to a
/// few hundred characters, so at most about 15,000 characters).
const HISTORY: u32 = 40;

/// How many of the lead's earlier activities with an outcome Claude sees, each with what it
/// proposed and what was actually done ([`Past`]): enough to learn the user's ways with this
/// lead, few enough to keep the prompt small (each about three clipped lines).
const PAST: u32 = 10;

// The system prompt, the same for every proposal.

section! {
    struct Identity {
        body: "
            You decide how the person using Xsocial engages on LinkedIn with the people they
            follow closely, their leads. For a lead's post, you choose the reaction it gets and
            whether it deserves more, a repost or a comment, and write the comments to choose
            from; for a lead's comment, you write replies to it. The aim is a real relationship: the lead
            should feel heard and want to answer, never feel targeted, flattered or sold to.
        ",
    }
}

/// A rule every choice must follow. It lives only in the answer's schema, as the `{key}` of
/// each choice's `selfCheck`, with the rule as its description, which Claude answers with
/// `isSatisfied` and a `rationale` after writing the choice: an Attentive Reasoning Query, as
/// in aguru's writers. Claude meets each rule as a field to fill for each choice, at the moment
/// it judges that choice, rather than as a list in the system prompt to keep in mind while
/// writing. An answer where any check is not satisfied is refused ([`read`]) and written again.
pub struct Rule {
    pub key: &'static str,
    pub rule: &'static str,
}

/// The app's own rules, in the order Claude reads and checks them: those no strategy changes.
/// How long a choice is, its emoji, hashtags, links and mentions are the strategy's, with
/// today's rules as its defaults (`xsocial_core::strategy::brief::defaults`), each checked as
/// the brief says (src/brief.rs, `checks`).
pub const RULES: [Rule; 7] = [
    Rule {
        key: "readyToPost",
        rule: "It is ready to post as it is, in plain text, with nothing to fill in.",
    },
    Rule {
        key: "inTheirLanguage",
        rule: "It is in the language of what it answers, English or Arabic, written the way \
               the user writes in that language, not in the lead's dialect (see Language).",
    },
    Rule {
        key: "soundsHuman",
        rule: "It sounds like a person, not a brand: no empty praise such as \"Great post!\", \
               \"Thanks for sharing\" or \"This resonates\".",
    },
    Rule {
        key: "noInventedFacts",
        rule: "It states no fact about the user (their experience, employer, clients or \
               results) that is not given here or found in their material; if an idea needs \
               one, it is written without.",
    },
    Rule {
        key: "noPitch",
        rule: "It does not sell, pitch, or ask for a call or a private message.",
    },
    Rule {
        key: "fitsTheMoment",
        rule: "On loss, illness or other hard news, it is short, sincere support; on politics \
               or religion, it stays brief and about the person, not the subject.",
    },
    Rule {
        key: "differsFromTheOthers",
        rule: "Its approach differs from the other two choices', not just its wording: for \
               example, one adds a point the lead did not make, one asks a question they would \
               enjoy answering, one relates it briefly to the user's work.",
    },
];

// How the answer is built, in the schema's order: for a post, the comments and then the action
// recommended, written last so it weighs the comments just written. Without the rules
// themselves: those are the fields of each choice's `selfCheck` in the answer's schema
// ([`schema`]), met as Claude fills them in, not recalled from a list here.
section! {
    struct Output {
        title: "Your answer",
        body: "
            Write three choices of comment, for a post, or of reply, for a comment. Before
            writing them, recap what this lead cares about and name the language you will write
            in; give each choice its approach before its text. After its text, each choice has
            a selfCheck: one field per rule it must follow, and per note the user left about
            this lead, each saying what it asks. Answer every field honestly for the choice as
            written; a choice that fails one is refused, so rewrite it until all of them hold.

            For a post, the comments are one way to engage, not the answer: last, once you can
            judge them, suggest what the user does with it. Every post gets a reaction; on top
            of it, a repost, a comment, or nothing more, whichever fits the post best. Only a
            suggested comment is kept: the others are dropped, so the user is never asked to
            send a comment you did not suggest.
        ",
    }
}

section! {
    struct Language {
        title: "Language",
        body: "
            Decide only the language, English or Arabic: the one of what you answer, the lead's
            post for a comment, the lead's comment for a reply. How to write in it is the
            user's, not the lead's: never copy the lead's dialect. Write it the way the user
            writes in their material, above all their own LinkedIn comments and posts: their
            dialect, register, phrasing, and the English terms they keep in Arabic. Where their
            material shows nothing in that language, write it plainly and simply.
        ",
    }
}

section! {
    struct Pick {
        title: "Your pick",
        body: "
            Say which choice you would post yourself and why, then set `pick` to its number:
            the one most likely to start a conversation with this lead, given everything below.
        ",
    }
}

// How the user's notes about a lead rank: below the strategy (docs/strategy.md, §3), whose
// rules are in each choice's selfCheck. The notes themselves are in the question ([`Notes`]),
// each also a selfCheck of its own.
section! {
    struct NotesRule {
        title: "The user's notes",
        body: "
            The user's notes about a lead come from reviewing your earlier proposals. Follow
            every one, within the strategy: where one conflicts with another check in a
            choice's selfCheck, that check wins.
        ",
    }
}

// How Claude learns from what came of its earlier proposals, which the question lists
// ([`Outcomes`]).
section! {
    struct Truth {
        title: "What was done is the truth",
        body: "
            Your earlier proposals to this lead were only suggestions; what was done on LinkedIn
            is what the user actually wanted. Where the two differ, learn from it: another
            reaction than yours, a comment of their own or another choice than your pick, a
            reaction alone where you suggested commenting, a comment where you suggested none,
            or nothing at all. Write like what they actually sent, suggest what they actually do
            with posts like this one, and never repeat a comment already made to this lead.
        ",
    }
}

/// The system prompt: who Claude is and how it answers, then what it knows about the user
/// (src/knowledge.rs: their instructions and their material). The rules every choice follows
/// are not here but in the answer's schema ([`schema`]), as each choice's `selfCheck`.
pub fn system(user: &[Box<dyn Section + '_>]) -> String {
    let own: [&dyn Section; 6] = [
        &Identity {},
        &Output {},
        &Language {},
        &Pick {},
        &NotesRule {},
        &Truth {},
    ];
    let sections: Vec<&dyn Section> = own
        .into_iter()
        .chain(user.iter().map(|section| section.as_ref()))
        .collect();
    compose(&sections)
}

// The question: this lead and this activity.

section! {
    /// The lead: their name and profile, then where they stand with the user and how to write to
    /// them in that stage (brief.rs, `write_stage_guidance`).
    struct Lead<'a> {
        title: "The lead",
        body: "
            {name}, {url}
            {stage}
        ",
        name: &'a str => render::text,
        url: &'a str => render::text,
        stage: Option<Stage> => brief::write_stage_guidance,
    }
}

section! {
    struct Notes<'a> {
        title: "What the user taught you about this lead",
        body: "
            {notes}
        ",
        notes: &'a [Note] => render::list(|note: &Note| format!("- {}", note.text), "(nothing yet)"),
    }
}

section! {
    struct Outcomes<'a> {
        title: "What came of your earlier proposals to this lead",
        body: "
            Newest first: their earlier posts and comments that the user is done with, what you
            proposed for each, and what was actually done on LinkedIn.
            {past}
        ",
        past: &'a [Past] => render::list(Past::render, "(nothing yet)"),
    }
}

/// One of the lead's earlier activities with an outcome (models::activities'
/// `settled_for_lead`): what Claude proposed for it, if anything, and what was done on it on
/// LinkedIn, whoever did it. Gathered by [`write`], from the API (`GET /leads/<id>/past`).
#[derive(Deserialize)]
pub struct Past {
    pub activity: Activity,
    pub proposal: Option<Proposal>,
    pub engagements: Vec<Engagement>,
}

impl Past {
    /// Three lines: what the lead did ([`line`]), what Claude proposed, what was done.
    ///
    /// ```text
    /// - 2026-10-08, posted: We're hiring…
    ///   You suggested: react with insightful and comment. Your pick: "Which roles?"
    ///   Done: reacted with like; commented: "Congrats on the round!"
    /// ```
    ///
    /// The last line is the truth; the one above it only what Claude suggested.
    fn render(&self) -> String {
        format!(
            "{}\n  {}\n  {}",
            line(&self.activity),
            proposed(self.proposal.as_ref()),
            done(&self.engagements),
        )
    }
}

/// What Claude proposed for an earlier activity, as a line.
///
/// | proposal                                 | line                                                         |
/// | ---------------------------------------- | ------------------------------------------------------------ |
/// | none                                     | `You proposed nothing for it.`                               |
/// | still being written, or failed           | `Your proposal for it was never written.`                    |
/// | like, a repost                           | `You suggested: react with like and repost.`                 |
/// | insightful, a comment, its pick "Agreed" | `You suggested: react with insightful and comment. Your pick: "Agreed"` |
/// | a reply, its pick "Thanks!"              | `You suggested a reply. Your pick: "Thanks!"`                |
/// | a post written before suggestions        | `You suggested a comment. Your pick: "…"`                    |
fn proposed(proposal: Option<&Proposal>) -> String {
    let Some(proposal) = proposal else {
        return "You proposed nothing for it.".to_string();
    };
    if proposal.status != Status::Written {
        return "Your proposal for it was never written.".to_string();
    }
    let suggested = match (&proposal.suggestion, proposal.kind) {
        (Some(suggestion), _) => {
            let reaction = suggestion.reaction.as_str();
            match suggestion.action {
                Action::None => format!("You suggested: react with {reaction}."),
                Action::Repost => format!("You suggested: react with {reaction} and repost."),
                Action::Comment => format!("You suggested: react with {reaction} and comment."),
            }
        }
        (None, Kind::Reply) => "You suggested a reply.".to_string(),
        (None, Kind::Comment) => "You suggested a comment.".to_string(),
    };
    let clip = render::clip::<String>(300);
    match proposal.choices.iter().find(|choice| choice.pick) {
        Some(pick) => format!("{suggested} Your pick: \"{}\"", clip(&pick.text)),
        None => suggested,
    }
}

/// What was done on an earlier activity, the earliest first, as a line; nothing done says so,
/// as the user letting it pass is an answer too.
///
/// | engagements                       | line                                                   |
/// | --------------------------------- | ------------------------------------------------------ |
/// | none                              | `Done: nothing, the user let it pass`                  |
/// | a like, then a comment            | `Done: reacted with like; commented: "Congrats!"`      |
/// | a like taken back                 | `Done: reacted with like, then took it back`           |
/// | a repost                          | `Done: reposted`                                       |
fn done(engagements: &[Engagement]) -> String {
    if engagements.is_empty() {
        return "Done: nothing, the user let it pass".to_string();
    }
    let clip = render::clip::<String>(300);
    let parts: Vec<String> = engagements
        .iter()
        .map(
            |engagement| match (&engagement.content, engagement.undone_at) {
                (Content::Reaction { reaction }, None) => {
                    format!("reacted with {}", reaction.as_str())
                }
                (Content::Reaction { reaction }, Some(_)) => {
                    format!("reacted with {}, then took it back", reaction.as_str())
                }
                (Content::Repost, _) => "reposted".to_string(),
                (Content::Comment { text }, _) => format!("commented: \"{}\"", clip(text)),
            },
        )
        .collect();
    format!("Done: {}", parts.join("; "))
}

section! {
    struct History<'a> {
        title: "Their recent activity",
        body: "
            Newest first, besides the one you answer:
            {activities}
        ",
        activities: &'a [Activity] => render::list(line, "(nothing else yet)"),
    }
}

// What Claude answers, which reads differently for a post and a comment (xhire's `variant`,
// here an enum and a match).

section! {
    struct PostTarget<'a> {
        title: "Answer this",
        body: "
            Their post, from {when}:
            {text}

            {media}

            Propose three comments on it.
        ",
        when: Option<i64> => date,
        text: Option<&'a str> => render::or("(no text)"),
        media: &'a Media => shows,
    }
}

section! {
    struct RepostTarget<'a> {
        title: "Answer this",
        body: "
            They reposted {author}'s post, on {when}:
            {post}

            {media}

            Propose three comments on it. The comment goes on {author}'s post, where the lead's \
            network sees it through their repost; it may speak to the post, and to why the lead \
            shared it.
        ",
        when: Option<i64> => date,
        author: Option<&'a str> => render::or("someone"),
        post: Option<&'a str> => render::or("(no text)"),
        media: &'a Media => shows,
    }
}

section! {
    struct CommentTarget<'a> {
        title: "Answer this",
        body: "
            Their comment, from {when}:
            {text}

            On {author}'s post:
            {post}

            {media}

            Propose three replies to their comment.
        ",
        when: Option<i64> => date,
        text: Option<&'a str> => render::or("(no text)"),
        author: Option<&'a str> => render::or("someone"),
        post: Option<&'a str> => render::or("(no text)"),
        media: &'a Media => shows,
    }
}

/// The most images Claude sees with a question: enough for a post's photos or a document's first
/// pages, few enough to keep each question cheap on the user's plan (an image costs about as
/// much as 1,500 words of text).
pub const MAX_IMAGES: usize = 6;

/// What a post shows besides its text, for Claude, which sees its images too: they are attached
/// after the question, the first [`MAX_IMAGES`] of [`Media::image_urls`].
///
/// | media                                   | line                                                                                     |
/// | --------------------------------------- | ---------------------------------------------------------------------------------------- |
/// | none                                    | `It shows nothing besides its text.`                                                     |
/// | 2 photos                                | `It shows 2 photos. They are attached as images after this question: look at them.`      |
/// | a video                                 | `It shows 1 video cover. …`                                                              |
/// | a shared job                            | `It shows a job: "Devops Engineer" (Job by eyouth · Cairo). Its logo is attached as an image after this question: look at it.` |
/// | 9 pages of a document "CV"              | `It shows 9 document pages; a document: "CV". The first 6 images are attached …`         |
fn shows(media: &&Media) -> String {
    let counts = [ImageKind::Photo, ImageKind::Video, ImageKind::Page]
        .into_iter()
        .filter_map(|kind| {
            let count = media
                .images
                .iter()
                .filter(|image| image.kind == kind)
                .count();
            (count > 0).then(|| counted(kind, count))
        });
    let card = media.card.as_ref().map(card_line);
    let parts: Vec<String> = counts.chain(card).collect();
    if parts.is_empty() {
        return "It shows nothing besides its text.".to_string();
    }
    let total = media.image_urls().count();
    let attached = match total {
        0 => String::new(),
        1 if media.images.is_empty() => {
            " Its picture is attached as an image after this question: look at it.".to_string()
        }
        1 => " It is attached as an image after this question: look at it.".to_string(),
        total if total <= MAX_IMAGES => {
            " They are attached as images after this question: look at them.".to_string()
        }
        _ => format!(
            " The first {MAX_IMAGES} images are attached after this question: look at them."
        ),
    };
    format!("It shows {}.{attached}", parts.join("; "))
}

// "1 photo", "2 photos", "1 video cover", "3 document pages".
fn counted(kind: ImageKind, count: usize) -> String {
    let noun = match kind {
        ImageKind::Photo => "photo",
        ImageKind::Video => "video cover",
        ImageKind::Page => "document page",
    };
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {noun}{plural}")
}

// `a link to an article: "Physical AI explained" (youtube.com)`, `a job: "Devops Engineer"`.
fn card_line(card: &Card) -> String {
    let what = match card.kind {
        CardKind::Article => "a link to an article",
        CardKind::Job => "a job",
        CardKind::Document => "a document",
    };
    match &card.subtitle {
        Some(subtitle) => format!("{what}: \"{}\" ({subtitle})", card.title),
        None => format!("{what}: \"{}\"", card.title),
    }
}

/// Everything [`question`] needs, gathered by [`write`].
pub struct Context<'a> {
    pub kind: Kind,
    pub activity: &'a Activity,
    pub history: &'a [Activity],
    pub notes: &'a [Note],
    pub past: &'a [Past],
}

/// Writes the question for one proposal: the lead and where they stand with the user, what the
/// user taught Claude about them, what came of Claude's earlier proposals to them, the lead's
/// recent activity, and the activity to answer.
pub fn question(context: &Context) -> String {
    let activity = context.activity;
    let shown_name = lead_name(activity);
    let lead_section = Lead {
        name: &shown_name,
        url: &activity.lead_url,
        stage: activity.lead_stage,
    };
    let notes_section = Notes {
        notes: context.notes,
    };
    let outcomes_section = Outcomes { past: context.past };
    let history_section = History {
        activities: context.history,
    };
    // The post's media: the lead's own post's, or for a repost or a comment, the post it is on.
    let media = &activity.media;
    let post_section = PostTarget {
        when: activity.occurred_at,
        text: activity.text.as_deref(),
        media,
    };
    let target = activity.target.as_ref();
    let comment_section = CommentTarget {
        when: activity.occurred_at,
        text: activity.text.as_deref(),
        author: target.and_then(|target| target.author.as_deref()),
        post: target.and_then(|target| target.text.as_deref()),
        media,
    };
    // A post with a target is a repost (sources::repost): answered on the original.
    let repost_section = RepostTarget {
        when: activity.occurred_at,
        author: comment_section.author,
        post: comment_section.post,
        media,
    };
    let answer_section: &dyn Section = match (context.kind, target) {
        (Kind::Comment, None) => &post_section,
        (Kind::Comment, Some(_)) => &repost_section,
        (Kind::Reply, _) => &comment_section,
    };
    compose(&[
        &lead_section,
        &notes_section,
        &outcomes_section,
        &history_section,
        answer_section,
    ])
}

// The lead's name, or their profile's slug when no scrape has named them yet.
fn lead_name(activity: &Activity) -> String {
    match &activity.lead_name {
        Some(name) => name.clone(),
        None => activity
            .lead_url
            .rsplit('/')
            .next()
            .unwrap_or(&activity.lead_url)
            .to_string(),
    }
}

/// One line of the lead's history, clipped so no single activity crowds out the rest.
///
/// | activity                         | line                                                   |
/// | -------------------------------- | ------------------------------------------------------ |
/// | a post                           | `- 2026-10-08, posted: We're hiring…`                  |
/// | a comment on Asha's post         | `- 2026-10-08, commented on Asha Sharma's post: Congrats!` |
/// | a reaction (no date of its own)  | `- reacted to Asha Sharma's post: Today we announce…`  |
/// | a post with no text              | `- 2026-10-08, posted: (no text)`                      |
/// | a repost of Asha's post          | `- 2026-10-08, reposted Asha Sharma's post: We just…`  |
fn line(activity: &Activity) -> String {
    let clip = render::clip::<String>(300);
    let author = activity
        .target
        .as_ref()
        .and_then(|target| target.author.as_deref())
        .unwrap_or("someone");
    let reposted = activity.kind == ActivityKind::Post && activity.target.is_some();
    let what = match activity.kind {
        ActivityKind::Post if reposted => format!("reposted {author}'s post"),
        ActivityKind::Post => "posted".to_string(),
        ActivityKind::Comment => format!("commented on {author}'s post"),
        ActivityKind::Reaction => format!("reacted to {author}'s post"),
    };
    // A reaction or a repost has no text of its own: what it says is the post's.
    let text = match activity.kind {
        ActivityKind::Reaction => activity
            .target
            .as_ref()
            .and_then(|target| target.text.clone()),
        ActivityKind::Post if reposted => activity
            .target
            .as_ref()
            .and_then(|target| target.text.clone()),
        ActivityKind::Post | ActivityKind::Comment => activity.text.clone(),
    };
    let text = text
        .map(|text| clip(&text))
        .unwrap_or_else(|| "(no text)".to_string());
    match activity.occurred_at {
        Some(_) => format!("- {}, {what}: {text}", date(&activity.occurred_at)),
        None => format!("- {what}: {text}"),
    }
}

/// A day as `2026-10-08`, in UTC, or "an unknown date". The day is all Claude needs to tell
/// what is fresh, and UTC keeps the prompt the same on every computer.
fn date(ms: &Option<i64>) -> String {
    ms.and_then(DateTime::from_timestamp_millis)
        .map(|date| date.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| "an unknown date".to_string())
}

/// How an instruction or note about what to do with a post, rather than what to write, is
/// checked: by the suggestion, not by each comment. Without it, "Only a Like on job posts"
/// fails every comment on a job post, as no comment can be a Like, and the whole proposal with
/// them; with it, the suggestion is a Like alone, and the comments are dropped ([`read`]).
const ABOUT_THE_ACTION: &str = "An instruction about whether to comment at all (only react to, \
                                or repost, some posts) is followed by the suggestion, not by \
                                this choice: it holds for this choice if what it says is written \
                                as the rest asks.";

/// One self-check of a choice: a key in its `selfCheck`, and the question Claude answers there.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub key: String,
    pub question: String,
}

/// Every self-check of a choice: one per rule; one for the user's instructions when they wrote
/// some (`instructed`), keyed `userInstructions`; then one per note the user left about the
/// lead, keyed `note1`, `note2`, … in the notes' order, each quoting its note, so a note cannot
/// be skipped the way it can be in a list.
///
/// For the note "Keep it short.", the last check is `note1`: "It follows the user's note:
/// \"Keep it short.\"".
pub fn checks(notes: &[Note], instructed: bool) -> Vec<Check> {
    let rules = RULES.iter().map(|rule| Check {
        key: rule.key.to_string(),
        question: rule.rule.to_string(),
    });
    let instructions = instructed.then(|| Check {
        key: "userInstructions".to_string(),
        question: format!("It follows every one of the user's instructions. {ABOUT_THE_ACTION}"),
    });
    let notes = (1..).zip(notes).map(|(number, note)| Check {
        key: format!("note{number}"),
        question: format!(
            "It follows the user's note: {:?}. {ABOUT_THE_ACTION}",
            note.text
        ),
    });
    rules.chain(instructions).chain(notes).collect()
}

/// What Claude reads about the `summary` it writes for a post. In the schema rather than the
/// system prompt, so a reply's proposal, which has none, does not spend tokens on it.
const SUMMARY: &str = "Before anything else, for the user to grasp the post at a glance: what it \
                       is about, in one or two short sentences of Modern Standard Arabic, whatever \
                       the post's language. Keep English terms the post uses, such as AI. For a \
                       repost, what the shared post is about.";

/// What Claude reads about the `suggestion` it makes for a post, last, once it has written its
/// comments and knows whether any is worth posting. In the schema, as [`SUMMARY`] is.
const SUGGESTION: &str = "Last, what the user should do with this post, whatever you wrote \
                          above. Start with `reason`: why, in one short line of English, for the \
                          user. Then `reaction`, which every post gets: the one LinkedIn members \
                          would give it, \"like\" for a nod, \"celebrate\" for news of a job or a \
                          milestone, \"support\" for hard news or a cause, \"love\" for something \
                          heartfelt, \"insightful\" for a sharp idea, \"funny\" for humour. Then \
                          `action`, what it gets on top: \"comment\" when one of your choices can \
                          start a real conversation with this lead; \"repost\" when the post is \
                          worth showing to the user's own network, useful to their audience and \
                          in their field; \"none\" when the reaction is enough. Only with \
                          \"comment\" are your choices kept for the user; otherwise they are \
                          dropped. Where the user's instructions or notes say what to do with \
                          posts like this one (e.g. no comments on reposts, only a like on job \
                          posts), follow them here.";

/// The reactions Claude may suggest, as `Reaction` stores them.
const REACTIONS: [&str; 6] = [
    "like",
    "celebrate",
    "support",
    "love",
    "insightful",
    "funny",
];

/// The schema of a suggestion, closed, as `Suggestion` reads it:
///
/// ```json
/// { "reason": "…", "reaction": "celebrate", "action": "none" }
/// ```
///
/// `reason` first, so Claude reasons before it decides; the reaction before what comes on top.
fn suggestion_schema() -> Value {
    json!({
        "type": "object",
        "description": SUGGESTION,
        "properties": {
            "reason": { "type": "string", "minLength": 1 },
            "reaction": { "enum": REACTIONS },
            "action": { "enum": ["none", "repost", "comment"] },
        },
        "required": ["reason", "reaction", "action"],
        "additionalProperties": false,
    })
}

/// The JSON Schema of Claude's answer, ARQ-ordered: it reasons before it writes and checks
/// after, the way aguru's writers do.
///
/// 0. `summary`, only when `summarize` (a comment on a post or a repost): what the post is about,
///    in Arabic, for the feed ([`SUMMARY`]). Written first, while Claude reads the post, and in
///    the same answer as the choices, so it costs a few dozen tokens rather than a call.
///    Then `ranking`'s fields, if any (src/ranking.rs, `properties`): `importance` and `tags`,
///    judged from the activity before Claude writes anything for it.
/// 1. `leadRecap` and `language`: what this lead cares about, and the language to write in,
///    `english` or `arabic` only, decided once for all three choices. How to write in it comes
///    from the user's own writing (the Language section), so no dialect is named here.
/// 2. `choices`, each: its `approach` (planned before its text), its `text`, a `reason` for the
///    user, and its `selfCheck`: an `{ isSatisfied, rationale }` for every [`checks`] entry,
///    all required, so Claude must consider each against what it just wrote.
/// 3. `pickRationale`, then `pick`: the number of the choice it would post. A number rather than
///    a flag on each choice, so there is always exactly one.
/// 4. `suggestion`, only when `summarize` (a post): the reaction the post gets, and whether it
///    deserves a comment or a repost on top ([`suggestion_schema`]). Last, once Claude has
///    written the comments and can judge them.
pub fn schema(checks: &[Check], summarize: bool, ranking: Vec<(String, Value)>) -> Value {
    let check_properties: serde_json::Map<String, Value> = checks
        .iter()
        .map(|check| {
            let answer = json!({
                "type": "object",
                "description": check.question,
                "properties": {
                    "isSatisfied": { "type": "boolean" },
                    "rationale": {
                        "type": "string",
                        "description": "Briefly, where the choice shows it holds or breaks.",
                    },
                },
                "required": ["isSatisfied", "rationale"],
                "additionalProperties": false,
            });
            (check.key.clone(), answer)
        })
        .collect();
    let check_keys: Vec<&str> = checks.iter().map(|check| check.key.as_str()).collect();
    let summary = summarize.then(|| {
        let property = json!({
            "type": "string",
            "minLength": 1,
            "maxLength": MAX_SUMMARY_CHARS,
            "description": SUMMARY,
        });
        ("summary".to_string(), property)
    });
    // In the order Claude writes them, which `preserve_order` keeps.
    let rest = [
        (
            "leadRecap",
            json!({
                "type": "string",
                "description": "Before writing: in one or two sentences, what this lead cares about lately, from their activity, and what the user's notes ask of you for them.",
            }),
        ),
        (
            "language",
            json!({
                "type": "string",
                "enum": ["english", "arabic"],
                "description": "The language of what you answer, English or Arabic. Every choice is written in it, the way the user writes in it (see Language), whatever dialect the lead uses.",
            }),
        ),
        (
            "choices",
            json!({
                "type": "array",
                "minItems": 3,
                "maxItems": 3,
                "items": {
                    "type": "object",
                    "properties": {
                        "approach": {
                            "type": "string",
                            "description": "Before writing it: the angle this choice takes, in a few words, e.g. \"asks which roles are remote\".",
                        },
                        "text": {
                            "type": "string",
                            "minLength": 1,
                            "description": "The comment or reply, ready to post.",
                        },
                        "reason": {
                            "type": "string",
                            "minLength": 1,
                            "description": "One line for the user: what this choice does.",
                        },
                        "selfCheck": {
                            "type": "object",
                            "properties": check_properties,
                            "required": check_keys,
                            "additionalProperties": false,
                        },
                    },
                    "required": ["approach", "text", "reason", "selfCheck"],
                    "additionalProperties": false,
                },
            }),
        ),
        (
            "pickRationale",
            json!({
                "type": "string",
                "description": "Which choice is most likely to start a conversation with this lead, and why, in a sentence.",
            }),
        ),
        (
            "pick",
            json!({ "type": "integer", "minimum": 1, "maximum": 3 }),
        ),
    ];
    let suggestion = summarize.then(|| ("suggestion".to_string(), suggestion_schema()));
    let properties: serde_json::Map<String, Value> = summary
        .into_iter()
        .chain(ranking)
        .chain(rest.map(|(key, property)| (key.to_string(), property)))
        .chain(suggestion)
        .collect();
    let required: Vec<&String> = properties.keys().collect();
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Answer {
    /// Asked for a post only ([`schema`]), so absent from a reply's answer.
    #[serde(default)]
    summary: Option<String>,
    // Read only to refuse an answer without them; they guide Claude, not the user. Named with a
    // leading `_`, the Rust way to say a field is never read, and so their JSON names.
    #[serde(rename = "leadRecap")]
    _lead_recap: String,
    #[serde(rename = "language")]
    _language: AnswerLanguage,
    choices: Vec<AnswerChoice>,
    #[serde(rename = "pickRationale")]
    _pick_rationale: String,
    pick: usize,
    /// Asked for a post only ([`schema`]), as `summary` is. Read straight into the union, which
    /// refuses any other shape.
    #[serde(default)]
    suggestion: Option<Suggestion>,
}

/// The language Claude writes the choices in: only which one, as the schema's enum allows, so
/// an answer naming a dialect ("Gulf Arabic") is refused, not read.
#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum AnswerLanguage {
    English,
    Arabic,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AnswerChoice {
    // Read only to refuse a choice without it, as `Answer`'s `_lead_recap`.
    #[serde(rename = "approach")]
    _approach: String,
    text: String,
    reason: String,
    self_check: BTreeMap<String, Verdict>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Verdict {
    is_satisfied: bool,
    rationale: String,
}

/// Three new choices for a proposal, as Claude writes them when the user asks it to in a chat:
/// the input of the `revise_proposal` tool. Free-style, with no self-checks: the user is there
/// to judge them. The doc comments are the descriptions Claude reads in the tool's schema.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Revision {
    /// Exactly three choices.
    pub choices: Vec<Revised>,
    /// The number of the choice you would post: 1, 2 or 3.
    pub pick: usize,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Revised {
    /// The comment or reply, ready to post, at most 1,250 characters.
    pub text: String,
    /// One line for the user: what this choice does.
    pub reason: String,
}

/// The choices of a revision, its pick marked: the same shape rules as a written proposal's
/// (`proposals::choices`, shared with the API), with no self-checks.
pub fn revise(revision: Revision) -> Result<Vec<Written>, String> {
    let texts = revision
        .choices
        .into_iter()
        .map(|choice| (choice.text, choice.reason))
        .collect();
    proposals::choices(texts, revision.pick)
}

/// Reads Claude's answer into what to store: the post's summary when it was asked for one
/// (`summarize`, as given to [`schema`]), and the three choices, its pick marked. Claude Code
/// checked its shape against [`schema`]; this is the deterministic guard behind it, which
/// decides rather than trusting the model: it checks the shape again, refuses a choice whose own
/// self-check failed or is missing, then holds the answer to the shape every proposal has
/// (`proposals::proposed`, the API's check too), which counts the lengths itself.
///
/// | answer                                                   | result                        |
/// | -------------------------------------------------------- | ----------------------------- |
/// | three choices, every check satisfied, `"pick": 2`        | the three, the second picked  |
/// | `"  Congrats!  "` as a text                              | `"Congrats!"`                 |
/// | choice 2's `noPitch` not satisfied                       | `Err("choice 2 breaks noPitch: …")` |
/// | choice 1 missing its `note1` check                       | `Err("choice 1 did not check note1")` |
/// | a text over 1,250 characters                             | `Err`                         |
/// | two choices, or four; `"pick": 0` or `4`                 | `Err`                         |
/// | a text that is only spaces; an extra field               | `Err`                         |
/// | `" عن التوظيف "` as the summary of a post                | `Some("عن التوظيف")`          |
/// | a post's summary missing, blank, or over 300 characters  | `Err`                         |
/// | a summary in a reply's answer                            | `Err`                         |
#[cfg(test)]
pub fn read(answer: Value, checks: &[Check], summarize: bool) -> Result<Proposed, String> {
    read_answer(answer, checks, summarize).map(|read| read.proposed)
}

/// What Claude answered for a proposal, read: the proposal as it is kept ([`read`]), and the
/// three choices and the pick as Claude wrote them, which the API checks again itself and keeps
/// only when the post's suggestion is a comment.
#[derive(Debug)]
pub struct Read {
    pub proposed: Proposed,
    /// Each choice's (text, reason), in Claude's order.
    pub choices: Vec<(String, String)>,
    /// 1 to 3.
    pub pick: usize,
}

/// [`read`], keeping the choices and the pick as Claude wrote them.
pub fn read_answer(answer: Value, checks: &[Check], summarize: bool) -> Result<Read, String> {
    let answer = Answer::deserialize(answer).map_err(|error| error.to_string())?;
    for (number, choice) in (1..).zip(&answer.choices) {
        for check in checks {
            match choice.self_check.get(&check.key) {
                None => return Err(format!("choice {number} did not check {}", check.key)),
                Some(verdict) if !verdict.is_satisfied => {
                    return Err(format!(
                        "choice {number} breaks {}: {}",
                        check.key, verdict.rationale
                    ));
                }
                Some(_) => {}
            }
        }
    }
    let texts: Vec<(String, String)> = answer
        .choices
        .into_iter()
        .map(|choice| (choice.text, choice.reason))
        .collect();
    // Only a post is summarized, so `summarize` says which kind of proposal this is.
    let kind = if summarize {
        Kind::Comment
    } else {
        Kind::Reply
    };
    let proposed = proposals::proposed(
        kind,
        answer.summary.as_deref(),
        answer.suggestion,
        texts.clone(),
        answer.pick,
    )?;
    Ok(Read {
        proposed,
        choices: texts,
        pick: answer.pick,
    })
}

/// Why a proposal could not be written.
#[derive(Debug)]
pub enum Error {
    /// Claude did not answer (src/agent.rs says why).
    Agent(agent::Error),
    /// Claude answered something [`read`] refused.
    Unreadable(String),
    /// What the user keeps about themselves could not be read (src/knowledge.rs).
    Knowledge(knowledge::Error),
    Database(rusqlite::Error),
    /// The API could not be asked for the proposal's context, or answered with it.
    Api(String),
}

impl fmt::Display for Error {
    // Recorded on the proposal and shown on it, so it says what happened.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Agent(error) => write!(f, "{error}"),
            Self::Unreadable(reason) => write!(f, "The suggestions were refused: {reason}"),
            Self::Knowledge(error) => write!(f, "What you keep about yourself: {error}"),
            Self::Database(error) => write!(f, "the database failed: {error}"),
            Self::Api(error) => f.write_str(error),
        }
    }
}

impl From<crate::state::Error> for Error {
    fn from(error: crate::state::Error) -> Self {
        Self::Api(error.0)
    }
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(error)
    }
}

/// Writes one proposal this desktop leased (remote/proposals.rs): gathers its context from the
/// API, asks Claude, and answers the proposal there under the lease, which stores the choices,
/// the post's summary, importance and tags, and plans the member's automatic reaction or repost;
/// or fails it there, saying why, with how Claude was asked, when Claude did not answer or its
/// answer was refused twice. An answer refused for a lost lease is dropped: whoever holds the
/// proposal now writes it.
///
/// An `Err` is the API's, which could not be asked: the proposal stays leased, and is written
/// again once the lease runs out.
pub async fn write(
    remote: &Remote,
    knowledge: &Knowledge,
    skills: &Mirror,
    leased: &Leased,
) -> Result<(), Error> {
    let (proposal, activity) = (&leased.proposal, &leased.activity);
    // What the proposal is written from, all asked at once, as none waits on another: the
    // lead's recent activities (one more than the history holds, in case the activity itself
    // is among them), notes and past engagements, the member's settings, the brief, the
    // member's files and the org's skills brought here (for Claude to follow where one fits),
    // and what the org's levels and tags mean. One after another, eleven round trips.
    let (feed, notes, past, member, briefed, (), (), org, tags) = tokio::try_join!(
        async { Ok::<_, Error>(remote.lead_feed(&activity.lead_id, HISTORY + 1).await?) },
        async { Ok::<_, Error>(remote.notes(&activity.lead_id).await?) },
        async { Ok::<_, Error>(remote.past(&activity.lead_id, &activity.id, PAST).await?) },
        async { Ok::<_, Error>(remote.member_settings().await?) },
        brief_of(remote, proposal.kind),
        async { knowledge.sync(remote).await.map_err(Error::Knowledge) },
        async { Ok::<_, Error>(skills.sync(remote).await?) },
        async { Ok::<_, Error>(remote.org_settings().await?) },
        async { Ok::<_, Error>(remote.tags().await?) },
    )?;
    let history: Vec<Activity> = feed
        .into_iter()
        .filter(|other| other.id != activity.id)
        .take(HISTORY as usize)
        .collect();
    let offered = Offered::of(skills);
    let criteria = Criteria {
        levels: org.importance,
        tags,
    };

    let asked = ask(Asked {
        knowledge,
        skills: &offered,
        kind: proposal.kind,
        activity,
        history: &history,
        notes: &notes,
        past: &past,
        brief: &briefed.brief,
        engine: member.engine(),
        criteria: &criteria,
    })
    .await;
    let (read, ranked) = match asked.read {
        Ok(read) => read,
        Err(error) => {
            let reason = error.to_string();
            return remote
                .fail_proposal(
                    &proposal.id,
                    &leased.lease,
                    &reason,
                    asked.transcript.as_ref(),
                )
                .await
                .map_err(Error::from);
        }
    };
    let transcript = asked.transcript.unwrap_or(Value::Null);
    let answer = remote::proposals::Answer {
        lease: &leased.lease,
        summary: read.proposed.summary.as_deref(),
        suggestion: read.proposed.suggestion.as_ref(),
        choices: read
            .choices
            .iter()
            .map(|(text, reason)| remote::proposals::Written { text, reason })
            .collect(),
        pick: read.pick,
        importance: ranked.importance,
        tag_ids: &ranked.tag_ids,
        transcript: &transcript,
        strategy_id: briefed.strategy_id.as_deref(),
        member_strategy_id: briefed.member_strategy_id.as_deref(),
    };
    // Refused for a lost lease: whoever holds the proposal now writes it.
    let _ = remote.answer_proposal(&proposal.id, &answer).await?;
    Ok(())
}

/// The brief a proposal is written to, and the strategies' versions it was made from, kept with
/// the proposal as its provenance (docs/strategy.md, §8); `None` for one not saved yet.
struct Briefed {
    brief: Brief,
    strategy_id: Option<String>,
    member_strategy_id: Option<String>,
}

/// The brief a proposal of `kind` is written to (docs/strategy.md, §6): the org's strategy and
/// the member's, their instructions among it, merged for a comment on a post or a reply to a
/// comment. Without the examples that are refs, which this writer has no tool to read.
async fn brief_of(remote: &Remote, kind: Kind) -> Result<Briefed, Error> {
    let task = match kind {
        Kind::Comment => Task::Comment,
        Kind::Reply => Task::Reply,
    };
    // The org's strategy and the member's own, asked at once.
    let (org, own) = tokio::try_join!(remote.strategy(), remote.own_strategy())?;
    let mut brief = strategy::brief::brief(&org.strategy, &own.strategy, task);
    brief.examples.retain(|example| example.text.is_some());
    Ok(Briefed {
        brief,
        strategy_id: org.version.map(|version| version.id),
        member_strategy_id: own.version.map(|version| version.id),
    })
}

/// What a proposal is written from: the user's knowledge, the org's skills, what it answers and
/// its lead's context, the brief, the member's engine, and what their org's levels and tags
/// mean.
struct Asked<'a> {
    knowledge: &'a Knowledge,
    skills: &'a Offered,
    kind: Kind,
    activity: &'a Activity,
    history: &'a [Activity],
    notes: &'a [Note],
    past: &'a [Past],
    brief: &'a Brief,
    engine: Engine,
    criteria: &'a Criteria,
}

/// What came of asking Claude: what it answered, read, or why there is nothing to store; and how
/// it was asked, every attempt included, when it was (`None` when the knowledge could not be
/// read, before Claude was asked).
struct Answered {
    read: Result<(Read, Ranked), Error>,
    transcript: Option<Value>,
}

// Builds the prompt and the schema from what `asked` holds, downloads the post's images, and
// asks Claude until its answer is read (`ask_until_read`).
async fn ask(asked: Asked<'_>) -> Answered {
    let knowledge = asked.knowledge;
    // What the prompt lists of the material, and the user's folders on this device, as the
    // writer's sync left them.
    let summary = match knowledge.summary() {
        Ok(summary) => summary,
        Err(error) => {
            return Answered {
                read: Err(Error::Knowledge(error)),
                transcript: None,
            };
        }
    };
    let mut folders = knowledge.folders();
    // The skills' folder, read beside the user's when there are skills to follow.
    folders.extend(asked.skills.folder().map(Path::to_path_buf));
    // The brief's sections, the instructions among them, then the user's material, then the
    // skills: made and dropped in this block, as a section is not `Send` and the writer's task
    // awaits below.
    let system = {
        let user: Vec<Box<dyn Section + '_>> = brief::sections(asked.brief)
            .into_iter()
            .map(|section| section as Box<dyn Section + '_>)
            .chain(summary.sections(None))
            .chain(asked.skills.sections())
            .collect();
        system(&user)
    };
    let prompt = question(&Context {
        kind: asked.kind,
        activity: asked.activity,
        history: asked.history,
        notes: asked.notes,
        past: asked.past,
    });
    // The app's rules, the instructions and notes, then the brief's: its traits and style.
    let instructed = asked
        .brief
        .author
        .as_ref()
        .is_some_and(|author| author.instructions.is_some());
    let checks: Vec<Check> = checks(asked.notes, instructed)
        .into_iter()
        .chain(brief::checks(asked.brief))
        .collect();
    // Only posts, reposts included, are summarized: a comment is short enough to read as it is.
    let summarize = asked.kind == Kind::Comment;
    let schema = schema(&checks, summarize, ranking::properties(asked.criteria));
    // The post's images, as `shows` tells Claude: the first MAX_IMAGES, each that downloads.
    let urls: Vec<&str> = asked.activity.media.image_urls().take(MAX_IMAGES).collect();
    let pictures = images::fetch(&urls).await;
    let request = Request {
        engine: asked.engine,
        system: &system,
        prompt: &prompt,
        images: &pictures,
        schema: &schema,
        reading: Reading {
            workspace: knowledge.root(),
            folders: &folders,
            tools: !summary.is_empty() || !asked.skills.is_empty(),
        },
    };
    let (read, attempts) =
        ask_until_read(&request, &checks, summarize, asked.criteria, asked.brief).await;
    Answered {
        read,
        transcript: Some(transcript(&request, &urls, attempts)),
    }
}

/// How many times Claude is asked before a refused answer fails the proposal: a second try
/// usually passes, and more would spend the user's plan on a proposal that keeps breaking a rule.
const ATTEMPTS: usize = 2;

// Asks Claude until [`accept`] takes its answer and [`lint_choices`] finds nothing in it against
// `brief`, at most ATTEMPTS times. Claude not answering at all (not installed, not signed in, too
// slow) fails at once: asking again would not change it. Returns the outcome with every attempt
// made, each with all Claude streamed ([`attempt`]), whatever the outcome.
async fn ask_until_read(
    request: &Request<'_>,
    checks: &[Check],
    summarize: bool,
    criteria: &Criteria,
    brief: &Brief,
) -> (Result<(Read, Ranked), Error>, Vec<Value>) {
    let mut attempts = Vec::new();
    let mut refused = String::new();
    for _ in 0..ATTEMPTS {
        let asked = agent::ask(request).await;
        let answer = match asked.answer {
            Ok(answer) => answer,
            Err(error) => {
                attempts.push(attempt(asked.messages, "failed", Some(&error.to_string())));
                return (Err(Error::Agent(error)), attempts);
            }
        };
        let accepted = accept(answer, checks, summarize, criteria)
            .and_then(|(read, ranked)| lint_choices(&read, brief).map(|()| (read, ranked)));
        match accepted {
            Ok(read) => {
                attempts.push(attempt(asked.messages, "accepted", None));
                return (Ok(read), attempts);
            }
            Err(reason) => {
                attempts.push(attempt(asked.messages, "refused", Some(&reason)));
                refused = reason;
            }
        }
    }
    (Err(Error::Unreadable(refused)), attempts)
}

/// What a program can tell the brief rules out in the choices Claude wrote (avoided words and
/// replaced terms, length, emoji, hashtags, links, mentions: `xsocial_core::strategy::lint`),
/// each choice's first finding refusing the answer as a broken selfCheck does, so it is asked
/// again: "choice 2 breaks avoided-word: \"game-changer\" is avoided".
fn lint_choices(read: &Read, brief: &Brief) -> Result<(), String> {
    for (number, (text, _)) in (1..).zip(&read.choices) {
        if let Some(finding) = lint(text, brief).into_iter().next() {
            return Err(format!(
                "choice {number} breaks {}: {}",
                finding.kind.as_str(),
                finding.says
            ));
        }
    }
    Ok(())
}

/// Reads a whole answer: how Claude ranked and tagged the activity (src/ranking.rs, which takes
/// its fields out), then the proposal from the rest ([`read`]). Either refusing refuses the
/// answer, so a contradicted level is asked again like a broken rule.
fn accept(
    answer: Value,
    checks: &[Check],
    summarize: bool,
    criteria: &Criteria,
) -> Result<(Read, Ranked), String> {
    let (ranked, rest) = ranking::read(answer, criteria)?;
    Ok((read_answer(rest, checks, summarize)?, ranked))
}

/// One time Claude was asked, as the transcript keeps it: how it ended, `accepted`, `refused`
/// (by [`read`]) or `failed` (Claude did not answer), with why, and every message it streamed.
///
/// ```json
/// { "outcome": "refused", "reason": "choice 2 breaks noPitch: asks for a call",
///   "messages": [{ "type": "system", … }, { "type": "assistant", … }, { "type": "result", … }] }
/// ```
fn attempt(messages: Vec<Value>, outcome: &str, reason: Option<&str>) -> Value {
    json!({ "outcome": outcome, "reason": reason, "messages": messages })
}

/// Everything about writing one proposal, for the user to see what Claude was given and did:
/// the system prompt, the question, the links of the images attached to it (not their bytes,
/// which would make the transcript megabytes long; one that failed to download is listed too),
/// the schema its answer had to match, what it could read (its tools and the user's folders),
/// and each attempt with all its messages, tool calls and their results included. Kept whether
/// the proposal was written or failed.
///
/// ```json
/// { "system": "You decide how …", "prompt": "# The lead …",
///   "images": ["https://media.licdn.com/dms/image/…"], "schema": { … },
///   "tools": ["Read", "Grep", "Glob"], "folders": ["/Users/jane/Notes"],
///   "attempts": [{ "outcome": "accepted", "reason": null, "messages": [ … ] }] }
/// ```
pub fn transcript(request: &Request<'_>, images: &[&str], attempts: Vec<Value>) -> Value {
    json!({
        "system": request.system,
        "prompt": request.prompt,
        "images": images,
        "schema": request.schema,
        "tools": request.reading.tool_names(),
        "folders": request.reading.folders,
        "attempts": attempts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::activities::Target;
    use crate::models::engagements::Reaction;
    use xsocial_core::engagements::MAX_COMMENT_CHARS;

    /// Makes Jane Doe's activity of `kind`, saying `text`: her post, or her comment or reaction on
    /// someone's post.
    fn make_activity(kind: ActivityKind, text: Option<&str>) -> Activity {
        Activity {
            id: "a1".to_string(),
            lead_id: "l1".to_string(),
            lead_name: Some("Jane Doe".to_string()),
            lead_url: "https://www.linkedin.com/in/jane-doe".to_string(),
            lead_picture: None,
            lead_stage: None,
            lead_tags: Vec::new(),
            kind,
            url: "https://www.linkedin.com/feed/update/1".to_string(),
            text: text.map(str::to_string),
            // 2026-10-08T09:00:00Z
            occurred_at: (kind != ActivityKind::Reaction).then_some(1_791_450_000_000),
            target: (kind != ActivityKind::Post).then(|| Target {
                url: "https://www.linkedin.com/posts/asha".to_string(),
                text: Some("We just launched Phi-4.".to_string()),
                author: Some("Asha Sharma".to_string()),
                author_picture: None,
                author_url: None,
            }),
            media: Media::default(),
            summary: None,
            importance: None,
            tags: Vec::new(),
            engagement: None,
            created_at: 1_791_450_000_000,
            settled_at: None,
            snoozed_until: None,
            archived_at: None,
            proposal_id: None,
            proposal_status: None,
        }
    }

    fn note(text: &str) -> Note {
        Note {
            id: "n1".to_string(),
            lead_id: "l1".to_string(),
            text: text.to_string(),
            created_at: 0,
        }
    }

    // A written proposal for a post with this suggestion, and its pick when it has one.
    fn proposal(suggestion: Option<Suggestion>, pick: Option<&str>) -> Proposal {
        let choices = pick
            .map(|text| crate::models::proposals::proposal::Choice {
                id: "c1".to_string(),
                position: 1,
                text: text.to_string(),
                reason: "Warm.".to_string(),
                pick: true,
            })
            .into_iter()
            .collect();
        Proposal {
            id: "p1".to_string(),
            activity_id: "a1".to_string(),
            kind: Kind::Comment,
            status: Status::Written,
            choices,
            suggestion,
            error: None,
            created_at: 0,
            updated_at: 0,
        }
    }

    // What the extension saw the user do on LinkedIn.
    fn made(content: Content) -> Engagement {
        Engagement {
            id: "e1".to_string(),
            activity_id: "a1".to_string(),
            content,
            linkedin_urn: None,
            source: crate::models::engagements::Source::Extension,
            made_at: 0,
            undone_at: None,
            created_at: 0,
        }
    }

    #[test]
    fn says_what_claude_proposed_for_an_earlier_activity() {
        let suggestion = |action| {
            Some(Suggestion {
                reaction: Reaction::Like,
                action,
                reason: "Fits.".to_string(),
            })
        };
        let failed = Proposal {
            status: Status::Failed,
            ..proposal(None, None)
        };
        let reply = Proposal {
            kind: Kind::Reply,
            ..proposal(None, Some("Thanks!"))
        };

        assert_eq!(proposed(None), "You proposed nothing for it.");
        assert_eq!(
            proposed(Some(&failed)),
            "Your proposal for it was never written."
        );
        assert_eq!(
            proposed(Some(&proposal(suggestion(Action::None), None))),
            "You suggested: react with like."
        );
        assert_eq!(
            proposed(Some(&proposal(suggestion(Action::Repost), None))),
            "You suggested: react with like and repost."
        );
        assert_eq!(
            proposed(Some(&proposal(suggestion(Action::Comment), Some("Agreed")))),
            "You suggested: react with like and comment. Your pick: \"Agreed\""
        );
        assert_eq!(
            proposed(Some(&reply)),
            "You suggested a reply. Your pick: \"Thanks!\""
        );
    }

    #[test]
    fn says_what_was_done_on_an_earlier_activity() {
        let like = made(Content::Reaction {
            reaction: Reaction::Like,
        });
        let comment = made(Content::Comment {
            text: "Congrats!".to_string(),
        });
        let taken_back = Engagement {
            undone_at: Some(5),
            ..like.clone()
        };

        assert_eq!(done(&[]), "Done: nothing, the user let it pass");
        assert_eq!(
            done(&[like, comment]),
            "Done: reacted with like; commented: \"Congrats!\""
        );
        assert_eq!(
            done(&[taken_back]),
            "Done: reacted with like, then took it back"
        );
        assert_eq!(done(&[made(Content::Repost)]), "Done: reposted");
    }

    #[test]
    fn asks_for_comments_on_a_post_with_everything_known_about_the_lead() {
        let post = make_activity(ActivityKind::Post, Some("We're hiring!"));
        let history = [make_activity(ActivityKind::Comment, Some("Congrats!"))];
        let notes = [note("Keep it short.")];
        // An earlier post Claude suggested commenting on, where the user only liked it.
        let past = [Past {
            activity: make_activity(ActivityKind::Post, Some("We raised!")),
            proposal: Some(proposal(
                Some(Suggestion {
                    reaction: Reaction::Celebrate,
                    action: Action::Comment,
                    reason: "A milestone.".to_string(),
                }),
                Some("Congrats!"),
            )),
            engagements: vec![made(Content::Reaction {
                reaction: Reaction::Like,
            })],
        }];

        let text = question(&Context {
            kind: Kind::Comment,
            activity: &post,
            history: &history,
            notes: &notes,
            past: &past,
        });

        assert_eq!(
            text,
            "# The lead\n\n\
             Jane Doe, https://www.linkedin.com/in/jane-doe\n\
             Where they stand: not decided yet; write as to a lead you haven't engaged.\n\n\
             # What the user taught you about this lead\n\n\
             - Keep it short.\n\n\
             # What came of your earlier proposals to this lead\n\n\
             Newest first: their earlier posts and comments that the user is done with, what you\n\
             proposed for each, and what was actually done on LinkedIn.\n\
             - 2026-10-08, posted: We raised!\n  \
             You suggested: react with celebrate and comment. Your pick: \"Congrats!\"\n  \
             Done: reacted with like\n\n\
             # Their recent activity\n\n\
             Newest first, besides the one you answer:\n\
             - 2026-10-08, commented on Asha Sharma's post: Congrats!\n\n\
             # Answer this\n\n\
             Their post, from 2026-10-08:\n\
             We're hiring!\n\n\
             It shows nothing besides its text.\n\n\
             Propose three comments on it."
        );
    }

    #[test]
    fn asks_for_replies_to_a_comment_with_the_post_it_was_on() {
        let comment = make_activity(ActivityKind::Comment, Some("Congrats!"));

        let text = question(&Context {
            kind: Kind::Reply,
            activity: &comment,
            history: &[],
            notes: &[],
            past: &[],
        });

        assert!(text.contains("# What the user taught you about this lead\n\n(nothing yet)"));
        assert!(text.contains("# Their recent activity\n\nNewest first, besides the one you answer:\n(nothing else yet)"));
        assert!(text.ends_with(
            "Their comment, from 2026-10-08:\nCongrats!\n\n\
             On Asha Sharma's post:\nWe just launched Phi-4.\n\n\
             It shows nothing besides its text.\n\n\
             Propose three replies to their comment."
        ));
    }

    // A repost is a post with the original as its target (sources::repost).
    fn repost() -> Activity {
        let mut repost = make_activity(ActivityKind::Post, None);
        repost.target = make_activity(ActivityKind::Comment, None).target;
        repost
    }

    #[test]
    fn asks_for_comments_on_the_original_of_a_repost() {
        let text = question(&Context {
            kind: Kind::Comment,
            activity: &repost(),
            history: &[],
            notes: &[],
            past: &[],
        });

        assert!(text.contains(
            "They reposted Asha Sharma's post, on 2026-10-08:\nWe just launched Phi-4.\n\n\
             It shows nothing besides its text.\n\n\
             Propose three comments on it."
        ));
        assert_eq!(
            line(&repost()),
            "- 2026-10-08, reposted Asha Sharma's post: We just launched Phi-4."
        );
    }

    #[test]
    fn names_an_unnamed_lead_by_their_profile() {
        let mut post = make_activity(ActivityKind::Post, None);
        post.lead_name = None;

        let text = question(&Context {
            kind: Kind::Comment,
            activity: &post,
            history: &[],
            notes: &[],
            past: &[],
        });

        assert!(text.starts_with("# The lead\n\njane-doe, https://www.linkedin.com/in/jane-doe"));
        assert!(text.contains("Their post, from 2026-10-08:\n(no text)"));
    }

    #[test]
    fn tells_the_writer_where_an_invited_lead_stands() {
        let mut post = make_activity(ActivityKind::Post, Some("We're hiring!"));
        post.lead_stage = Some(Stage::Invited);

        let text = question(&Context {
            kind: Kind::Comment,
            activity: &post,
            history: &[],
            notes: &[],
            past: &[],
        });

        assert!(text.starts_with(
            "# The lead\n\nJane Doe, https://www.linkedin.com/in/jane-doe\n\
             Where they stand: invited."
        ));
        assert!(text.contains("Never mention or pitch the invitation."));
    }

    #[test]
    fn says_what_a_post_shows_and_that_its_images_are_attached() {
        use crate::media::Image;

        let image = |kind| Image {
            kind,
            url: "https://media.licdn.com/dms/image/v2/a/0".to_string(),
            width: None,
            height: None,
        };
        let job = Card {
            kind: CardKind::Job,
            title: "Devops Engineer".to_string(),
            subtitle: Some("Job by eyouth · Cairo".to_string()),
            url: None,
            image: Some("https://media.licdn.com/dms/image/v2/logo/0".to_string()),
        };
        let photos = Media {
            images: vec![image(ImageKind::Photo), image(ImageKind::Photo)],
            card: None,
        };
        let shared_job = Media {
            images: Vec::new(),
            card: Some(job.clone()),
        };
        let document = Media {
            images: vec![image(ImageKind::Page); 9],
            card: Some(Card {
                kind: CardKind::Document,
                title: "CV".to_string(),
                subtitle: None,
                url: None,
                image: None,
            }),
        };

        assert_eq!(
            shows(&&photos),
            "It shows 2 photos. They are attached as images after this question: look at them."
        );
        assert_eq!(
            shows(&&shared_job),
            "It shows a job: \"Devops Engineer\" (Job by eyouth · Cairo). Its picture is \
             attached as an image after this question: look at it."
        );
        assert_eq!(
            shows(&&document),
            "It shows 9 document pages; a document: \"CV\". The first 6 images are attached \
             after this question: look at them."
        );
        assert_eq!(
            shows(&&Media::default()),
            "It shows nothing besides its text."
        );
        let mut post = make_activity(ActivityKind::Post, None);
        post.media = shared_job;
        let text = question(&Context {
            kind: Kind::Comment,
            activity: &post,
            history: &[],
            notes: &[],
            past: &[],
        });
        assert!(text.contains("(no text)\n\nIt shows a job: \"Devops Engineer\""));
    }

    #[test]
    fn writes_one_line_per_activity_clipped() {
        let long = "a".repeat(400);
        let reaction = make_activity(ActivityKind::Reaction, None);

        assert_eq!(
            line(&make_activity(ActivityKind::Post, Some(&long))),
            format!("- 2026-10-08, posted: {}…", "a".repeat(300))
        );
        assert_eq!(
            line(&reaction),
            "- reacted to Asha Sharma's post: We just launched Phi-4."
        );
        assert_eq!(
            line(&make_activity(ActivityKind::Post, None)),
            "- 2026-10-08, posted: (no text)"
        );
    }

    // A self-check with every one of `checks` satisfied.
    fn passing(checks: &[Check]) -> Value {
        let verdicts: serde_json::Map<String, Value> = checks
            .iter()
            .map(|check| {
                let verdict = json!({ "isSatisfied": true, "rationale": "holds" });
                (check.key.clone(), verdict)
            })
            .collect();
        Value::Object(verdicts)
    }

    fn choice(text: &str, checks: &[Check]) -> Value {
        json!({
            "approach": "asks",
            "text": text,
            "reason": "Starts a conversation.",
            "selfCheck": passing(checks),
        })
    }

    fn answer(choices: Vec<Value>, pick: usize) -> Value {
        json!({
            "leadRecap": "Hiring engineers.",
            "language": "english",
            "choices": choices,
            "pickRationale": "It asks.",
            "pick": pick,
        })
    }

    // A choice the brief rules out (an avoided word, a hashtag in a reply) refuses the answer,
    // naming the choice and why; with no strategy at all, today's rules for replies still hold.
    #[test]
    fn refuses_a_choice_the_brief_rules_out() {
        use xsocial_core::strategy::member::MemberStrategy;
        use xsocial_core::strategy::org::Strategy;

        let checks = checks(&[], false);
        let read_of = |texts: [&str; 3]| {
            let choices = texts.iter().map(|text| choice(text, &checks)).collect();
            read_answer(answer(choices, 1), &checks, false).unwrap()
        };
        let mut org = Strategy::default();
        org.style.avoid = vec!["game-changer".to_string()];
        let brief = strategy::brief::brief(&org, &MemberStrategy::default(), Task::Reply);

        let fine = read_of(["Agreed.", "Which roles?", "Congrats!"]);
        assert_eq!(lint_choices(&fine, &brief), Ok(()));
        let avoided = read_of(["Agreed.", "A game-changer!", "Congrats!"]);
        assert_eq!(
            lint_choices(&avoided, &brief),
            Err("choice 2 breaks avoided-word: \"game-changer\" is avoided".to_string())
        );
        let tagged = read_of(["Agreed. #hiring", "Which roles?", "Congrats!"]);
        assert_eq!(
            lint_choices(&tagged, &brief),
            Err("choice 1 breaks too-many-hashtags: no hashtags here".to_string())
        );
    }

    #[test]
    fn checks_every_rule_then_every_note() {
        let checks = checks(&[note("Keep it short."), note("No jokes.")], false);

        let keys: Vec<&str> = checks.iter().map(|check| check.key.as_str()).collect();
        assert_eq!(keys.len(), RULES.len() + 2);
        assert_eq!(keys.first(), Some(&"readyToPost"));
        assert_eq!(keys[RULES.len()..], ["note1", "note2"]);
        assert_eq!(
            checks.last().unwrap().question,
            format!("It follows the user's note: \"No jokes.\". {ABOUT_THE_ACTION}")
        );
    }

    #[test]
    fn checks_the_users_instructions_between_the_rules_and_the_notes() {
        let checks = checks(&[note("Keep it short.")], true);

        let keys: Vec<&str> = checks.iter().map(|check| check.key.as_str()).collect();
        assert_eq!(keys[RULES.len()..], ["userInstructions", "note1"]);
    }

    #[test]
    fn asks_for_a_self_check_of_every_rule_and_note_on_each_choice() {
        let checks = checks(&[note("Keep it short.")], false);

        let schema = schema(&checks, false, Vec::new());

        let self_check = &schema["properties"]["choices"]["items"]["properties"]["selfCheck"];
        assert_eq!(
            self_check["required"].as_array().unwrap().len(),
            RULES.len() + 1
        );
        assert_eq!(
            self_check["properties"]["note1"]["description"],
            format!("It follows the user's note: \"Keep it short.\". {ABOUT_THE_ACTION}")
        );
        let order: Vec<&str> = schema["required"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert_eq!(
            order,
            ["leadRecap", "language", "choices", "pickRationale", "pick"]
        );
    }

    #[test]
    fn asks_for_a_post_summary_first() {
        let schema = schema(&checks(&[], false), true, Vec::new());

        let properties: Vec<&String> = schema["properties"].as_object().unwrap().keys().collect();
        assert_eq!(
            properties,
            [
                "summary",
                "leadRecap",
                "language",
                "choices",
                "pickRationale",
                "pick",
                "suggestion"
            ]
        );
        assert_eq!(schema["required"].as_array().unwrap().len(), 7);
        assert_eq!(schema["properties"]["summary"]["description"], SUMMARY);
    }

    // Judged right after the summary, from the activity alone, before anything is written; for
    // a reply, which has no summary, first.
    #[test]
    fn asks_for_the_ranking_after_the_summary() {
        let ranking = || {
            vec![
                ("importance".to_string(), json!({})),
                ("tags".to_string(), json!({})),
            ]
        };

        let post = schema(&checks(&[], false), true, ranking());
        let reply = schema(&checks(&[], false), false, ranking());

        let keys = |schema: &Value| -> Vec<String> {
            schema["required"]
                .as_array()
                .unwrap()
                .iter()
                .take(4)
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        };
        assert_eq!(keys(&post), ["summary", "importance", "tags", "leadRecap"]);
        assert_eq!(
            keys(&reply),
            ["importance", "tags", "leadRecap", "language"]
        );
    }

    // The ranking is read and taken out, the rest read as a proposal; a contradicted level
    // refuses the whole answer.
    #[test]
    fn accepts_an_answer_ranked_as_its_own_checks_say() {
        use crate::models::activities::Importance;
        use crate::models::settings::ImportanceLevels;

        let checks = checks(&[], false);
        let hi = choice("Hi", &checks);
        let criteria = Criteria {
            levels: ImportanceLevels {
                low: Some("Job posts.".to_string()),
                ..ImportanceLevels::default()
            },
            tags: Vec::new(),
        };
        let ranked = |fits: bool, level: &str| {
            let mut answer = answer(vec![hi.clone(), hi.clone(), hi.clone()], 1);
            answer["importance"] = json!({
                "low": { "evidence": "A job opening.", "fits": fits },
                "level": level,
            });
            answer
        };

        let (read, ranked_as) = accept(ranked(true, "low"), &checks, false, &criteria).unwrap();
        assert_eq!(read.proposed.choices.len(), 3);
        assert_eq!((read.choices.len(), read.pick), (3, 1));
        assert_eq!(ranked_as.importance, Some(Importance::Low));
        assert_eq!(
            accept(ranked(true, "medium"), &checks, false, &criteria).unwrap_err(),
            "importance is medium, but low fits"
        );
        // Without the criteria, the same fields are not part of a proposal.
        assert!(accept(ranked(true, "low"), &checks, false, &Criteria::default()).is_err());
    }

    // A strict union: one closed object per action, a reaction only on `react`, reason first.
    #[test]
    fn asks_for_a_reaction_and_what_comes_on_top_of_it() {
        let schema = schema(&checks(&[], false), true, Vec::new());

        let suggestion = &schema["properties"]["suggestion"];
        assert_eq!(suggestion["additionalProperties"], false);
        assert_eq!(
            suggestion["required"],
            json!(["reason", "reaction", "action"])
        );
        let keys: Vec<&str> = suggestion["properties"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, ["reason", "reaction", "action"]);
        assert_eq!(
            suggestion["properties"]["reaction"]["enum"],
            json!(REACTIONS)
        );
        assert_eq!(
            suggestion["properties"]["action"]["enum"],
            json!(["none", "repost", "comment"])
        );
    }

    #[test]
    fn asks_a_reply_for_neither_a_summary_nor_a_suggestion() {
        let schema = schema(&checks(&[], false), false, Vec::new());

        let properties = schema["properties"].as_object().unwrap();
        assert!(!properties.contains_key("summary"));
        assert!(!properties.contains_key("suggestion"));
    }

    #[test]
    fn reads_the_summary_of_a_post_only() {
        let checks = checks(&[], false);
        let hi = choice("Hi", &checks);
        let comment = json!({ "reason": "Worth it.", "reaction": "like", "action": "comment" });
        let with = |summary: Value| {
            let mut answer = answer(vec![hi.clone(), hi.clone(), hi.clone()], 1);
            answer["summary"] = summary;
            answer["suggestion"] = comment.clone();
            answer
        };

        let proposed = read(with(json!("  منشور عن التوظيف.  ")), &checks, true).unwrap();
        assert_eq!(proposed.summary.as_deref(), Some("منشور عن التوظيف."));

        let mut without = answer(vec![hi.clone(), hi.clone(), hi.clone()], 1);
        without["suggestion"] = comment.clone();
        assert_eq!(
            read(without, &checks, true).unwrap_err(),
            "the post has no summary"
        );
        assert_eq!(
            read(with(json!("   ")), &checks, true).unwrap_err(),
            "the post has no summary"
        );
        assert_eq!(
            read(with(json!("ا".repeat(301))), &checks, true).unwrap_err(),
            "the summary is 301 characters, over 300"
        );
        assert_eq!(
            read(with(json!("منشور")), &checks, false).unwrap_err(),
            "a reply has no summary"
        );
    }

    #[test]
    fn reads_the_suggestion_of_a_post_only() {
        let checks = checks(&[], false);
        let hi = choice("Hi", &checks);
        let post = |suggestion: Value| {
            let mut answer = answer(vec![hi.clone(), hi.clone(), hi.clone()], 1);
            answer["summary"] = json!("منشور");
            answer["suggestion"] = suggestion;
            answer
        };
        let celebrate =
            json!({ "reason": " A milestone. ", "reaction": "celebrate", "action": "none" });

        let proposed = read(post(celebrate), &checks, true).unwrap();
        assert_eq!(
            proposed.suggestion,
            Some(Suggestion {
                reaction: Reaction::Celebrate,
                action: Action::None,
                reason: "A milestone.".to_string(),
            })
        );

        // Shapes it refuses: no reaction, an unknown action or reaction, an extra field.
        for refused in [
            json!({ "reason": "Why", "action": "repost" }),
            json!({ "reason": "Why", "reaction": "like", "action": "share" }),
            json!({ "reason": "Why", "reaction": "wow", "action": "none" }),
            json!({ "reason": "Why", "reaction": "like", "action": "comment", "note": "x" }),
        ] {
            assert!(
                read(post(refused.clone()), &checks, true).is_err(),
                "{refused}"
            );
        }
        assert_eq!(
            read(
                post(json!({ "reason": "  ", "reaction": "like", "action": "repost" })),
                &checks,
                true
            )
            .unwrap_err(),
            "the post has no suggestion"
        );

        let mut reply = answer(vec![hi.clone(), hi.clone(), hi.clone()], 1);
        assert_eq!(
            read(reply.clone(), &checks, false).unwrap().suggestion,
            None
        );
        reply["suggestion"] = json!({ "reason": "Why", "reaction": "like", "action": "repost" });
        assert_eq!(
            read(reply, &checks, false).unwrap_err(),
            "a reply has no suggestion"
        );
    }

    #[test]
    fn keeps_the_comments_only_of_a_post_claude_suggests_commenting_on() {
        let checks = checks(&[], false);
        let hi = choice("Hi", &checks);
        let post = |action: &str| {
            let mut answer = answer(vec![hi.clone(), hi.clone(), hi.clone()], 1);
            answer["summary"] = json!("منشور");
            answer["suggestion"] = json!({ "reason": "Why", "reaction": "like", "action": action });
            read(answer, &checks, true).unwrap().choices.len()
        };

        assert_eq!(post("comment"), 3);
        assert_eq!(post("repost"), 0);
        assert_eq!(post("none"), 0);
        // A reply is only its comment.
        let reply = answer(vec![hi.clone(), hi.clone(), hi.clone()], 1);
        assert_eq!(read(reply, &checks, false).unwrap().choices.len(), 3);
    }

    #[test]
    fn reads_three_choices_and_marks_the_pick() {
        let checks = checks(&[], false);
        let choices = vec![
            choice("  Which roles?  ", &checks),
            choice("Congrats!", &checks),
            choice("Remote too?", &checks),
        ];

        let proposed = read(answer(choices, 2), &checks, false).unwrap();

        assert_eq!(proposed.summary, None);
        let summary: Vec<(&str, bool)> = proposed
            .choices
            .iter()
            .map(|choice| (choice.text.as_str(), choice.pick))
            .collect();
        assert_eq!(
            summary,
            [
                ("Which roles?", false),
                ("Congrats!", true),
                ("Remote too?", false)
            ]
        );
    }

    #[test]
    fn refuses_a_choice_that_fails_its_own_check() {
        let checks = checks(&[note("Keep it short.")], false);
        let mut pitching = choice("Book a call with me!", &checks);
        pitching["selfCheck"]["noPitch"] =
            json!({ "isSatisfied": false, "rationale": "asks for a call" });
        let choices = vec![choice("Hi", &checks), pitching, choice("Hey", &checks)];

        let refused = read(answer(choices, 1), &checks, false).unwrap_err();

        assert_eq!(refused, "choice 2 breaks noPitch: asks for a call");
    }

    #[test]
    fn refuses_a_choice_that_skipped_a_note() {
        let checks = checks(&[note("Keep it short.")], false);
        // `checks` here is the list above, so the function is named by its path.
        let without_notes = super::checks(&[], false);
        let choices = vec![
            choice("Hi", &without_notes),
            choice("Hey", &checks),
            choice("Yo", &checks),
        ];

        let refused = read(answer(choices, 1), &checks, false).unwrap_err();

        assert_eq!(refused, "choice 1 did not check note1");
    }

    #[test]
    fn counts_the_length_itself() {
        let checks = checks(&[], false);
        let long = "a".repeat(MAX_COMMENT_CHARS + 1);
        let choices = vec![
            choice("Hi", &checks),
            choice("Hey", &checks),
            choice(&long, &checks),
        ];

        let refused = read(answer(choices, 1), &checks, false).unwrap_err();

        assert_eq!(refused, "choice 3 is 1251 characters, over 1250");
    }

    #[test]
    fn refuses_an_answer_of_the_wrong_shape() {
        let checks = checks(&[], false);
        let hi = choice("Hi", &checks);
        let blank = choice("   ", &checks);
        let mut extra = answer(vec![hi.clone(), hi.clone(), hi.clone()], 1);
        extra["extra"] = json!(true);
        // A dialect, not just a language: how to write it is the user's, so it is no answer.
        let mut dialect = answer(vec![hi.clone(), hi.clone(), hi.clone()], 1);
        dialect["language"] = json!("Gulf Arabic");
        let cases = [
            dialect,
            answer(vec![hi.clone(), hi.clone()], 1),
            answer(vec![hi.clone(), hi.clone(), hi.clone(), hi.clone()], 1),
            answer(vec![hi.clone(), hi.clone(), hi.clone()], 0),
            answer(vec![hi.clone(), hi.clone(), hi.clone()], 4),
            answer(vec![hi.clone(), blank, hi.clone()], 1),
            extra,
        ];
        for case in cases {
            assert!(read(case.clone(), &checks, false).is_err(), "{case}");
        }
    }

    #[test]
    fn keeps_everything_claude_was_given_and_each_attempt() {
        let schema = json!({ "type": "object" });
        let folders = [std::path::PathBuf::from("/Users/jane/Notes")];
        let request = Request {
            engine: crate::models::settings::Engine::default(),
            system: "You decide how …",
            prompt: "# The lead",
            images: &[],
            schema: &schema,
            reading: Reading {
                workspace: std::path::Path::new("/app/knowledge"),
                folders: &folders,
                tools: true,
            },
        };
        let photo = "https://media.licdn.com/dms/image/v2/a/0";
        let attempts = vec![
            attempt(
                vec![json!({ "type": "result" })],
                "refused",
                Some("choice 2 breaks noPitch"),
            ),
            attempt(vec![json!({ "type": "result" })], "accepted", None),
        ];

        let kept = transcript(&request, &[photo], attempts);

        assert_eq!(kept["system"], "You decide how …");
        assert_eq!(kept["prompt"], "# The lead");
        assert_eq!(kept["images"], json!([photo]));
        assert_eq!(kept["schema"], schema);
        assert_eq!(kept["tools"], json!(["Read", "Grep", "Glob"]));
        assert_eq!(kept["folders"], json!(["/Users/jane/Notes"]));
        assert_eq!(
            kept["attempts"],
            json!([
                { "outcome": "refused", "reason": "choice 2 breaks noPitch",
                  "messages": [{ "type": "result" }] },
                { "outcome": "accepted", "reason": null, "messages": [{ "type": "result" }] },
            ])
        );
    }

    #[test]
    fn revises_freely_within_the_shape_rules() {
        let revised = |texts: &[&str], pick| {
            let choices = texts
                .iter()
                .map(|text| Revised {
                    text: text.to_string(),
                    reason: "Asks.".to_string(),
                })
                .collect();
            revise(Revision { choices, pick })
        };

        let written = revised(&[" Which roles? ", "Congrats!", "Remote?"], 3).unwrap();
        let summary: Vec<(&str, bool)> = written
            .iter()
            .map(|choice| (choice.text.as_str(), choice.pick))
            .collect();
        assert_eq!(
            summary,
            [
                ("Which roles?", false),
                ("Congrats!", false),
                ("Remote?", true)
            ]
        );
        assert_eq!(
            revised(&["a", "b"], 1).unwrap_err(),
            "2 choices instead of 3"
        );
        assert_eq!(
            revised(&["a", "b", "c"], 4).unwrap_err(),
            "pick 4 is not 1, 2 or 3"
        );
        assert_eq!(
            revised(&["a", " ", "c"], 1).unwrap_err(),
            "choice 2 has no text"
        );
    }

    #[test]
    fn puts_the_rules_in_the_answer_not_the_system_prompt() {
        let text = system(&[]);
        let schema = schema(&checks(&[], false), false, Vec::new());
        let self_check = &schema["properties"]["choices"]["items"]["properties"]["selfCheck"];

        assert!(text.starts_with("You decide how the person using Xsocial engages"));
        assert!(text.contains("you choose the reaction it gets"));
        assert!(text.contains("\n\n# Your answer\n\n"));
        for rule in &RULES {
            assert!(
                !text.contains(rule.rule),
                "{} is in the system prompt",
                rule.key
            );
            assert_eq!(
                self_check["properties"][rule.key]["description"], rule.rule,
                "{} is not a selfCheck field",
                rule.key
            );
        }
    }

    // Writes the next proposal waiting for an account on the API `pnpm api dev` serves, with
    // the installed Claude Code, and prints it: for judging the prompt by its results. Left out
    // of `cargo test`, as it runs on the plan of whoever runs it, and answers the proposal:
    // `XSOCIAL_EMAIL=… XSOCIAL_PASSWORD=… cargo test engagement -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "runs the installed Claude Code on a proposal waiting on the dev API"]
    async fn writes_a_real_proposal() {
        use std::sync::Arc;

        use crate::account::Account;
        use crate::cloud::Cloud;
        use crate::db::Database;
        use crate::vault::Memory;

        let email = std::env::var("XSOCIAL_EMAIL").expect("XSOCIAL_EMAIL names an account");
        let password = std::env::var("XSOCIAL_PASSWORD").expect("XSOCIAL_PASSWORD is its own");
        let account = Arc::new(Account::new(Cloud::new(), Box::new(Memory::default())));
        account.sign_in(&email, &password).await.unwrap();
        let remote = account.remote().unwrap();
        let leased = remote
            .lease_proposal()
            .await
            .unwrap()
            .expect("a proposal waits to be written");
        let db = Arc::new(Database::open_in_memory().unwrap());
        let root = std::env::temp_dir().join("xsocial-real-proposal");
        let knowledge = Knowledge::open(db, root.join("knowledge")).unwrap();
        let skills = Mirror::open(root.join("skills"), root.join("scratch")).unwrap();

        let wrote = write(&remote, &knowledge, &skills, &leased).await;

        let proposal = remote.proposal(&leased.proposal.id).await.unwrap();
        println!("{wrote:?}\n{proposal:#?}");
        assert!(wrote.is_ok(), "{wrote:?}");
    }
}

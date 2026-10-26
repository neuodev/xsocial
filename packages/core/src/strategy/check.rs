//! The limits of a strategy's fields (docs/strategy.md, §4–5), checked by the API on every save,
//! so that what is kept always fits a form, a prompt and a rule. Each check answers why a
//! strategy cannot be kept, in words for the user, or `None` when it can, as `settings`' checks
//! do; the first problem found is the one told.

use super::examples::Example;
use super::member::MemberStrategy;
use super::org::{Audience, Positioning, Proof, Strategy};
use super::pillars::Pillar;
use super::style::{Language, Style};
use super::voice::{Tone, Voice};

/// The longest a member's instructions are, in characters: a page or two, as many as Claude
/// reads in every proposal.
pub const MAX_INSTRUCTIONS: usize = 10_000;

/// The longest name, label or list item: a pillar's name, an alternative, a category, a trait
/// ("Payroll without fear", "Shortlisting from CVs and LinkedIn, then screening interviews").
/// Room for a phrase, as the agent writes them; a sentence is [`SENTENCE`].
const NAME: usize = 120;

/// The longest id an audience or a pillar is named by, which others point to it with ("fear",
/// "payroll-teams"): a slug, kept short.
const ID: usize = 60;

/// The longest sentence ("Payroll for teams of 5–200 in Egypt and the Gulf…").
const SENTENCE: usize = 200;

/// The longest note or example ("The fine is EGP 10,000. Here's how to avoid it.").
const NOTE: usize = 1_000;

/// The longest a comment may be set to: LinkedIn's limit for one, 1,250 characters.
const MAX_COMMENT: u32 = 1_250;

/// The longest a post may be set to: 10,000 characters, past any platform's usual post.
const MAX_POST: u32 = 10_000;

/// The most hashtags a style may allow.
const MAX_HASHTAGS: u8 = 30;

/// Why the org's strategy cannot be kept, or `None` when it can.
///
/// | strategy                                   | result                                              |
/// | ------------------------------------------ | --------------------------------------------------- |
/// | Ledgerly's                                 | `None`                                              |
/// | 6 pillars                                  | `at most 5 pillars`                                 |
/// | pillars at 40% and 70%                     | `the pillars' shares add up to 110%, past 100`      |
/// | a pillar for the audience "nobody"         | `a pillar names the audience "nobody", which is not one` |
/// | tone `serious` 3                           | `the tone's "serious" is from -2 to +2`             |
pub fn check_strategy(strategy: &Strategy) -> Option<String> {
    let audience_ids: Vec<&str> = strategy
        .audiences
        .iter()
        .map(|each| each.id.as_str())
        .collect();
    let pillar_ids: Vec<&str> = strategy
        .pillars
        .iter()
        .map(|each| each.id.as_str())
        .collect();

    positioning(&strategy.positioning)
        .or_else(|| count("audiences", &strategy.audiences, 4))
        .or_else(|| strategy.audiences.iter().find_map(audience))
        .or_else(|| unique("audiences", &audience_ids))
        .or_else(|| {
            optional(
                "the value proposition",
                &strategy.messaging.value_proposition,
                SENTENCE,
            )
        })
        .or_else(|| count("messages", &strategy.messaging.messages, 5))
        .or_else(|| {
            strategy.messaging.messages.iter().find_map(|message| {
                text("a message", &message.text, SENTENCE)
                    .or_else(|| count("proof points a message", &message.proof, 5))
                    .or_else(|| message.proof.iter().find_map(proof))
            })
        })
        .or_else(|| pillars(&strategy.pillars, 5))
        .or_else(|| {
            // Each pillar's audiences are the org's: "founders", not "nobody".
            strategy.pillars.iter().find_map(|pillar| {
                pillar
                    .audience_ids
                    .iter()
                    .find(|id| !audience_ids.contains(&id.as_str()))
                    .map(|id| format!("a pillar names the audience \"{id}\", which is not one"))
            })
        })
        .or_else(|| shares(strategy.pillars.iter().map(|pillar| pillar.share)))
        .or_else(|| voice(&strategy.voice, 4))
        .or_else(|| style(&strategy.style))
        .or_else(|| examples(&strategy.examples, &pillar_ids))
        .or_else(|| count("goals", &strategy.goals, 5))
        .or_else(|| {
            strategy.goals.iter().find_map(|goal| {
                text("a goal", &goal.what, SENTENCE)
                    .or_else(|| optional("a goal's measure", &goal.measure, NAME))
            })
        })
        .or_else(|| count("channel notes", &strategy.channels, 10))
        .or_else(|| {
            strategy.channels.iter().find_map(|note| {
                text("a channel note's channel", &note.channel, NAME)
                    .or_else(|| optional("a channel's cadence", &note.cadence, NAME))
                    .or_else(|| optional("a channel's notes", &note.notes, NOTE))
            })
        })
        .or_else(|| count("design-system assets", &strategy.design_system, 20))
}

/// Why a member's strategy cannot be kept, or `None` when it can. The org's pillars it picks are
/// not looked up: one the org drops later is left out of the member's brief instead.
///
/// | member strategy                            | result                                              |
/// | ------------------------------------------ | --------------------------------------------------- |
/// | Ledgerly's Head of Payroll Compliance      | `None`                                              |
/// | 4 traits                                   | `at most 3 traits`                                  |
/// | "fear" at 70% and their own pillar at 40%  | `the pillars' shares add up to 110%, past 100`      |
/// | instructions of 10,001 characters          | `the instructions' text is at most 10,000 characters`    |
pub fn check_member_strategy(member: &MemberStrategy) -> Option<String> {
    // The pillars an example may show: the org's they picked, and their own.
    let pillar_ids: Vec<&str> = member
        .org_pillars
        .iter()
        .map(|pick| pick.id.as_str())
        .chain(member.pillars.iter().map(|pillar| pillar.id.as_str()))
        .collect();

    optional("the role", &member.role, NAME)
        .or_else(|| texts("areas of expertise", &member.expertise, 5, NAME))
        .or_else(|| count("facts", &member.facts, 20))
        .or_else(|| {
            member.facts.iter().find_map(|fact| {
                text("a fact", &fact.text, SENTENCE)
                    .or_else(|| optional("a fact's source", &fact.source, SENTENCE))
            })
        })
        .or_else(|| {
            unique(
                "goals",
                &member
                    .goals
                    .iter()
                    .map(|aim| aim.as_str())
                    .collect::<Vec<_>>(),
            )
        })
        .or_else(|| {
            unique(
                "picked pillars",
                &member
                    .org_pillars
                    .iter()
                    .map(|pick| pick.id.as_str())
                    .collect::<Vec<_>>(),
            )
        })
        .or_else(|| pillars(&member.pillars, 3))
        .or_else(|| unique("pillars", &pillar_ids))
        .or_else(|| {
            // Their shares, of the org's pillars they picked and of their own, as one mix.
            let picked = member.org_pillars.iter().map(|pick| pick.share);
            let own = member.pillars.iter().map(|pillar| pillar.share);
            shares(picked.chain(own))
        })
        .or_else(|| voice(&member.voice, 3))
        .or_else(|| style(&member.style))
        .or_else(|| examples(&member.examples, &pillar_ids))
        .or_else(|| {
            optional(
                "the instructions' text",
                &member.instructions,
                MAX_INSTRUCTIONS,
            )
        })
}

// The parts, each checked as both strategies have them.

fn positioning(positioning: &Positioning) -> Option<String> {
    optional("the one-liner", &positioning.one_liner, 160)
        .or_else(|| optional("the category", &positioning.category, NAME))
        .or_else(|| count("alternatives", &positioning.alternatives, 8))
        .or_else(|| {
            positioning.alternatives.iter().find_map(|alternative| {
                text("an alternative's name", &alternative.name, NAME).or_else(|| {
                    optional(
                        "why customers use an alternative",
                        &alternative.why,
                        SENTENCE,
                    )
                })
            })
        })
        .or_else(|| count("differentiators", &positioning.differentiators, 6))
        .or_else(|| {
            positioning
                .differentiators
                .iter()
                .find_map(|differentiator| {
                    text("a differentiator", &differentiator.attribute, SENTENCE).or_else(|| {
                        text(
                            "what a differentiator gives",
                            &differentiator.value,
                            SENTENCE,
                        )
                    })
                })
        })
}

fn audience(audience: &Audience) -> Option<String> {
    text("an audience's id", &audience.id, ID)
        .or_else(|| text("an audience's name", &audience.name, NAME))
        .or_else(|| texts("roles", &audience.roles, 5, NAME))
        .or_else(|| texts("audience goals", &audience.goals, 5, SENTENCE))
        .or_else(|| texts("pains", &audience.pains, 5, SENTENCE))
        .or_else(|| texts("objections", &audience.objections, 5, SENTENCE))
}

fn proof(proof: &Proof) -> Option<String> {
    text("a proof point", &proof.claim, SENTENCE)
        .or_else(|| optional("a proof point's evidence", &proof.evidence, SENTENCE))
        .or_else(|| optional("a proof point's source", &proof.source, SENTENCE))
        .or_else(|| proof.as_of.as_deref().and_then(month))
}

/// A list of pillars, the org's or a member's own: at most `most`, each named once by its id.
fn pillars(pillars: &[Pillar], most: usize) -> Option<String> {
    count("pillars", pillars, most)
        .or_else(|| {
            pillars.iter().find_map(|pillar| {
                text("a pillar's id", &pillar.id, ID)
                    .or_else(|| text("a pillar's name", &pillar.name, NAME))
                    .or_else(|| optional("what a pillar is about", &pillar.about, SENTENCE))
                    .or_else(|| texts("topics", &pillar.topics, 10, SENTENCE))
            })
        })
        .or_else(|| {
            unique(
                "pillars",
                &pillars
                    .iter()
                    .map(|pillar| pillar.id.as_str())
                    .collect::<Vec<_>>(),
            )
        })
}

fn voice(voice: &Voice, most_traits: usize) -> Option<String> {
    count("traits", &voice.traits, most_traits)
        .or_else(|| {
            voice.traits.iter().find_map(|each| {
                text("a trait", &each.is, NAME)
                    .or_else(|| optional("what a trait is not", &each.is_not, NAME))
                    .or_else(|| optional("a trait's example", &each.example, NOTE))
            })
        })
        .or_else(|| tone(&voice.tone))
        .or_else(|| count("situations", &voice.situations, 6))
        .or_else(|| {
            voice.situations.iter().find_map(|situation| {
                text("a situation", &situation.when, NAME).or_else(|| {
                    text(
                        "how the tone shifts in a situation",
                        &situation.how,
                        SENTENCE,
                    )
                })
            })
        })
}

fn style(style: &Style) -> Option<String> {
    count("languages", &style.languages, 5)
        .or_else(|| style.languages.iter().find_map(language))
        .or_else(|| {
            unique(
                "languages",
                &style
                    .languages
                    .iter()
                    .map(|each| each.code.as_str())
                    .collect::<Vec<_>>(),
            )
        })
        .or_else(|| count("preferred terms", &style.prefer, 30))
        .or_else(|| {
            style.prefer.iter().find_map(|preference| {
                text("a preferred term", &preference.term, NAME).or_else(|| {
                    texts(
                        "terms a preferred one replaces",
                        &preference.instead_of,
                        5,
                        NAME,
                    )
                })
            })
        })
        .or_else(|| texts("avoided words", &style.avoid, 50, NAME))
        .or_else(|| {
            style
                .hashtags
                .filter(|most| *most > MAX_HASHTAGS)
                .map(|_| format!("at most {MAX_HASHTAGS} hashtags may be allowed"))
        })
        .or_else(|| texts("own hashtags", &style.own_hashtags, 10, NAME))
        .or_else(|| {
            // A hashtag is kept as its word: "LedgerlyPayroll", not "#LedgerlyPayroll" or "two words".
            style
                .own_hashtags
                .iter()
                .find(|tag| tag.contains('#') || tag.chars().any(char::is_whitespace))
                .map(|tag| format!("the hashtag \"{tag}\" is one word, without the #"))
        })
        .or_else(|| length("a comment", style.length.comment, MAX_COMMENT))
        .or_else(|| length("a post", style.length.post, MAX_POST))
        .or_else(|| optional("the formatting", &style.formatting, NOTE))
}

/// A language: its code is a language's two or three letters, with a region after a dash if
/// any ("en", "ar", "ar-eg"), and its notes a sentence or so.
fn language(language: &Language) -> Option<String> {
    let mut parts = language.code.split('-');
    let base = parts.next().unwrap_or_default();
    let region = parts.next();
    let is_code = (2..=3).contains(&base.len())
        && base.chars().all(|letter| letter.is_ascii_lowercase())
        && region.is_none_or(|region| {
            (2..=4).contains(&region.len())
                && region.chars().all(|each| each.is_ascii_alphanumeric())
        })
        && parts.next().is_none();
    if !is_code {
        return Some(format!(
            "\"{}\" is not a language's code, such as \"en\" or \"ar-eg\"",
            language.code
        ));
    }
    optional("a language's notes", &language.notes, NOTE)
}

fn examples(examples: &[Example], pillar_ids: &[&str]) -> Option<String> {
    count("examples", examples, 10).or_else(|| {
        examples.iter().find_map(|example| {
            // A ref or a text, never both, never neither.
            let refers = example.ref_id.is_some();
            let quotes = example.text.is_some();
            if refers == quotes {
                return Some("an example is a ref or a text, one of the two".to_string());
            }
            optional("an example's text", &example.text, NOTE)
                .or_else(|| text("why an example is one", &example.why, SENTENCE))
                .or_else(|| {
                    example
                        .pillar_id
                        .as_deref()
                        .filter(|id| !pillar_ids.contains(id))
                        .map(|id| format!("an example names the pillar \"{id}\", which is not one"))
                })
        })
    })
}

// The rules each field follows.

/// A text that must be there: something, and at most `most` characters. One too long is quoted,
/// its start, so whoever reads the refusal finds which of the strategy's texts to shorten.
///
/// | what              | value                                                          | result |
/// | ----------------- | -------------------------------------------------------------- | ------ |
/// | `a pillar's name` | `"  "`                                                         | `a pillar's name is empty` |
/// | `an alternative's name` | "Shortlisting from CVs and LinkedIn, then screening interviews …" (122) | `an alternative's name is at most 120 characters: "Shortlisting from CVs and LinkedIn, then…" has 122` |
fn text(what: &str, value: &str, most: usize) -> Option<String> {
    if value.trim().is_empty() {
        return Some(format!("{what} is empty"));
    }
    let length = value.chars().count();
    if length > most {
        return Some(format!(
            "{what} is at most {} characters: \"{}\" has {}",
            thousands(most),
            start_of(value),
            thousands(length)
        ));
    }
    None
}

/// How much of a text too long a refusal quotes, in characters: enough to find it by.
const QUOTED: usize = 40;

/// The first [`QUOTED`] characters of `value` and "…", or all of a shorter one, on one line:
/// "Shortlisting from CVs and LinkedIn, then screening interviews" → "Shortlisting from CVs
/// and LinkedIn, then…".
fn start_of(value: &str) -> String {
    let line = value.trim().replace('\n', " ");
    match line.char_indices().nth(QUOTED) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line,
    }
}

/// A text that may be left out, but not left empty.
fn optional(what: &str, value: &Option<String>, most: usize) -> Option<String> {
    value.as_deref().and_then(|value| text(what, value, most))
}

/// A list of at most `most` items: `count("pillars", <6 pillars>, 5)` → `at most 5 pillars`.
fn count<T>(what: &str, items: &[T], most: usize) -> Option<String> {
    (items.len() > most).then(|| format!("at most {most} {what}"))
}

/// A list of at most `most` texts, each something and at most `longest` characters.
fn texts(what: &str, items: &[String], most: usize, longest: usize) -> Option<String> {
    count(what, items, most).or_else(|| {
        items
            .iter()
            .find_map(|item| text(&format!("one of the {what}"), item, longest))
    })
}

/// Ids or values that must each be there once: `["fear", "teams", "fear"]` →
/// `two pillars are "fear"`.
fn unique(what: &str, ids: &[&str]) -> Option<String> {
    ids.iter()
        .enumerate()
        .find(|(at, id)| ids[..*at].contains(id))
        .map(|(_, id)| format!("two {what} are \"{id}\""))
}

/// Target shares of posts, in %, some maybe not given: those given add up to 100 at most, and to
/// exactly 100 once all are given.
///
/// | shares           | result                                          |
/// | ---------------- | ----------------------------------------------- |
/// | 40, 35, 25       | `None`                                          |
/// | 40, 35, not given | `None`: the third takes the rest when given    |
/// | 40, 70           | `the pillars' shares add up to 110%, past 100`  |
/// | 40, 35           | `the pillars' shares add up to 75%, not 100`    |
fn shares(shares: impl Iterator<Item = Option<u8>>) -> Option<String> {
    let shares: Vec<Option<u8>> = shares.collect();
    let total: u32 = shares.iter().flatten().map(|share| u32::from(*share)).sum();
    let all_given = !shares.is_empty() && shares.iter().all(Option::is_some);
    if total > 100 {
        return Some(format!("the pillars' shares add up to {total}%, past 100"));
    }
    if all_given && total != 100 {
        return Some(format!("the pillars' shares add up to {total}%, not 100"));
    }
    None
}

/// Each scale of a tone set from −2 to +2.
fn tone(tone: &Tone) -> Option<String> {
    [
        ("serious", tone.serious),
        ("formal", tone.formal),
        ("respectful", tone.respectful),
        ("matter-of-fact", tone.matter_of_fact),
    ]
    .into_iter()
    .find(|(_, value)| value.is_some_and(|value| !(-2..=2).contains(&value)))
    .map(|(scale, _)| format!("the tone's \"{scale}\" is from -2 to +2"))
}

/// A length set from 1 character to `most`: `length("a comment", Some(0), 1250)` →
/// `a comment is from 1 to 1,250 characters long`.
fn length(what: &str, value: Option<u32>, most: u32) -> Option<String> {
    value.filter(|value| !(1..=most).contains(value)).map(|_| {
        format!(
            "{what} is from 1 to {} characters long",
            thousands(most as usize)
        )
    })
}

/// A month as `YYYY-MM`, from January to December: "2026-10", not "10/2026" or "2026-13".
fn month(value: &str) -> Option<String> {
    let mut parts = value.split('-');
    let year = parts.next().filter(|year| year.len() == 4);
    let month = parts.next().filter(|month| month.len() == 2);
    let is_month = parts.next().is_none()
        && year.is_some_and(|year| year.chars().all(|digit| digit.is_ascii_digit()))
        && month
            .and_then(|month| month.parse::<u8>().ok())
            .is_some_and(|month| (1..=12).contains(&month));
    (!is_month).then(|| format!("\"{value}\" is not a month, such as \"2026-10\""))
}

/// A count with a comma every three digits: 10000 → "10,000"; 60 → "60".
fn thousands(count: usize) -> String {
    let digits = count.to_string();
    let mut grouped = String::new();
    for (at, digit) in digits.chars().enumerate() {
        // A comma before each group of three counted from the right: "10000" → "10,000".
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::examples::Verdict;
    use crate::strategy::ledgerly;
    use crate::strategy::member::Pick;

    fn pillar(id: &str, share: Option<u8>) -> Pillar {
        Pillar {
            id: id.to_string(),
            name: id.to_string(),
            share,
            ..Pillar::default()
        }
    }

    #[test]
    fn keeps_ledgerlys_strategies() {
        assert_eq!(check_strategy(&ledgerly::org()), None);
        assert_eq!(check_member_strategy(&ledgerly::member()), None);
    }

    #[test]
    fn keeps_an_empty_strategy() {
        assert_eq!(check_strategy(&Strategy::default()), None);
        assert_eq!(check_member_strategy(&MemberStrategy::default()), None);
    }

    #[test]
    fn refuses_more_pillars_than_five() {
        let mut org = ledgerly::org();
        org.pillars = (0..6).map(|at| pillar(&format!("p{at}"), None)).collect();

        assert_eq!(check_strategy(&org).as_deref(), Some("at most 5 pillars"));
    }

    #[test]
    fn refuses_shares_past_100_and_short_of_it_once_all_are_given() {
        let check = |shares: &[Option<u8>]| super::shares(shares.iter().copied());

        assert_eq!(check(&[Some(40), Some(35), Some(25)]), None);
        assert_eq!(check(&[Some(40), Some(35), None]), None);
        assert_eq!(
            check(&[Some(40), Some(70)]).as_deref(),
            Some("the pillars' shares add up to 110%, past 100")
        );
        assert_eq!(
            check(&[Some(40), Some(35)]).as_deref(),
            Some("the pillars' shares add up to 75%, not 100")
        );
    }

    #[test]
    fn counts_a_members_picked_and_own_pillars_as_one_mix() {
        let mut member = ledgerly::member();
        member.org_pillars = vec![Pick {
            id: "fear".to_string(),
            share: Some(70),
        }];
        member.pillars = vec![pillar("twins", Some(40))];

        assert_eq!(
            check_member_strategy(&member).as_deref(),
            Some("the pillars' shares add up to 110%, past 100")
        );
    }

    #[test]
    fn refuses_a_pillar_for_an_audience_it_does_not_have() {
        let mut org = ledgerly::org();
        org.pillars[0].audience_ids = vec!["nobody".to_string()];

        assert_eq!(
            check_strategy(&org).as_deref(),
            Some("a pillar names the audience \"nobody\", which is not one")
        );
    }

    #[test]
    fn refuses_two_pillars_of_one_id() {
        let mut org = ledgerly::org();
        org.pillars[1].id = "fear".to_string();

        assert_eq!(
            check_strategy(&org).as_deref(),
            Some("two pillars are \"fear\"")
        );
    }

    #[test]
    fn refuses_a_tone_past_its_scale() {
        let mut org = ledgerly::org();
        org.voice.tone.serious = Some(3);

        assert_eq!(
            check_strategy(&org).as_deref(),
            Some("the tone's \"serious\" is from -2 to +2")
        );
    }

    #[test]
    fn refuses_a_member_more_traits_than_three() {
        let mut member = ledgerly::member();
        member.voice.traits = vec![member.voice.traits[0].clone(); 4];

        assert_eq!(
            check_member_strategy(&member).as_deref(),
            Some("at most 3 traits")
        );
    }

    #[test]
    fn refuses_an_empty_name_and_a_long_one() {
        let mut org = ledgerly::org();
        org.pillars[0].name = "  ".to_string();
        assert_eq!(
            check_strategy(&org).as_deref(),
            Some("a pillar's name is empty")
        );

        org.pillars[0].name = "x".repeat(121);
        assert_eq!(
            check_strategy(&org).as_deref(),
            Some(
                format!(
                    "a pillar's name is at most 120 characters: \"{}…\" has 121",
                    "x".repeat(40)
                )
                .as_str()
            )
        );
    }

    #[test]
    fn refuses_an_example_both_a_ref_and_a_text_or_neither() {
        let mut org = ledgerly::org();
        org.examples = vec![Example {
            ref_id: Some("ref-1".to_string()),
            text: Some("…".to_string()),
            verdict: Verdict::Good,
            pillar_id: None,
            why: "Short.".to_string(),
        }];
        let refused = Some("an example is a ref or a text, one of the two");
        assert_eq!(check_strategy(&org).as_deref(), refused);

        org.examples[0].ref_id = None;
        org.examples[0].text = None;
        assert_eq!(check_strategy(&org).as_deref(), refused);
    }

    #[test]
    fn refuses_an_example_of_a_pillar_it_does_not_have() {
        let mut org = ledgerly::org();
        org.examples[0].pillar_id = Some("gone".to_string());

        assert_eq!(
            check_strategy(&org).as_deref(),
            Some("an example names the pillar \"gone\", which is not one")
        );
    }

    #[test]
    fn reads_language_codes_and_months() {
        let code = |code: &str| {
            language(&Language {
                code: code.to_string(),
                notes: None,
            })
        };
        assert_eq!(code("en"), None);
        assert_eq!(code("ar-eg"), None);
        assert!(code("Arabic").is_some());
        assert!(code("ar-").is_some());

        assert_eq!(month("2026-10"), None);
        assert!(month("2026-13").is_some());
        assert!(month("10/2026").is_some());
        assert!(month("2026-10-01").is_some());
    }

    #[test]
    fn refuses_a_hashtag_with_its_hash_or_a_space() {
        let mut org = ledgerly::org();
        org.style.own_hashtags = vec!["#Payroll".to_string()];

        assert_eq!(
            check_strategy(&org).as_deref(),
            Some("the hashtag \"#Payroll\" is one word, without the #")
        );
    }

    #[test]
    fn refuses_a_comment_longer_than_linkedin_takes() {
        let mut org = ledgerly::org();
        org.style.length.comment = Some(1_251);

        assert_eq!(
            check_strategy(&org).as_deref(),
            Some("a comment is from 1 to 1,250 characters long")
        );
    }

    #[test]
    fn refuses_instructions_past_10000_characters() {
        let mut member = ledgerly::member();
        member.instructions = Some("x".repeat(MAX_INSTRUCTIONS + 1));

        assert_eq!(
            check_member_strategy(&member).as_deref(),
            Some(
                format!(
                    "the instructions' text is at most 10,000 characters: \"{}…\" has 10,001",
                    "x".repeat(40)
                )
                .as_str()
            )
        );
    }

    #[test]
    fn takes_a_name_a_phrase_long() {
        let mut org = ledgerly::org();
        org.positioning.alternatives[0].name =
            "Shortlisting from CVs and LinkedIn, then screening interviews".to_string();
        org.pillars[0].name = "x".repeat(120);

        assert_eq!(check_strategy(&org), None);
    }

    #[test]
    fn keeps_an_id_a_short_slug() {
        let mut org = ledgerly::org();
        org.pillars[0].id = "x".repeat(61);

        let problem = check_strategy(&org).unwrap();

        assert!(
            problem.starts_with("a pillar's id is at most 60 characters"),
            "{problem}"
        );
    }

    #[test]
    fn quotes_the_start_of_a_text_too_long_to_find_it_by() {
        let mut org = ledgerly::org();
        org.positioning.alternatives[0].name = format!(
            "Shortlisting from CVs and LinkedIn, then screening interviews {}",
            "x".repeat(60)
        );

        assert_eq!(
            check_strategy(&org).as_deref(),
            Some(
                "an alternative's name is at most 120 characters: \"Shortlisting from CVs and \
                 LinkedIn, then…\" has 122"
            )
        );
        assert_eq!(start_of(" two\nlines "), "two lines");
    }
}

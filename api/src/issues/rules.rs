//! What the issue routes take, decided apart from them, pure, so it is tested natively: an
//! issue's title, description and due day, how an issue is named in a path (`42` or its id),
//! and the lists' filters (`?status=open`, `?priority=urgent,high`, `?assignee=me`).

use chrono::NaiveDate;
use xsocial_core::issues::priority::Priority;
use xsocial_core::issues::status::{STATUSES, Status};

use xsocial_core::issues::project::ProjectStatus;

use crate::models::issues::issue::{Assignee, InProject, Parent};

/// The longest title and description, in characters, and the most labels on one issue, as the
/// table's CHECKs allow.
pub const MAX_TITLE: usize = 255;
pub const MAX_DESCRIPTION: usize = 20_000;
pub const MAX_LABELS: usize = 20;

/// The most ideas one issue carries out.
pub const MAX_IDEAS: usize = 20;

/// `text` trimmed, when it can be an issue's title: one line of 1 to 255 characters; why not
/// otherwise.
///
/// | text                        | result                                    |
/// | --------------------------- | ----------------------------------------- |
/// | `" Draft the hiring post "` | `Ok("Draft the hiring post")`             |
/// | `"  "`                      | "an issue needs a title"                  |
/// | `"Two\nlines"`              | "an issue's title is one line"            |
/// | 256 characters              | "an issue's title is at most 255 characters" |
pub fn title_of(text: &str) -> Result<&str, String> {
    let title = text.trim();
    if title.is_empty() {
        return Err("an issue needs a title".to_string());
    }
    if title.contains(['\n', '\r']) {
        return Err("an issue's title is one line".to_string());
    }
    if title.chars().count() > MAX_TITLE {
        return Err(format!(
            "an issue's title is at most {MAX_TITLE} characters"
        ));
    }
    Ok(title)
}

/// `text` trimmed, as an issue's description: none for a blank one (`""` takes it off); why
/// not when it is over 20,000 characters.
///
/// | text           | result                                            |
/// | -------------- | ------------------------------------------------- |
/// | `" - why "`    | `Ok(Some("- why"))`                               |
/// | `"  "`         | `Ok(None)`                                        |
/// | 20,001 chars   | "an issue's description is at most 20000 characters" |
pub fn description_of(text: &str) -> Result<Option<&str>, String> {
    let description = text.trim();
    if description.chars().count() > MAX_DESCRIPTION {
        return Err(format!(
            "an issue's description is at most {MAX_DESCRIPTION} characters"
        ));
    }
    Ok(Some(description).filter(|description| !description.is_empty()))
}

/// The longest project name and summary, in characters, as the table's CHECKs allow.
pub const MAX_PROJECT_NAME: usize = 80;
pub const MAX_SUMMARY: usize = 255;

/// `text` trimmed, when it can name a project: one line of 1 to 80 characters; why not otherwise.
///
/// | text               | result                                         |
/// | ------------------ | ---------------------------------------------- |
/// | `" Hiring series "` | `Ok("Hiring series")`                         |
/// | `"  "`             | "a project needs a name"                       |
/// | 81 characters      | "a project's name is at most 80 characters"    |
pub fn project_name_of(text: &str) -> Result<&str, String> {
    let name = text.trim();
    if name.is_empty() {
        return Err("a project needs a name".to_string());
    }
    if name.contains(['\n', '\r']) {
        return Err("a project's name is one line".to_string());
    }
    if name.chars().count() > MAX_PROJECT_NAME {
        return Err(format!(
            "a project's name is at most {MAX_PROJECT_NAME} characters"
        ));
    }
    Ok(name)
}

/// `text` trimmed, as a project's summary: one line of at most 255 characters, none for a blank
/// one; why not otherwise.
///
///   " Five posts " → Some("Five posts"); "  " → None; "Two\nlines" → "a summary is one line"
pub fn summary_of(text: &str) -> Result<Option<&str>, String> {
    let summary = text.trim();
    if summary.contains(['\n', '\r']) {
        return Err("a summary is one line".to_string());
    }
    if summary.chars().count() > MAX_SUMMARY {
        return Err(format!("a summary is at most {MAX_SUMMARY} characters"));
    }
    Ok(Some(summary).filter(|summary| !summary.is_empty()))
}

/// Why a project can't start on `start` and end on `target` (each a day, or none), or `None` when
/// it can: the end never before the start.
///
///   2026-11-02, 2026-12-18 → None; 2026-11-02, none → None;
///   2026-11-02, 2026-11-01 → "a project ends on or after the day it starts"
pub fn dates_problem(start: Option<&str>, target: Option<&str>) -> Option<String> {
    match (start, target) {
        (Some(start), Some(target)) if target < start => {
            Some("a project ends on or after the day it starts".to_string())
        }
        _ => None,
    }
}

/// The project statuses `?status=` keeps to, comma-separated; every status when not given; why
/// not for a text that names none.
///
///   "planned,in-progress" → planned, in-progress; none → none (any); "active" → refused
pub fn project_statuses_of(text: Option<&str>) -> Result<Vec<ProjectStatus>, String> {
    listed(text)
        .map(|word| ProjectStatus::of(word).ok_or_else(|| format!("no status is called {word}")))
        .collect()
}

/// Which project's issues `?project=` keeps: `none` those of no project, any other text that
/// project's (an id); any project's when not given.
///
///   none → Any; "none" → None; "p1" → Of("p1")
pub fn in_project_of(text: Option<&str>) -> InProject<'_> {
    match text {
        None => InProject::Any,
        Some("none") => InProject::None,
        Some(project) => InProject::Of(project),
    }
}

/// The longest comment, in characters, as the table's CHECK allows.
pub const MAX_COMMENT: usize = 10_000;

/// `text` trimmed, when it can be a comment: 1 to 10,000 characters; why not otherwise.
///
/// | text                | result                                         |
/// | ------------------- | ---------------------------------------------- |
/// | `" Looks good "`    | `Ok("Looks good")`                             |
/// | `"  "`              | "a comment needs a few words"                  |
/// | 10,001 characters   | "a comment is at most 10000 characters"        |
pub fn comment_of(text: &str) -> Result<&str, String> {
    let body = text.trim();
    if body.is_empty() {
        return Err("a comment needs a few words".to_string());
    }
    if body.chars().count() > MAX_COMMENT {
        return Err(format!("a comment is at most {MAX_COMMENT} characters"));
    }
    Ok(body)
}

/// Why `text` can't be a due day, or `None` when it can: a day that exists, written
/// `YYYY-MM-DD`, as the table's CHECK takes.
///
/// | text                 | result                                  |
/// | -------------------- | --------------------------------------- |
/// | `"2026-11-02"`       | `None`                                  |
/// | `"2026-02-30"`       | "2026-02-30 isn't a day, as 2026-11-02" |
/// | `"2026-11-2"`        | "2026-11-2 isn't a day, as 2026-11-02"  |
pub fn day_problem(text: &str) -> Option<String> {
    // Parsed, then written back: a day written otherwise ("2026-11-2") reads back changed.
    let written = NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .ok()
        .map(|day| day.format("%Y-%m-%d").to_string());
    match written {
        Some(day) if day == text => None,
        _ => Some(format!("{text} isn't a day, as 2026-11-02")),
    }
}

/// How a path names an issue: by its number (`/issues/42`, `#42`) or by its id.
#[derive(Debug, PartialEq, Eq)]
pub enum Key<'a> {
    Number(i64),
    Id(&'a str),
}

/// The key `segment` names: all digits, a number; anything else, an id (ids are UUIDs, with
/// dashes, so never all digits).
///
///   "42" → Number(42); "0d6b0e8e-…" → Id("0d6b0e8e-…")
pub fn key_of(segment: &str) -> Key<'_> {
    let digits = !segment.is_empty() && segment.bytes().all(|byte| byte.is_ascii_digit());
    match segment.parse::<i64>() {
        Ok(number) if digits => Key::Number(number),
        _ => Key::Id(segment),
    }
}

/// The statuses `?status=` keeps to: each comma-separated status, `open` standing for every open
/// one and `closed` for done and canceled; every status when not given; why not for a text that
/// names none.
///
/// | text                      | statuses                                     |
/// | ------------------------- | -------------------------------------------- |
/// | none                      | none (any)                                   |
/// | `"backlog"`               | backlog                                      |
/// | `"todo,in-progress"`      | todo, in-progress                            |
/// | `"open"`                  | backlog, todo, in-progress, in-review        |
/// | `"closed"`                | done, canceled                               |
/// | `"doing"`                 | "no status is called doing"                  |
pub fn statuses_of(text: Option<&str>) -> Result<Vec<Status>, String> {
    let mut statuses = Vec::new();
    for word in listed(text) {
        // A set's statuses, or the one named.
        let named: Vec<Status> = match word {
            "open" => STATUSES.into_iter().filter(|s| !s.is_closed()).collect(),
            "closed" => STATUSES.into_iter().filter(|s| s.is_closed()).collect(),
            _ => vec![Status::of(word).ok_or_else(|| format!("no status is called {word}"))?],
        };

        // Each once, in the order first named: "closed,done" is done, canceled.
        for status in named {
            if !statuses.contains(&status) {
                statuses.push(status);
            }
        }
    }
    Ok(statuses)
}

/// The priorities `?priority=` keeps to, comma-separated; every priority when not given; why not
/// for a text that names none.
///
///   "urgent,high" → urgent, high; none → none (any); "p1" → "no priority is called p1"
pub fn priorities_of(text: Option<&str>) -> Result<Vec<Priority>, String> {
    listed(text)
        .map(|word| Priority::of(word).ok_or_else(|| format!("no priority is called {word}")))
        .collect()
}

/// Whose issues `?assignee=` keeps: `me` the member asking, `none` no one's, any other text that
/// member's (an id); anyone's when not given.
///
///   none → Any; "me" (asked by jane) → Member("jane"); "none" → Nobody; "omar" → Member("omar")
pub fn assignee_of<'a>(text: Option<&'a str>, me: &'a str) -> Assignee<'a> {
    match text {
        None => Assignee::Any,
        Some("me") => Assignee::Member(me),
        Some("none") => Assignee::Nobody,
        Some(member) => Assignee::Member(member),
    }
}

/// Where in the tree `?parent=` keeps issues: `none` the top-level ones, any other text those
/// right under that issue (its id or its number, which the route reads); anywhere when not given.
///
///   none → Any; "none" → Top; "42" → Of("42")
pub fn parent_of(text: Option<&str>) -> Parent<'_> {
    match text {
        None => Parent::Any,
        Some("none") => Parent::Top,
        Some(issue) => Parent::Of(issue),
    }
}

/// The comma-separated words of `text`, trimmed, the blank ones left out:
/// " todo, ,in-review" → "todo", "in-review".
fn listed(text: Option<&str>) -> impl Iterator<Item = &str> {
    text.unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|word| !word.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_a_title_of_one_trimmed_line() {
        assert_eq!(
            title_of(" Draft the hiring post "),
            Ok("Draft the hiring post")
        );
        assert_eq!(title_of(&"x".repeat(MAX_TITLE)).map(str::len), Ok(255));
        assert_eq!(title_of("  "), Err("an issue needs a title".to_string()));
        assert_eq!(
            title_of("Two\nlines"),
            Err("an issue's title is one line".to_string())
        );
        assert!(title_of(&"x".repeat(MAX_TITLE + 1)).is_err());
    }

    #[test]
    fn takes_a_blank_description_as_none() {
        assert_eq!(description_of(" - why "), Ok(Some("- why")));
        assert_eq!(description_of("  \n"), Ok(None));
        assert!(description_of(&"x".repeat(MAX_DESCRIPTION + 1)).is_err());
    }

    #[test]
    fn names_a_project_in_one_line_with_a_short_summary() {
        assert_eq!(project_name_of(" Hiring series "), Ok("Hiring series"));
        assert!(project_name_of("  ").is_err());
        assert!(project_name_of(&"x".repeat(MAX_PROJECT_NAME + 1)).is_err());
        assert_eq!(summary_of(" Five posts "), Ok(Some("Five posts")));
        assert_eq!(summary_of("  "), Ok(None));
        assert!(summary_of("Two\nlines").is_err());
    }

    #[test]
    fn keeps_a_projects_end_on_or_after_its_start() {
        assert_eq!(dates_problem(Some("2026-11-02"), Some("2026-12-18")), None);
        assert_eq!(dates_problem(Some("2026-11-02"), Some("2026-11-02")), None);
        assert_eq!(dates_problem(Some("2026-11-02"), None), None);
        assert!(dates_problem(Some("2026-11-02"), Some("2026-11-01")).is_some());
    }

    #[test]
    fn reads_project_statuses_and_which_projects_issues() {
        assert_eq!(
            project_statuses_of(Some("planned,in-progress")),
            Ok(vec![ProjectStatus::Planned, ProjectStatus::InProgress])
        );
        assert!(project_statuses_of(Some("active")).is_err());
        assert_eq!(in_project_of(None), InProject::Any);
        assert_eq!(in_project_of(Some("none")), InProject::None);
        assert_eq!(in_project_of(Some("p1")), InProject::Of("p1"));
    }

    #[test]
    fn takes_a_comment_of_a_few_words_trimmed() {
        assert_eq!(comment_of(" Looks good "), Ok("Looks good"));
        assert_eq!(
            comment_of("  \n"),
            Err("a comment needs a few words".to_string())
        );
        assert!(comment_of(&"x".repeat(MAX_COMMENT + 1)).is_err());
    }

    #[test]
    fn takes_a_due_day_that_exists_written_in_full() {
        assert_eq!(day_problem("2026-11-02"), None);
        assert_eq!(day_problem("2028-02-29"), None, "a leap year's");
        assert!(day_problem("2026-02-30").is_some());
        assert!(day_problem("2026-11-2").is_some());
        assert!(day_problem("2 Nov").is_some());
    }

    #[test]
    fn names_an_issue_by_its_number_or_its_id() {
        assert_eq!(key_of("42"), Key::Number(42));
        assert_eq!(
            key_of("0d6b0e8e-6b5a-4f6e-9a54-3c1f2d7e8b90"),
            Key::Id("0d6b0e8e-6b5a-4f6e-9a54-3c1f2d7e8b90")
        );
        assert_eq!(key_of("+42"), Key::Id("+42"), "digits only");
        assert_eq!(key_of(""), Key::Id(""));
    }

    #[test]
    fn reads_the_statuses_and_their_sets() {
        use Status::*;

        assert_eq!(statuses_of(None), Ok(vec![]));
        assert_eq!(statuses_of(Some("backlog")), Ok(vec![Backlog]));
        assert_eq!(
            statuses_of(Some(" todo, ,in-progress")),
            Ok(vec![Todo, InProgress])
        );
        assert_eq!(
            statuses_of(Some("open")),
            Ok(vec![Backlog, Todo, InProgress, InReview])
        );
        assert_eq!(statuses_of(Some("closed,done")), Ok(vec![Done, Canceled]));
        assert_eq!(
            statuses_of(Some("doing")),
            Err("no status is called doing".to_string())
        );
    }

    #[test]
    fn reads_the_priorities() {
        assert_eq!(
            priorities_of(Some("urgent,high")),
            Ok(vec![Priority::Urgent, Priority::High])
        );
        assert_eq!(priorities_of(None), Ok(vec![]));
        assert!(priorities_of(Some("p1")).is_err());
    }

    #[test]
    fn reads_where_in_the_tree_to_keep_issues() {
        assert_eq!(parent_of(None), Parent::Any);
        assert_eq!(parent_of(Some("none")), Parent::Top);
        assert_eq!(parent_of(Some("42")), Parent::Of("42"));
    }

    #[test]
    fn reads_whose_issues_to_keep() {
        assert_eq!(assignee_of(None, "jane"), Assignee::Any);
        assert_eq!(assignee_of(Some("me"), "jane"), Assignee::Member("jane"));
        assert_eq!(assignee_of(Some("none"), "jane"), Assignee::Nobody);
        assert_eq!(assignee_of(Some("omar"), "jane"), Assignee::Member("omar"));
    }
}

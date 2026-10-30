//! The differ (docs/pulls.md, §6.1): orders the changed files of the diffs this member started,
//! on this desktop, with Claude Code, under the API's fenced lease. Its loop and heartbeat
//! (run.rs); ordering one diff, pass by pass (build.rs); how a diff is cut into passes (plan.rs),
//! what each pass asks (prompt.rs), how its answer is read and checked (answer.rs), and how far
//! a build is, for the window to show (progress.rs).

pub mod answer;
pub mod build;
pub mod plan;
pub mod progress;
pub mod prompt;
pub mod run;

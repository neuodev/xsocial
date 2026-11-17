//! The heartbeat that tells an AI engine at work from one that hangs. Every line `claude`
//! streams is a sign it is working (a word of its answer, a tool call, a tool's result), and
//! puts off the moment it is given up on; only silence for too long stops it. A tool still
//! running gets longer: while it works, `claude` streams nothing.
//!
//! Pure: it is told when each line came, as time since the start, and reads no clock, so its
//! rule is tested without waiting (`conversation::run_conversation` runs it against the real
//! clock).

use std::collections::HashSet;
use std::fmt;
use std::time::Duration;

use super::events::{Event, read_events};

/// How long `claude` may go without a sign of work, and work at most, before it is stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Silence with no tool running: it is thinking or writing, which streams a line every few
    /// seconds in a chat (`--include-partial-messages`), so this long means it hangs.
    pub quiet: Duration,
    /// Silence while a tool runs: an Apify lookup or a long list can take minutes.
    pub tool: Duration,
    /// The most one answer may take, however busy: a last guard against a loop.
    pub total: Duration,
}

/// A question (a proposal, a diff's notes): a few take under a minute.
pub const QUESTION: Limits = Limits {
    quiet: Duration::from_secs(5 * 60),
    tool: Duration::from_secs(15 * 60),
    total: Duration::from_secs(15 * 60),
};

/// A chat message: the agent may call the app's tools dozens of times in one answer.
pub const CHAT: Limits = Limits {
    quiet: Duration::from_secs(5 * 60),
    tool: Duration::from_secs(15 * 60),
    total: Duration::from_secs(60 * 60),
};

/// Which limit stopped `claude`, with how long it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expiry {
    /// It went quiet, no tool running, this long.
    Quiet(Duration),
    /// A tool it called ran this long without returning.
    Tool(Duration),
    /// It worked this long in all, the most one answer may take.
    Total(Duration),
}

impl fmt::Display for Expiry {
    /// Shown to the user, in whole minutes (5 min → "5 minutes").
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let whole_minutes = |limit: &Duration| limit.as_secs() / 60;
        match self {
            Self::Quiet(limit) => write!(
                f,
                "The AI engine went quiet for {} minutes, so it was stopped",
                whole_minutes(limit)
            ),
            Self::Tool(limit) => write!(
                f,
                "A tool the AI engine called ran {} minutes without answering, so it was stopped",
                whole_minutes(limit)
            ),
            Self::Total(limit) => write!(
                f,
                "The AI engine worked {} minutes, the most one answer may take, so it was stopped",
                whole_minutes(limit)
            ),
        }
    }
}

/// What the watch knows of one run of `claude`: when it last heard from it, and the tool calls
/// started and not yet returned.
#[derive(Debug)]
pub struct Watch {
    limits: Limits,
    /// When the last line came, as time since the start.
    heard_at: Duration,
    /// The ids of the tool calls running (`toolu_01…`).
    running: HashSet<String>,
}

impl Watch {
    /// A watch on a run just started: nothing heard yet, so the quiet limit counts from the start.
    pub fn new(limits: Limits) -> Self {
        Self {
            limits,
            heard_at: Duration::ZERO,
            running: HashSet::new(),
        }
    }

    /// Hears `line`, streamed `at` since the start: a sign of work, and, for a tool call
    /// starting or returning, one running more or less. A line that isn't an event (a word of
    /// the answer, a note, a stray line) still counts as a sign of work.
    pub fn hear(&mut self, line: &str, at: Duration) {
        self.heard_at = at;
        for event in read_events(line).unwrap_or_default() {
            match event {
                Event::ToolStarted { call, .. } => {
                    self.running.insert(call);
                }
                Event::ToolFinished { call, .. } => {
                    self.running.remove(&call);
                }
                _ => {}
            }
        }
    }

    /// When `claude` is given up on unless it streams again, as time since the start, and the
    /// limit that stops it then: the quiet one (the tool one while a tool runs) after the last
    /// line, or the total one, whichever comes first.
    ///
    /// | heard at | a tool running | chat stops at         |
    /// | -------- | -------------- | --------------------- |
    /// | nothing  | no             | 0 + 5 = 5 min, quiet  |
    /// | 4 min    | no             | 4 + 5 = 9 min, quiet  |
    /// | 4 min    | yes            | 4 + 15 = 19 min, tool |
    /// | 58 min   | no             | 60 min, total         |
    pub fn deadline(&self) -> (Duration, Expiry) {
        let (allowed, silence) = if self.running.is_empty() {
            (self.limits.quiet, Expiry::Quiet(self.limits.quiet))
        } else {
            (self.limits.tool, Expiry::Tool(self.limits.tool))
        };
        let silent_until = self.heard_at + allowed;
        if silent_until < self.limits.total {
            return (silent_until, silence);
        }
        (self.limits.total, Expiry::Total(self.limits.total))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `count` minutes as a duration: 5 → 300 s.
    fn minutes(count: u64) -> Duration {
        Duration::from_secs(count * 60)
    }

    // Lines as Claude Code streams them: a word of the answer, a tool call and its result.
    const WORD: &str = r#"{"type":"stream_event","event":{"type":"content_block_delta"}}"#;
    const CALLED: &str = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"mcp__xsocial__set_lead_tags","input":{}}]}}"#;
    const RETURNED: &str = r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"{}"}]}}"#;

    #[test]
    fn gives_up_after_the_quiet_limit_from_the_start() {
        let watch = Watch::new(CHAT);

        assert_eq!(watch.deadline(), (minutes(5), Expiry::Quiet(minutes(5))));
    }

    #[test]
    fn puts_it_off_with_every_line() {
        let mut watch = Watch::new(CHAT);

        watch.hear(WORD, minutes(4));

        assert_eq!(watch.deadline(), (minutes(9), Expiry::Quiet(minutes(5))));
    }

    #[test]
    fn waits_longer_while_a_tool_runs_then_quiet_again_once_it_returns() {
        let mut watch = Watch::new(CHAT);

        watch.hear(CALLED, minutes(1));
        let running = watch.deadline();
        watch.hear(RETURNED, minutes(10));
        let returned = watch.deadline();

        assert_eq!(running, (minutes(16), Expiry::Tool(minutes(15))));
        assert_eq!(returned, (minutes(15), Expiry::Quiet(minutes(5))));
    }

    #[test]
    fn stops_at_the_total_however_busy() {
        let mut watch = Watch::new(CHAT);

        watch.hear(WORD, minutes(58));

        assert_eq!(watch.deadline(), (minutes(60), Expiry::Total(minutes(60))));
    }

    #[test]
    fn hears_dozens_of_tool_calls_as_work_past_five_minutes() {
        let mut watch = Watch::new(CHAT);

        // 40 tags, one every 15 seconds: 10 minutes of work, never 5 of silence.
        for call in 0..40 {
            let at = Duration::from_secs(call * 15);
            watch.hear(CALLED, at);
            watch.hear(RETURNED, at + Duration::from_secs(1));
        }

        assert_eq!(
            watch.deadline(),
            (
                Duration::from_secs(39 * 15 + 1) + minutes(5),
                Expiry::Quiet(minutes(5))
            )
        );
    }

    #[test]
    fn says_which_limit_stopped_it_in_minutes() {
        assert_eq!(
            Expiry::Quiet(minutes(5)).to_string(),
            "The AI engine went quiet for 5 minutes, so it was stopped"
        );
    }
}

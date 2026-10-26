//! How urgent an issue is (docs/issues.md, §3.1): Linear's five, the same in every org.

use crate::text_enum;

/// How urgent an issue is; `None` until someone says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Priority {
    None,
    Urgent,
    High,
    Medium,
    Low,
}

text_enum!(Priority {
    None => "none",
    Urgent => "urgent",
    High => "high",
    Medium => "medium",
    Low => "low",
});

/// Every priority, in the lists' order, most urgent first and the ones no one rated last (a
/// priority's place here is its rank: `urgent` 0, `none` 4).
pub const PRIORITIES: [Priority; 5] = [
    Priority::Urgent,
    Priority::High,
    Priority::Medium,
    Priority::Low,
    Priority::None,
];

impl Priority {
    /// The priority of `text`; none for a text no priority has.
    ///
    ///   "urgent" → Urgent; "p1" → none
    pub fn of(text: &str) -> Option<Priority> {
        PRIORITIES
            .into_iter()
            .find(|priority| priority.as_str() == text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_priority_back_from_its_text() {
        for priority in PRIORITIES {
            assert_eq!(Priority::of(priority.as_str()), Some(priority));
        }
        assert_eq!(Priority::of("p1"), None);
    }
}

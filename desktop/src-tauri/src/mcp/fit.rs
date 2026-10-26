//! Pages small enough for Claude to read in one answer. Claude Code takes at most about 25,000
//! tokens from one tool call; past that it saves the answer to a file and tells Claude to read it
//! there, so a page of 100 activities (226,354 characters) never reached it whole. A list tool's
//! page is cut, before it is answered, to as many of its items as fit in [`BUDGET`] bytes of
//! JSON, its `next` then the first item left out, so paging goes on where it stopped: a page
//! holds fewer items than asked rather than more than Claude can read.
//!
//!   100 activities of ~2,260 bytes each, budget 40,000 → the first 17, `next` the 18th's id

use serde::Serialize;

use crate::models::activities::FeedPage;
use crate::state::{CardPage, CheckPage, ProposalPage, RunPage, SchedulePage};

/// The most bytes of JSON a page's items take: 40,000, about 10,000 tokens of English and fewer
/// characters of Arabic (two bytes each), well under Claude Code's 25,000 tokens with the rest
/// of the answer.
pub const BUDGET: usize = 40_000;

/// A page a list tool answers: its items, and the id the next page starts at.
pub trait Page {
    /// Each item's size, as JSON, in bytes, in order.
    fn sizes(&self) -> Vec<usize>;
    /// Keeps the first `keep` items; the next page then starts at the first one left out.
    fn keep(&mut self, keep: usize);
}

/// `page` cut to the items that fit in [`BUDGET`].
pub fn fitted<P: Page>(mut page: P) -> P {
    let keep = kept(&page.sizes(), BUDGET);
    page.keep(keep);
    page
}

/// How many of the first items fit in `budget` bytes, together; at least one, so a page always
/// moves on, however big its first item.
///
/// | sizes             | budget | kept |
/// | ----------------- | ------ | ---- |
/// | 10, 10, 10        | 25     | 2    |
/// | 10, 10            | 100    | 2    |
/// | 500, 10           | 100    | 1    |
/// | none              | 100    | 0    |
fn kept(sizes: &[usize], budget: usize) -> usize {
    let mut total = 0;
    let fit = sizes
        .iter()
        .take_while(|size| {
            total += **size;
            total <= budget
        })
        .count();
    fit.max(sizes.len().min(1))
}

/// An item's size as JSON, in bytes; 0 for one that can't be written (none can).
fn size(item: &impl Serialize) -> usize {
    serde_json::to_vec(item).map_or(0, |json| json.len())
}

/// A page type as a [`Page`]: the field holding its items, and how an item names itself (its
/// id, which a page's `next` is). Past `keep`, the item there becomes `next`, the rest dropped.
macro_rules! page {
    ($page:ty, $items:ident, $id:expr) => {
        impl Page for $page {
            fn sizes(&self) -> Vec<usize> {
                self.$items.iter().map(size).collect()
            }

            fn keep(&mut self, keep: usize) {
                let Some(first_left) = self.$items.get(keep) else {
                    return;
                };
                self.next = Some($id(first_left));
                self.$items.truncate(keep);
            }
        }
    };
}

page!(
    FeedPage,
    activities,
    |activity: &crate::models::activities::Activity| activity.id.clone()
);
page!(CardPage, activities, |card: &crate::state::ActivityCard| {
    card.activity.id.clone()
});
page!(
    ProposalPage,
    proposals,
    |card: &crate::state::ProposalCard| card.proposal.id.clone()
);
page!(
    SchedulePage,
    schedules,
    |card: &crate::state::ScheduleCard| card.schedule.id.clone()
);
page!(RunPage, runs, |run: &crate::models::runs::Run| run
    .id
    .clone());
page!(
    CheckPage,
    scrapes,
    |scrape: &crate::models::scrapes::Scrape| scrape.id.clone()
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::runs::{Run, Status, Trigger};

    #[test]
    fn keeps_what_fits_and_always_one() {
        assert_eq!(kept(&[10, 10, 10], 25), 2);
        assert_eq!(kept(&[10, 10], 100), 2);
        assert_eq!(kept(&[500, 10], 100), 1);
        assert_eq!(kept(&[], 100), 0);
    }

    /// A page of runs, ids "r1000", "r1001", …, each the same size.
    fn runs(count: usize) -> RunPage {
        let run = |n: usize| Run {
            id: format!("r{}", 1_000 + n),
            trigger: Trigger::Manual,
            slot: None,
            status: Status::Succeeded,
            planned: None,
            planned_tiers: None,
            started_at: 0,
            heard_at: Some(0),
            finished_at: None,
        };
        RunPage {
            runs: (0..count).map(run).collect(),
            next: None,
        }
    }

    #[test]
    fn cuts_a_page_to_the_budget_its_next_the_first_left_out() {
        let page = runs(2_000);
        let each = page.sizes().first().copied().expect("a run");

        let fitted = fitted(page);

        let fit = BUDGET / each;
        assert_eq!(fitted.runs.len(), fit);
        assert_eq!(fitted.next, Some(format!("r{}", 1_000 + fit)));
    }

    #[test]
    fn leaves_a_page_that_fits_as_it_was() {
        let mut page = runs(3);
        page.next = Some("r3".into());

        let fitted = fitted(page);

        assert_eq!(fitted.runs.len(), 3);
        assert_eq!(fitted.next.as_deref(), Some("r3"));
    }
}

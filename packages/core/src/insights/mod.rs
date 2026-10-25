//! Insights (docs/content.md, §4.7): what the org's posts that went out say, computed on request
//! from a period's posts and their metrics (`metrics`), never stored, the same for the window,
//! the agent (`get_content_insights`) and any MCP agent. Pure: the clock and the member's time
//! zone are passed in. One part per module:
//!
//! - [`measured`]: what is read, a post on one channel with its figures, and the rates from them;
//! - [`weeks`]: impressions, interactions and their rate, by the week posts went out;
//! - [`times`]: each channel's best weekday and hour to post at;
//! - [`works`]: the median rate by media, content tag, length and source;
//! - [`top`]: the publications that did best, by interactions and by rate;
//! - [`answer`]: all of them for a period, as the API answers them.
//!
//! The strategy's pillars join "what works" with the strategy's learning (docs/strategy.md, §11).

pub mod answer;
pub mod measured;
pub mod times;
pub mod top;
pub mod weeks;
pub mod works;

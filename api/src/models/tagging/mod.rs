//! The tags an org puts on its leads and its companies (migrations/0053_tagging.sql): the two
//! sets of tags (`lead_tags`, `company_tags`) and what each is on (`lead_tag_links`,
//! `company_tag_links`), read and written alike for either subject (packages/core,
//! tagging::Subject).

pub mod links;
pub mod tags;

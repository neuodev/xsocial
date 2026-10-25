//! What the org's members save to learn from for their own posts (docs/content.md, §4.2): refs
//! of three kinds, LinkedIn posts, links and texts, kept on the API (api/src/refs.rs) and read
//! here as packages/core writes them, so the window, the extension's panel and Claude read the
//! same JSON. The local table (migrations/0051_refs.sql) is from before the cloud; nothing reads
//! it now.

// A post as a page shows it, a ref of any kind, a page of them, and what is sent to save some,
// shared with the API.
pub use xsocial_core::refs::{
    Kind, Media, NewActivityRef, NewLink, NewRefs, NewText, Post, Ref, RefPage,
};

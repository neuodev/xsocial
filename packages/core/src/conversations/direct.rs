//! A DM's key (docs/chat.md, §1, §3): the one place a DM is found by its members, unique in its
//! org, so the same people opening a DM always find the same one, never a second.

use std::collections::BTreeSet;

use crate::ids::UserId;

/// The most members a DM has besides the one opening it; more make a channel.
pub const MAX_DIRECT_OTHERS: usize = 9;

/// What joins the members' ids in a key. An id holding it would make two sets of members share a
/// key, so such an id is refused (the API's ids are UUIDs, which never do).
const KEY_SEPARATOR: &str = ",";

/// The key of the DM between `opener` and `other_members`: every member's id, the opener's
/// included, once each, sorted, joined by `,`. Whoever opens it, in whatever order, gets the
/// same key.
///
/// It takes the member opening it and the others they chose, and returns `None` when:
///
/// - there are more than [`MAX_DIRECT_OTHERS`] others, oneself and repeats aside;
/// - an id holds a `,`.
///
/// With no others, or only oneself, it is the member's own DM: their notes.
///
/// ```
/// use xsocial_core::conversations::direct::make_direct_key;
/// use xsocial_core::ids::UserId;
///
/// let [u1, u2, u3] = ["u1", "u2", "u3"].map(|id| UserId::parse(id).unwrap());
/// assert_eq!(make_direct_key(&u2, [&u3, &u1]).as_deref(), Some("u1,u2,u3"));
/// assert_eq!(make_direct_key(&u3, [&u1, &u2, &u1]).as_deref(), Some("u1,u2,u3"));
/// assert_eq!(make_direct_key(&u1, []).as_deref(), Some("u1"));
/// ```
pub fn make_direct_key<'a>(
    opener: &'a UserId,
    other_members: impl IntoIterator<Item = &'a UserId>,
) -> Option<String> {
    // The opener and the others, each once, sorted (a BTreeSet keeps its items in order).
    let members: BTreeSet<&str> = std::iter::once(opener)
        .chain(other_members)
        .map(UserId::as_str)
        .collect();
    if members.len() > MAX_DIRECT_OTHERS + 1 {
        return None;
    }
    let has_unkeyable_id = members.iter().any(|member| member.contains(KEY_SEPARATOR));
    if has_unkeyable_id {
        return None;
    }
    Some(Vec::from_iter(members).join(KEY_SEPARATOR))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_the_same_people_alike_whoever_opens_it() {
        let [u1, u2] = ["u1", "u2"].map(|id| UserId::parse(id).unwrap());
        assert_eq!(make_direct_key(&u1, [&u2]), make_direct_key(&u2, [&u1]));
        assert_eq!(make_direct_key(&u1, [&u2]).as_deref(), Some("u1,u2"));
    }

    #[test]
    fn keys_a_dm_with_oneself_as_one_member() {
        let u1 = UserId::parse("u1").unwrap();
        assert_eq!(make_direct_key(&u1, [&u1]).as_deref(), Some("u1"));
        assert_eq!(make_direct_key(&u1, []).as_deref(), Some("u1"));
    }

    #[test]
    fn takes_at_most_nine_others() {
        let make_user_ids = |numbers: std::ops::RangeInclusive<u32>| -> Vec<UserId> {
            numbers
                .map(|number| UserId::parse(&format!("u{number:02}")).unwrap())
                .collect()
        };
        let opener = UserId::parse("u01").unwrap();
        let nine_others = make_user_ids(2..=10);
        let ten_others = make_user_ids(2..=11);

        assert!(make_direct_key(&opener, &nine_others).is_some());
        assert_eq!(make_direct_key(&opener, &ten_others), None);
        // Repeats and oneself count once.
        let nine_others_twice_and_me = nine_others.iter().chain(&nine_others).chain([&opener]);
        assert!(make_direct_key(&opener, nine_others_twice_and_me).is_some());
    }

    #[test]
    fn refuses_an_id_it_could_not_key_apart() {
        let [opener, id_with_a_comma] = ["u1", "u2,u3"].map(|id| UserId::parse(id).unwrap());
        assert_eq!(make_direct_key(&opener, [&id_with_a_comma]), None);
    }
}

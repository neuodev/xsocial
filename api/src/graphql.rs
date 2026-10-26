//! Whether a GraphQL document only reads, so the agent's questions of GitHub (src/github.rs)
//! never change anything there, whatever the org's token may do: every operation it defines is a
//! query, never a mutation or a subscription.
//!
//! A document is a list of definitions, each opened by its keyword at the top level (outside any
//! `{ … }` and `( … )`), or by a bare `{`, a query's short form:
//!
//! ```graphql
//! # A comment saying "mutation" changes nothing.
//! query Merged($q: String!) { search(query: $q, type: ISSUE, first: 20) { …PR } }
//! fragment PR on PullRequest { title body: bodyText }
//! ```
//!
//! So the document is read once, its strings and comments skipped, and the first word of each
//! top-level definition checked. Anything GraphQL itself would refuse (an unclosed brace or
//! string) is left for GitHub to refuse: no operation of it runs.

/// The longest document asked, in characters: far more than any question needs.
pub const MAX_QUERY_CHARS: usize = 20_000;

/// Why GitHub isn't asked `document`, or `None` when it only reads.
///
/// | document                                          | result                              |
/// | ------------------------------------------------- | ----------------------------------- |
/// | `{ viewer { login } }`                            | `None`                              |
/// | `query Q { … } fragment F on Repository { … }`    | `None`                              |
/// | `query { repository(name: "mutation") { … } }`    | `None`: a string, not a keyword     |
/// | `# mutation` then `{ viewer { login } }`          | `None`: a comment                   |
/// | `mutation { addStar(…) { … } }`                   | "…only reads…"                      |
/// | `query A { … } mutation B { … }`                  | "…only reads…"                      |
/// | `subscription { … }`                              | "…only reads…"                      |
/// | `   `                                             | "give a query…"                     |
/// | 20,001 characters                                 | "…at most 20000 characters"         |
pub fn read_only_problem(document: &str) -> Option<String> {
    if document.trim().is_empty() {
        return Some("give a query: a GraphQL document, `{ viewer { login } }`".to_string());
    }
    if document.chars().count() > MAX_QUERY_CHARS {
        return Some(format!("a query is at most {MAX_QUERY_CHARS} characters"));
    }
    let writes = definitions(document)
        .into_iter()
        .any(|keyword| matches!(keyword, "mutation" | "subscription"));
    writes.then(|| {
        "the agent's GitHub access only reads: ask a query, never a mutation or a subscription"
            .to_string()
    })
}

/// The first word of each top-level definition of `document`, in order; `"{"` for a query in
/// its short form. `query A { a } { b } fragment F on X { c }` → `["query", "{", "fragment"]`.
fn definitions(document: &str) -> Vec<&str> {
    let bytes = document.as_bytes();
    let mut found = Vec::new();
    // How deep in braces and parentheses the reading is, and whether the next word or brace at
    // the top level opens a definition: at the start, and again once one's braces close.
    let (mut braces, mut parentheses) = (0usize, 0usize);
    let mut opening = true;
    let mut at = 0;
    while at < bytes.len() {
        let top = braces == 0 && parentheses == 0;
        match bytes[at] {
            b'#' => at = line_end(bytes, at),
            b'"' => at = string_end(bytes, at),
            b'{' => {
                if top && opening {
                    found.push("{");
                    opening = false;
                }
                braces += 1;
                at += 1;
            }
            b'}' => {
                braces = braces.saturating_sub(1);
                opening = braces == 0 && parentheses == 0;
                at += 1;
            }
            b'(' => {
                parentheses += 1;
                at += 1;
            }
            b')' => {
                parentheses = parentheses.saturating_sub(1);
                at += 1;
            }
            byte if byte == b'_' || byte.is_ascii_alphabetic() => {
                let end = name_end(bytes, at);
                if top && opening {
                    found.push(&document[at..end]);
                    opening = false;
                }
                at = end;
            }
            _ => at += 1,
        }
    }
    found
}

/// Where the comment starting at `at` ends: past its line's end. `# a\n{` from 0 → 4.
fn line_end(bytes: &[u8], at: usize) -> usize {
    bytes[at..]
        .iter()
        .position(|&byte| byte == b'\n')
        .map_or(bytes.len(), |offset| at + offset + 1)
}

/// Where the string starting at `at` ends: past its closing quote, or the document's end for one
/// never closed. A block string (`"""…"""`) closes only at three quotes; any other skips each
/// escaped character (`\"`). `"a\"b" x` from 0 → 6; `"""a"b""" x` from 0 → 9.
fn string_end(bytes: &[u8], at: usize) -> usize {
    if bytes[at..].starts_with(b"\"\"\"") {
        let rest = &bytes[at + 3..];
        return rest
            .windows(3)
            .position(|window| window == b"\"\"\"")
            .map_or(bytes.len(), |offset| at + 3 + offset + 3);
    }
    let mut end = at + 1;
    while end < bytes.len() {
        match bytes[end] {
            b'\\' => end += 2,
            b'"' => return end + 1,
            _ => end += 1,
        }
    }
    bytes.len()
}

/// Where the name starting at `at` ends: past its letters, digits and underscores, as GraphQL's
/// names are ASCII. `query Q` from 0 → 5.
fn name_end(bytes: &[u8], at: usize) -> usize {
    bytes[at..]
        .iter()
        .position(|&byte| byte != b'_' && !byte.is_ascii_alphanumeric())
        .map_or(bytes.len(), |offset| at + offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_each_top_level_definitions_first_word() {
        assert_eq!(
            definitions("query A($n: Int = 3) { a(first: $n) { b } } { c } fragment F on X { d }"),
            ["query", "{", "fragment"]
        );
        assert_eq!(definitions("{ a { b { c } } }"), ["{"]);
    }

    #[test]
    fn lets_a_query_through_whatever_its_strings_and_comments_say() {
        for document in [
            "{ viewer { login } }",
            "query Merged($q: String!) { search(query: $q, type: ISSUE, first: 20) { issueCount } }",
            "query { repository(owner: \"acme\", name: \"mutation\") { id } }",
            "query { a(text: \"say \\\"mutation\\\" here\") }",
            "query { a(text: \"\"\"a \"mutation\" { here\"\"\") }",
            "# mutation { addStar }\n{ viewer { login } }",
            "query A { a } fragment F on Mutation { b }",
            "query($since: GitTimestamp) { a(since: $since) }",
        ] {
            assert_eq!(read_only_problem(document), None, "{document}");
        }
    }

    #[test]
    fn refuses_a_mutation_or_a_subscription_anywhere_in_the_document() {
        for document in [
            "mutation { addStar(input: { starrableId: \"x\" }) { clientMutationId } }",
            "  mutation M { a }",
            "query A { a } mutation B { b }",
            "{ a } subscription S { b }",
            "fragment F on X { a } mutation { b }",
        ] {
            let problem = read_only_problem(document).unwrap_or_default();
            assert!(problem.contains("only reads"), "{document}");
        }
    }

    #[test]
    fn refuses_an_empty_or_overlong_document() {
        assert!(
            read_only_problem("  \n")
                .unwrap()
                .starts_with("give a query")
        );
        let long = format!("{{ a }} #{}", "x".repeat(MAX_QUERY_CHARS));
        assert!(read_only_problem(&long).unwrap().contains("at most 20000"));
    }
}

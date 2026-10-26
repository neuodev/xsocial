---
name: github
description: Reads the org's GitHub repositories with query_github (GitHub's GraphQL API, read only) to learn what the product does and what shipped. Use when asked about the product, what shipped in a span ("last week", "this month"), a release, a feature, or for material to write about.
---

# Reading the org's GitHub repositories

`query_github` asks GitHub's GraphQL API (v4) with the org's token and returns GitHub's answer as
it came: `data`, and `errors` for what it couldn't read. It only reads; a mutation is refused.
`list_repositories` gives the repositories to read, each with what it is and its context (where
features land, how releases are tagged, what to skip): follow it.

## How to ask

- Pass values as variables (`$q`, `$owner`), never written into the query.
- Ask for the fields you need, at most 50 items at a time; page with `pageInfo { hasNextPage
  endCursor }` and `after: $after` only when you need more.
- Leave long fields (`bodyText`, a file's `text`) out of lists: list first, then read the few
  that matter one by one. An answer over 100,000 characters is refused.
- Dates are ISO 8601 (`2026-10-19`). Work out a span from today's date: "last week" is the seven
  days before today.
- An `errors` entry of type `NOT_FOUND` means the token can't see that repository, or it doesn't
  exist: say so, and go on with the rest.

## Recipes

**What shipped in a span**: pull requests merged into the default branch.

```graphql
query Shipped($q: String!) {
  search(query: $q, type: ISSUE, first: 50) {
    issueCount
    nodes {
      ... on PullRequest { number title url mergedAt labels(first: 5) { nodes { name } } }
    }
  }
}
```

`{ "q": "repo:acme/app is:pr is:merged merged:2026-10-19..2026-10-26" }`; several repositories:
`repo:acme/app repo:acme/www …`.

**One pull request in depth**: what it says, what it touched, what it closed.

```graphql
query Pull($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) {
    pullRequest(number: $number) {
      title url mergedAt bodyText
      files(first: 50) { nodes { path additions deletions } }
      closingIssuesReferences(first: 5) { nodes { number title } }
    }
  }
}
```

**Releases**, the latest first, with their notes:

```graphql
query Releases($owner: String!, $name: String!) {
  repository(owner: $owner, name: $name) {
    releases(first: 10, orderBy: { field: CREATED_AT, direction: DESC }) {
      nodes { name tagName publishedAt url description }
    }
  }
}
```

**Commits on the default branch** since a date, for a repository that merges without pull
requests:

```graphql
query Commits($owner: String!, $name: String!, $since: GitTimestamp!) {
  repository(owner: $owner, name: $name) {
    defaultBranchRef {
      target {
        ... on Commit {
          history(first: 50, since: $since) {
            nodes { messageHeadline committedDate url }
          }
        }
      }
    }
  }
}
```

**A file, or a folder's entries**, at a branch, tag or commit (`HEAD` for the default branch):

```graphql
query Read($owner: String!, $name: String!, $expression: String!) {
  repository(owner: $owner, name: $name) {
    object(expression: $expression) {
      ... on Blob { byteSize text }
      ... on Tree { entries { name type path } }
    }
  }
}
```

`{ "expression": "HEAD:README.md" }`, `"HEAD:docs"`, `"v2.3.0:CHANGELOG.md"`. Read a README, a
CHANGELOG or a docs folder to learn what a feature is for before you describe it.

**Issues** closed or opened in a span: search with `is:issue is:closed closed:>=2026-10-19`.

## Turning it into what the user asked for

- Lead with what users get, not the code: a feature, in a sentence a customer would understand.
  Group pull requests that make one feature, and drop what users never see (`chore`, `ci`,
  `test`, `refactor`, dependency bumps) unless asked.
- State only what you read. Link each feature to its pull request or release, and say when
  something is unclear rather than guess what it does.
- Repositories may be private: never quote secrets, customers' names, internal hosts or
  security details from them in anything meant to be posted.

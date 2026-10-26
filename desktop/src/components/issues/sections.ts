// The Tasks screen's pages, in order, each a list of the org's issues (issues.tsx), nested under
// it in the sidebar (navigation.ts), as Linear's: the member's own first, then the team's work in
// hand, what waits to be planned, and everything.
//
//   mine     My issues    assigned to the member, open
//   active   Active       planned or under way: todo, in progress, in review
//   backlog  Backlog      not planned yet
//   all      All issues   every issue, the closed included
export const SECTIONS = ["mine", "active", "backlog", "all"] as const;

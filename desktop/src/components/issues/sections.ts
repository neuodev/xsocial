// The Tasks screen's pages, in order (issues.tsx), nested under it in the sidebar (navigation.ts),
// as Linear's: the member's own first, then the team's work in hand, what waits to be planned,
// everything, and the projects the work belongs to.
//
//   mine      My issues    assigned to the member, open
//   active    Active       planned or under way: todo, in progress, in review
//   backlog   Backlog      not planned yet
//   all       All issues   every issue, the closed included
//   projects  Projects     the org's projects, each opening on its page with its issues
export const SECTIONS = ["mine", "active", "backlog", "all", "projects"] as const;

// The pages listing issues: every page but Projects.
export type IssuePage = Exclude<(typeof SECTIONS)[number], "projects">;

// The Content screen's pages, in order, each one of its parts (content.tsx), nested under it in
// the sidebar (navigation.ts): the work first (ideas, the drafts written from them, what is
// scheduled to go out), then what it draws on (refs, channels), and last the strategy everything
// is written to (docs/strategy.md). A part comes with the stage that builds it (docs/content.md,
// §7): what was published, the insights and the library join these as they are built.
export const SECTIONS = ["ideas", "drafts", "scheduled", "refs", "channels", "strategy"] as const;

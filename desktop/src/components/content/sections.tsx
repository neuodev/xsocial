// The Content screen's pages, in order, each one of its parts (content.tsx), nested under it in
// the sidebar (navigation.ts): the work first (ideas, then the drafts written from them), then
// what it draws on (refs, channels). A part comes with the stage that builds it (docs/content.md,
// §7): what is scheduled, what was published, the insights and the library join these as they
// are built.
export const SECTIONS = ["ideas", "drafts", "refs", "channels"] as const;

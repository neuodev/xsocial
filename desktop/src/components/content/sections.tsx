// The Content screen's pages, in order, each one of its parts (content.tsx), nested under it in
// the sidebar (navigation.ts). A part comes with the stage that builds it (docs/content.md, §7):
// assets, drafts, what is scheduled, what was published and the insights join these as they are
// built.
export const SECTIONS = ["ideas", "refs", "channels"] as const;

// The Content screen's pages, in order, each one of its parts (content.tsx), nested under it in
// the sidebar (navigation.ts): the work first (ideas, the drafts written from them, what is
// scheduled to go out, what went out, what it says), then what it draws on (refs, channels), and
// last the strategy everything is written to (docs/strategy.md). A part comes with the stage
// that builds it (docs/content.md, §7): the library joins these as it is built.
export const SECTIONS = [
	"ideas",
	"drafts",
	"scheduled",
	"published",
	"insights",
	"refs",
	"channels",
	"strategy",
] as const;

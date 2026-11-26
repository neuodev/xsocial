// Xsocial's shared UI: DESIGN.md's primitives, used by the desktop window and the extension's
// side panel alike, and what both show the same: the Xsocial agent and the toasts. Each takes what
// varies as props (the agent, its `AgentSource`) and knows nothing of either app.
//
// The styles come separately, once, from the app's entry: `import "@xsocial/ui/styles.css"`.

export {
	Agent,
	type AgentBarProps,
	type AgentLayout,
	type AgentView,
	NEW_CHAT,
} from "@/agent/agent";
export {
	AgentContext,
	type Ask,
	type AskRequest,
	referencing,
	revisionDraft,
	useAgent,
	useAsk,
} from "@/agent/ask";
export { FIRST_WIDTH as FIRST_AGENT_WIDTH } from "@/agent/dock";
export type { FileToSend } from "@/agent/files";
export { AgentIcon } from "@/agent/icon";
export { AgentPanel, type AgentPlacement, type AgentState, CLOSED } from "@/agent/panel";
export { type Quote, type QuoteSource, quoteSource, sendQuote } from "@/agent/quote";
export { Quoting } from "@/agent/quoting";
export { plainOf, type Reference, titleOf } from "@/agent/reference";
export { isMac, isShortcut, keysOf } from "@/agent/shortcut";
export {
	type AgentSource,
	type AttachmentRef,
	type Loaded,
	type Mention,
	useLoad,
} from "@/agent/source";
export { Avatar } from "@/avatar";
export { Bars, type Column, type Limit } from "@/bars";
export { Button, IconButton, ModeButton } from "@/button";
export { Calendar, type CalendarDay } from "@/calendar";
export { Chart, type Series } from "@/chart";
export { Checkbox } from "@/checkbox";
export { Chip } from "@/chip";
export { ChoiceList, Choices } from "@/choices";
export { Clamped } from "@/clamped";
export { coalesced } from "@/coalesce";
export { CopyButton } from "@/copy";
export { type Arm, Cross } from "@/cross";
export { Dialog } from "@/dialog";
export { Donut, type Slice } from "@/donut";
export { startDrops } from "@/drops";
export { Editable, endless, GrowingText } from "@/editable";
export { fillPage, MarkdownEditor, pageMarkdown, replacePage, tidy } from "@/editor/editor";
export { type Embed, type Library, sizeOf } from "@/editor/embed";
export { type Format, fillShared, replaceShared, TextEditor } from "@/editor/field";
export { Picker } from "@/editor/picker";
export type { Shared, Writer } from "@/editor/shared";
export { EmptyState } from "@/empty";
export { FilterBar, FilterMenu, HiddenByFilters } from "@/filter";
export { Find } from "@/find";
export { Flow, type FlowLink, type FlowNode } from "@/flow";
export { GithubIcon } from "@/github";
export {
	coloredOf,
	colouredExactly,
	highlightFromFiles,
	highlightPatch,
	languageOf,
	type Sides,
	type Token,
} from "@/highlight";
export { type ImportanceCounts, ImportanceTabs, type ShelfTab } from "@/importance";
export { initials } from "@/initials";
export { CHEVRON, INPUT, SEARCH, SELECT, TEXTAREA } from "@/input";
export { Json } from "@/json";
export { IMPORTANCE_NAMES, type Importance, ImportanceBars, Labels } from "@/labels";
export { useLatest } from "@/latest";
export { LinkedinIcon } from "@/linkedin";
export { type Fill, Room, type Wire } from "@/live/room";
export { changeOf, fillTree, treeOf, writeTree } from "@/live/tree";
export { takingTurns } from "@/live/turns";
export { GhostMark, Logo, Mark } from "@/logo";
export { type Found, Lookup } from "@/lookup";
export { Markdown, MarkdownLine } from "@/markdown";
export { Menu, type MenuAction } from "@/menu";
export { Meter, type MeterLevel } from "@/meter";
export {
	dayOf,
	daysOn,
	momentOf,
	monthOf,
	shifted,
	timeOf,
	weekOf,
	weeksOf,
} from "@/moments";
export { More } from "@/more";
export type { AnyOf, FilterGroup, FilterOption, OneOf } from "@/narrowing";
export { Notice } from "@/notice";
export { type OverflowAction, OverflowMenu } from "@/overflow";
export { Page } from "@/page";
export { type CursorPage, type Pages, usePages } from "@/pages";
export {
	Palette,
	type PaletteAsk,
	type PaletteItem,
	type PaletteSection,
} from "@/palette";
export { type LineMark, type LinePress, LineRow, Patch } from "@/patch";
export { SidePeek } from "@/peek";
export { Pill } from "@/pill";
export { VideoPlayer } from "@/player";
export { Popover } from "@/popover";
export { countsLine, PostCard, type ShownPost } from "@/post";
export { ProgressBar, type Share } from "@/progress";
export { type Choice, Property, type PropertyLook, PropertySet } from "@/property";
export { REACTION_LOOKS, ReactionPicker } from "@/reaction";
export { onRetry, retryFailed } from "@/retry";
export { Segmented } from "@/segmented";
export { type Option, Select } from "@/select";
export { SendButton } from "@/send";
export { Sentinel } from "@/sentinel";
export { useSettled } from "@/settled";
export { Skeleton } from "@/skeleton";
export { Spinner } from "@/spinner";
export {
	STAGE_NAMES,
	STAGE_RECOMMENDATIONS,
	StageIcon,
	StageMark,
	StagePill,
} from "@/stages";
export { Switch } from "@/switch";
export { type TabItem, Tabs } from "@/tabs";
export { TagPills } from "@/tags";
export { ago } from "@/time";
export { tintColorOf } from "@/tint";
export { Toasts, toast, toastDone } from "@/toasts";
export { Tooltip } from "@/tooltip";
export { Unavailable } from "@/unavailable";
export { hunksOf, type PatchHunk, type PatchLine } from "@/unified";
export { Viewer } from "@/viewer";
export { WhenPicker } from "@/when";

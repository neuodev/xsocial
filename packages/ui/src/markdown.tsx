import type { ReactNode } from "react";
import ReactMarkdown, { type Components, type ExtraProps } from "react-markdown";
import remarkGfm from "remark-gfm";

// Each Markdown element in DESIGN.md's type: body text in ink, headings a step up, code in Geist
// Mono on the soft grey. Every block takes `dir="auto"`, so an Arabic paragraph reads right to
// left and an English one left to right in the same answer. A list goes by its first letter
// (`directionOf`), all its items with it: an Arabic list's indent and bullets go on its right,
// beside its items, rather than its items reading right to left in a list indented on the left,
// their bullets hanging past its edge. Worked out here, not by the browser's `dir="auto"`, which
// skips every part with a `dir` of its own: the paragraphs of a list whose items are spread out.
//
//   • Starts with a greeting.          (an English list: bullets on the left)
//          .تبدأ بتحية «السلام عليكم» •  (an Arabic one: bullets on the right)
//
// Links are left to `Markdown`, which knows how the app opens them.
const COMPONENTS: Components = {
	p: ({ children }) => <p dir="auto">{children}</p>,
	h1: ({ children }) => <Heading>{children}</Heading>,
	h2: ({ children }) => <Heading>{children}</Heading>,
	h3: ({ children }) => <Heading>{children}</Heading>,
	ul: ({ children, node }) => (
		<ul dir={listDirection(node)} className="list-disc space-y-1 ps-5">
			{children}
		</ul>
	),
	ol: ({ children, node }) => (
		<ol dir={listDirection(node)} className="list-decimal space-y-1 ps-5">
			{children}
		</ol>
	),
	// No `dir` of its own: each item reads in its list's direction.
	li: ({ children }) => <li>{children}</li>,
	strong: ({ children }) => <strong className="font-semibold text-ink">{children}</strong>,
	code: ({ children }) => (
		<code className="rounded-sm bg-hairline-soft px-1 font-mono text-body-sm">{children}</code>
	),
	pre: ({ children }) => (
		<pre className="overflow-x-auto rounded-sm bg-hairline-soft p-3 font-mono text-body-sm">
			{children}
		</pre>
	),
	blockquote: ({ children }) => (
		<blockquote dir="auto" className="border-hairline border-s-2 ps-3 text-body">
			{children}
		</blockquote>
	),
	table: ({ children }) => (
		<div className="overflow-x-auto">
			<table className="w-full text-body-sm">{children}</table>
		</div>
	),
	th: ({ children }) => (
		<th className="border-hairline border-b px-2 py-1 text-start font-semibold">{children}</th>
	),
	td: ({ children }) => <td className="border-hairline border-b px-2 py-1">{children}</td>,
};

// A part of the answer as react-markdown hands it to a component, and what it holds.
type Part = NonNullable<ExtraProps["node"]>;
type Inner = Part["children"][number];

// A list's direction, by its words; the browser's guess for one react-markdown gave no part of.
function listDirection(node: Part | undefined): Direction {
	if (node === undefined) return "auto";
	return directionOf(textOf(node));
}

// A part's words in order, without its markup: "**Starts** with" → "Starts with".
function textOf(part: Part | Inner): string {
	if (part.type === "text") return part.value;
	if (part.type === "element") return part.children.map(textOf).join("");
	return "";
}

type Direction = "rtl" | "ltr" | "auto";

// The scripts written right to left: Arabic, Hebrew, Syriac, Thaana, N'Ko.
const RIGHT_TO_LEFT =
	/[\p{Script=Arabic}\p{Script=Hebrew}\p{Script=Syriac}\p{Script=Thaana}\p{Script=Nko}]/u;

// Which way a text reads, by its first letter, as the browser's `dir="auto"` decides; the
// browser's guess for a text with no letter.
//
// | text                              | direction |
// | --------------------------------- | --------- |
// | `تبدأ بتحية: "How are you"`       | rtl       |
// | `"How are you" تبدأ`              | ltr       |
// | `1. «السلام»`                     | rtl (digits and marks are no letter) |
// | `1, 2, 3`                         | auto      |
export function directionOf(text: string): Direction {
	const first = text.match(/\p{L}/u)?.at(0);
	if (first === undefined) return "auto";
	if (RIGHT_TO_LEFT.test(first)) return "rtl";
	return "ltr";
}

function Heading({ children }: { children?: ReactNode }) {
	return (
		<p dir="auto" className="text-label-sm text-ink">
			{children}
		</p>
	);
}

// A link, opened by the app (`openLink`) rather than followed in place: the desktop window opens
// web pages in the browser, the extension's panel in a new tab.
function Link({
	href,
	children,
	openLink,
}: {
	href?: string;
	children?: ReactNode;
	openLink: (url: string) => void;
}) {
	if (href === undefined) return <>{children}</>;
	return (
		<button
			type="button"
			title={href}
			className="cursor-pointer text-link hover:text-link-deep hover:underline"
			onClick={() => openLink(href)}
		>
			{children}
		</button>
	);
}

// Text written in Markdown (GitHub's flavour: lists, tables, bold), such as Claude's answers,
// laid out in the app's type. Raw HTML in it is shown as text, never run. `openLink` opens a link
// the user pressed.
export function Markdown({ text, openLink }: { text: string; openLink: (url: string) => void }) {
	const components: Components = {
		...COMPONENTS,
		a: ({ href, children }) => (
			<Link href={href} openLink={openLink}>
				{children}
			</Link>
		),
	};
	return (
		<div className="flex flex-col gap-2 text-body-md text-ink">
			<ReactMarkdown remarkPlugins={[remarkGfm]} components={components}>
				{text}
			</ReactMarkdown>
		</div>
	);
}

// The Markdown a single line may hold, inline: code, bold, italics, struck text and links;
// anything else (a heading, a list) kept as its text. It takes its size and colour from where it
// sits; its code is DESIGN.md's rich-text inline code (§8): Geist Mono, a faint wash and ring,
// rounded 3px. A changed file's why, as Claude writes it: "Adds `pauseWithoutCamera`, which…".
const INLINE: Components = {
	p: ({ children }) => <>{children}</>,
	code: ({ children }) => (
		<code className="rounded-code bg-code-inline px-1 py-px font-mono text-inline-code ring-1 ring-code-ring ring-inset">
			{children}
		</code>
	),
	strong: ({ children }) => <strong className="font-semibold">{children}</strong>,
};

// A line written in Markdown, inline: `MarkdownLine text="Adds \`Preview\`."` shows `Preview` as
// code. `openLink` opens a link the user pressed.
export function MarkdownLine({
	text,
	openLink,
}: {
	text: string;
	openLink: (url: string) => void;
}) {
	const components: Components = {
		...INLINE,
		a: ({ href, children }) => (
			<Link href={href} openLink={openLink}>
				{children}
			</Link>
		),
	};
	return (
		<ReactMarkdown
			components={components}
			remarkPlugins={[remarkGfm]}
			allowedElements={["p", "code", "strong", "em", "del", "a"]}
			unwrapDisallowed
		>
			{text}
		</ReactMarkdown>
	);
}

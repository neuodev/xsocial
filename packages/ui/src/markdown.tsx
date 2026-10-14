import type { ReactNode } from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";

// Each Markdown element in DESIGN.md's type: body text in ink, headings a step up, code in Geist
// Mono on the soft grey. Every block takes `dir="auto"`, so an Arabic paragraph reads right to
// left and an English one left to right in the same answer. Links are left to `Markdown`, which
// knows how the app opens them.
const COMPONENTS: Components = {
	p: ({ children }) => <p dir="auto">{children}</p>,
	h1: ({ children }) => <Heading>{children}</Heading>,
	h2: ({ children }) => <Heading>{children}</Heading>,
	h3: ({ children }) => <Heading>{children}</Heading>,
	ul: ({ children }) => <ul className="list-disc space-y-1 ps-5">{children}</ul>,
	ol: ({ children }) => <ol className="list-decimal space-y-1 ps-5">{children}</ol>,
	li: ({ children }) => <li dir="auto">{children}</li>,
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

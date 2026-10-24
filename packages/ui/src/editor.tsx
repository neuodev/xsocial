import { Placeholder } from "@tiptap/extensions";
import { Markdown } from "@tiptap/markdown";
import { EditorContent, useEditor } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import { useEffect } from "react";

// A free, Notion-style editor for text kept as markdown, such as an idea: what is written shows
// as it will read (headings, lists, quotes, code, bold, links), and it is typed the way markdown
// is: "# " starts a heading, "- " a list, "> " a quote, "```" a code block, `**bold**` and
// `_italic_` as they close; pasted markdown comes in formatted. It reads and gives back markdown,
// so what is stored stays plain text any tool can read. Tiptap (ProseMirror) runs it.
//
//   Why we hire slowly            ← a heading, typed "# Why we hire slowly"
//   • one bad hire costs a year   ← a list, typed "- one bad hire…"
//
// `onChange` hears the markdown after each change. A new `value` from elsewhere (the app's
// refresh, Claude) replaces what shows, unless the editor is being typed in, so a save coming
// back never moves the caret.
export function MarkdownEditor({
	value,
	onChange,
	label,
	placeholder,
}: {
	value: string;
	onChange: (markdown: string) => void;
	// What it is, for screen readers: "The idea".
	label: string;
	placeholder?: string;
}) {
	const editor = useEditor({
		extensions: [StarterKit, Markdown, Placeholder.configure({ placeholder })],
		content: value,
		contentType: "markdown",
		editorProps: {
			attributes: { class: "markdown-editor", "aria-label": label, dir: "auto" },
		},
		onUpdate: ({ editor: changed }) => onChange(tidy(changed.getMarkdown())),
	});

	useEffect(() => {
		if (editor === null || editor.isFocused) return;
		if (tidy(editor.getMarkdown()) === value) return;
		editor.commands.setContent(value, { contentType: "markdown", emitUpdate: false });
	}, [editor, value]);

	return <EditorContent editor={editor} />;
}

// Markdown as the editor's writer gives it, made plain to keep: Tiptap writes a blank line
// kept on purpose (a second empty paragraph in a row) as the HTML entity `&nbsp;`, which would
// show as is wherever the text is read (a card, Claude). Such lines go, blank lines in a row
// become one, as markdown reads them anyway, and the end is trimmed.
//
// | markdown                          | tidy                      |
// | --------------------------------- | ------------------------- |
// | "Hi\n\n&nbsp;\n\nthere"           | "Hi\n\nthere"             |
// | "Hi\n\n\n\nthere\n\n"             | "Hi\n\nthere"             |
// | "a&nbsp;b"                        | "a&nbsp;b"                |
export function tidy(markdown: string): string {
	return markdown
		.split("\n")
		.filter((line) => !/^\s*(&nbsp;| )\s*$/.test(line))
		.join("\n")
		.replace(/\n{3,}/g, "\n\n")
		.trim();
}

import {
	type KeyboardEvent,
	type ReactNode,
	useEffect,
	useLayoutEffect,
	useRef,
	useState,
} from "react";

import { type Format, TextEditor } from "@/editor/field";

// Text edited where it shows, Linear-style: no edit button, no box, no resize grip. Click it and
// type; it grows with what is typed.

type GrowingProps = {
	value: string;
	onChange: (value: string) => void;
	// What it is, for screen readers: "The idea", "New idea in Drafting".
	label: string;
	placeholder?: string;
	// One line, which Enter ends (a name); otherwise Enter starts a new line and ⌘↵ / Ctrl+↵ ends.
	singleLine?: boolean;
	// ⌘↵ / Ctrl+↵, or Enter on one line: what was typed is done.
	onSubmit?: () => void;
	// Escape: what was typed is dropped. Without it, Escape goes on to what holds the field (a
	// popover, which closes).
	onCancel?: () => void;
	onFocus?: () => void;
	onBlur?: () => void;
	// Takes the caret as it appears, after its text: a field shown for typing at once (a tag being
	// renamed, a draft's text as its page or Write opens).
	focusOnMount?: boolean;
	// Its type, matched to what it stands in for: "text-body-md text-ink", "text-label-sm".
	className?: string;
};

// A text field drawn as the text itself: transparent, borderless, no grip, as tall as its lines.
//
//   Why we hire slowly          ← click, and the caret is here
//   - one bad hire costs a year
//
// Each line reads in its own direction, by its first letter (`unicode-bidi: plaintext`): an
// Arabic line under an English one sits on the right, its caret reaching its right edge. A
// textarea has one `dir` for all its lines, which `dir="auto"` set by the field's first letter
// alone, so an Arabic line in an English field was laid out left to right, its ends swapped.
// A line with no letter (an empty one) still takes the field's `dir="auto"`.
//
//   Why we hire slowly
//                  الخبرة أهم ← its own line, right to left
export function GrowingText({
	value,
	onChange,
	label,
	placeholder,
	singleLine = false,
	onSubmit,
	onCancel,
	onFocus,
	onBlur,
	focusOnMount = false,
	className = "text-body-md text-ink",
}: GrowingProps) {
	const field = useRef<HTMLTextAreaElement>(null);

	// Shown for typing at once, it takes the caret after its last character, to write on from
	// there: "Hiring is a team sport.|", never "|Hiring…".
	useEffect(() => {
		const element = field.current;
		if (!focusOnMount || element === null) return;
		element.focus();
		element.setSelectionRange(element.value.length, element.value.length);
	}, [focusOnMount]);

	// As tall as what it holds, measured again as its text changes (before it paints, so it never
	// shows a line short)…
	// biome-ignore lint/correctness/useExhaustiveDependencies: measured again when its text changes, which `grow` reads from the field itself.
	useLayoutEffect(() => {
		if (field.current !== null) grow(field.current);
	}, [value]);

	// …and as its width does (a column resized, the agent docked beside the screen), which wraps
	// its lines anew. Not after every render: a screen re-rendering for something else (the app
	// saying something changed) leaves its fields alone.
	useEffect(() => {
		const element = field.current;
		if (element === null) return;
		let width = element.offsetWidth;
		const resized = new ResizeObserver(() => {
			if (element.offsetWidth === width) return;
			width = element.offsetWidth;
			grow(element);
		});
		resized.observe(element);
		return () => resized.disconnect();
	}, []);

	function keys(event: KeyboardEvent<HTMLTextAreaElement>) {
		if (event.key === "Escape") {
			if (onCancel === undefined) return;
			event.preventDefault();
			onCancel();
			return;
		}
		if (event.key !== "Enter") return;
		if (singleLine || event.metaKey || event.ctrlKey) {
			event.preventDefault();
			onSubmit?.();
		}
	}

	return (
		<textarea
			ref={field}
			aria-label={label}
			dir="auto"
			rows={1}
			value={value}
			placeholder={placeholder}
			onChange={(event) => onChange(endless(event.currentTarget.value, singleLine))}
			onKeyDown={keys}
			onFocus={onFocus}
			onBlur={onBlur}
			className={`block w-full resize-none overflow-hidden bg-transparent p-0 outline-none [unicode-bidi:plaintext] placeholder:text-faint ${className}`}
		/>
	);
}

// Sizes a field to its content: shrunk to nothing, then grown to the height its lines need. Its
// parent holds its height meanwhile (`min-height`, put back after), so the page never gets
// shorter for that instant: a page scrolled near its end would have its scroll position pulled up
// to fit, and kept there once the field grew back, the screen jumping up under the user.
//
//   a page 3,000px tall, scrolled to 2,400px, a 300px field in it measured
//     unheld → for an instant 2,700px tall: the scroll pulled up; held → stays 3,000px: no jump
function grow(element: HTMLTextAreaElement) {
	const parent = element.parentElement;
	const held = parent?.style.minHeight ?? "";
	if (parent !== null) parent.style.minHeight = `${parent.offsetHeight}px`;
	element.style.height = "0px";
	element.style.height = `${element.scrollHeight}px`;
	if (parent !== null) parent.style.minHeight = held;
}

// What a one-line field keeps of what was typed or pasted: its line breaks become spaces.
//
// | text        | singleLine | kept        |
// | ----------- | ---------- | ----------- |
// | "New\nIdea" | yes        | "New Idea"  |
// | "New\nIdea" | no         | "New\nIdea" |
export function endless(text: string, singleLine: boolean): string {
	if (!singleLine) return text;
	return text.replace(/\r?\n/g, " ");
}

// Something already saved, edited where it shows: an idea's text, a group's name. It saves when
// it loses focus or on ⌘↵ (Enter for one line), if it changed; Escape puts back what was saved.
// It can't be emptied here: left blank, it puts back what was saved too. `save` says whether it
// worked, having told the user why not, and a failure puts back what was saved.
//
// What it shows: what is being typed, or, once saved, what was typed until the app's new value
// comes back (so it never flickers to the old text), then the app's. A new value from elsewhere
// (Claude, another member) shows at once, unless the field is being typed in.
//
// With a `format`, it is a rich field of that format (editor/field.tsx: a title's `line`, a
// comment's `markdown`), its caret drawn; without, a plain one (a tag's name, a column's).
export function Editable({
	value,
	save,
	label,
	placeholder,
	singleLine = false,
	format,
	focusOnMount = false,
	fit = false,
	onDone,
	className,
}: {
	value: string;
	save: (value: string) => Promise<boolean>;
	label: string;
	placeholder?: string;
	singleLine?: boolean;
	format?: Format;
	focusOnMount?: boolean;
	// As wide as its text (a lane's name, with its count right after it), rather than all the
	// room it is given; still no wider than that room.
	fit?: boolean;
	// Once it is left: saved, put back, or failed to save.
	onDone?: () => void;
	className?: string;
}) {
	// What was typed, shown in place of `value`; null to show `value`.
	const [draft, setDraft] = useState<string | null>(null);
	const [focused, setFocused] = useState(false);
	// The value last seen, to notice a new one while rendering.
	const [seen, setSeen] = useState(value);
	// Set by Escape, so the blur that follows drops the draft rather than saving it.
	const dropped = useRef(false);

	if (value !== seen) {
		setSeen(value);
		if (!focused) setDraft(null);
	}

	async function done() {
		setFocused(false);
		const text = (draft ?? value).trim();
		if (dropped.current || text === "" || text === value) {
			dropped.current = false;
			setDraft(null);
			onDone?.();
			return;
		}
		if (!(await save(text))) setDraft(null);
		onDone?.();
	}

	const cancel = () => {
		dropped.current = true;
		blurActive();
	};
	if (format !== undefined) {
		return (
			<TextEditor
				value={draft ?? value}
				onChange={setDraft}
				label={label}
				placeholder={placeholder}
				format={format}
				onSubmit={blurActive}
				onCancel={cancel}
				onFocus={() => setFocused(true)}
				onBlur={done}
				focusOnMount={focusOnMount}
				className={className}
			/>
		);
	}

	const field = (
		<GrowingText
			value={draft ?? value}
			onChange={setDraft}
			label={label}
			placeholder={placeholder}
			singleLine={singleLine}
			onSubmit={blurActive}
			onCancel={cancel}
			onFocus={() => setFocused(true)}
			onBlur={done}
			focusOnMount={focusOnMount}
			className={className}
		/>
	);
	if (!fit) return field;
	return (
		<Fitted text={draft ?? value} className={className}>
			{field}
		</Fitted>
	);
}

// A field as wide as `text`: a textarea takes a fixed width whatever it holds, so the text, laid
// out unseen in the same style in the same grid cell, gives the cell its width, which the field
// fills; as the text is typed longer, the cell grows with it, up to the room there is.
//
//   Ready 0            ← "Ready" sized, the count right after it
//   Drafting ideas 4
function Fitted({
	text,
	className,
	children,
}: {
	text: string;
	className: string | undefined;
	children: ReactNode;
}) {
	return (
		<span className="inline-grid min-w-0 max-w-full">
			<span
				aria-hidden="true"
				className={`invisible col-start-1 row-start-1 truncate whitespace-pre ${className}`}
			>
				{`${text} `}
			</span>
			<span className="col-start-1 row-start-1 min-w-0">{children}</span>
		</span>
	);
}

// Takes the focus off the field being typed in, which saves it (its blur).
function blurActive() {
	const active = document.activeElement;
	if (active instanceof HTMLElement) active.blur();
}

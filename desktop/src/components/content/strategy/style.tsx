import type { Emoji, Language, Links, Preference, Spelling, Style } from "@xsocial/common";
import {
	Add,
	Choice,
	Field,
	Item,
	NoneYet,
	RequiredText,
	Rows,
	Section,
	Text,
	Whole,
	Words,
} from "@/components/content/strategy/fields";
import { removed, replaced } from "@/components/content/strategy/form";

// The style (docs/strategy.md, §4.5): the words and the form of what is written, the part
// `check_text` checks. Every setting may be left unset: the org's holds where it set one, else
// the member's, else the task's default (a comment: 400 characters, no hashtags or links).
//
//   Words and form
//   Languages     ┌ ar · Modern Standard, with the Egyptian names of payroll items  × ┐
//   Say instead   ┌ customers · instead of (users)                                 × ┐
//   Never write   (game-changer ×) (delve ×) [Add a word…]
//   Emoji         (None) (Only if they do) [At most 2] (As fits)
//   …
export function StyleCard({
	style,
	onChange,
	help,
}: {
	style: Style;
	onChange: (style: Style) => void;
	help: string;
}) {
	return (
		<Section title="Words and form" help={help}>
			<Field name="Languages" help="Each by its code (en, ar, ar-eg), with how to write it.">
				<NoneYet items={style.languages} />
				<Rows
					items={style.languages}
					row={(each, at) => (
						<LanguageItem
							item={each}
							onChange={(changed) =>
								onChange({ ...style, languages: replaced(style.languages, at, changed) })
							}
							onRemove={() => onChange({ ...style, languages: removed(style.languages, at) })}
						/>
					)}
				/>
				<Add
					label="Add a language"
					room={style.languages.length < 5}
					onAdd={() =>
						onChange({ ...style, languages: [...style.languages, { code: "", notes: null }] })
					}
				/>
			</Field>
			<Field name="Say instead" help="A term to use, and those it replaces.">
				<NoneYet items={style.prefer} />
				<Rows
					items={style.prefer}
					row={(each, at) => (
						<PreferenceItem
							item={each}
							onChange={(changed) =>
								onChange({ ...style, prefer: replaced(style.prefer, at, changed) })
							}
							onRemove={() => onChange({ ...style, prefer: removed(style.prefer, at) })}
						/>
					)}
				/>
				<Add
					label="Add a term"
					room={style.prefer.length < 30}
					onAdd={() =>
						onChange({ ...style, prefer: [...style.prefer, { term: "", insteadOf: [] }] })
					}
				/>
			</Field>
			<Field name="Never write" help="Words and phrases, whatever their case.">
				<Words
					values={style.avoid}
					onChange={(avoid) => onChange({ ...style, avoid })}
					label="A word to never write"
					placeholder="Add a word…"
				/>
			</Field>
			<Field name="Emoji">
				<Choice
					label="Emoji"
					options={EMOJI_OPTIONS}
					value={style.emoji}
					onChange={(emoji) => onChange({ ...style, emoji })}
				/>
			</Field>
			<Field name="Hashtags" help="The most a post has; a comment never has any.">
				<Whole
					value={style.hashtags}
					onChange={(hashtags) => onChange({ ...style, hashtags })}
					label="The most hashtags a post has"
					unit="at most"
					min={0}
					max={30}
				/>
				<Words
					values={style.ownHashtags}
					onChange={(ownHashtags) => onChange({ ...style, ownHashtags })}
					label="One of your own hashtags, without the #"
					placeholder="Your own, without the #…"
				/>
			</Field>
			<Field name="Links" help="Where a post's link goes; a comment never has one.">
				<Choice
					label="Where a post's link goes"
					options={LINK_OPTIONS}
					value={style.links}
					onChange={(links) => onChange({ ...style, links })}
				/>
			</Field>
			<Field name="@-mentions">
				<Choice
					label="@-mentions"
					options={MENTION_OPTIONS}
					value={mentionText(style.mentions)}
					onChange={(chosen) => onChange({ ...style, mentions: mentionValue(chosen) })}
				/>
			</Field>
			<Field name="Length" help="The most characters, by what is written.">
				<div className="flex flex-wrap gap-6">
					<Whole
						value={style.length.comment}
						onChange={(comment) => onChange({ ...style, length: { ...style.length, comment } })}
						label="The most characters of a comment or reply"
						unit="characters a comment"
						min={1}
						max={1250}
					/>
					<Whole
						value={style.length.post}
						onChange={(post) => onChange({ ...style, length: { ...style.length, post } })}
						label="The most characters of a post"
						unit="characters a post"
						min={1}
						max={10000}
					/>
				</div>
			</Field>
			<Field name="English spelling">
				<Choice
					label="English spelling"
					options={SPELLING_OPTIONS}
					value={style.spelling}
					onChange={(spelling) => onChange({ ...style, spelling })}
				/>
			</Field>
			<Field name="Layout">
				<Text
					value={style.formatting}
					onChange={(formatting) => onChange({ ...style, formatting })}
					label="How texts are laid out"
					placeholder="Short paragraphs; lists for steps; no Unicode bold."
					lines="many"
				/>
			</Field>
		</Section>
	);
}

const EMOJI_OPTIONS: { value: Emoji; label: string }[] = [
	{ value: "never", label: "None" },
	{ value: "mirror", label: "Only if what it answers has some" },
	{ value: "sparing", label: "At most 2" },
	{ value: "free", label: "As fits" },
];

const LINK_OPTIONS: { value: Links; label: string }[] = [
	{ value: "in-post", label: "In the post" },
	{ value: "first-comment", label: "In the first comment" },
	{ value: "never", label: "Never" },
];

const MENTION_OPTIONS = [
	{ value: "yes", label: "Allowed" },
	{ value: "no", label: "Never" },
];

const SPELLING_OPTIONS: { value: Spelling; label: string }[] = [
	{ value: "us", label: "US (organize)" },
	{ value: "uk", label: "UK (organise)" },
];

// Whether mentions are allowed, as its chip's value: true → "yes"; unset → null.
function mentionText(mentions: boolean | null): string | null {
	if (mentions === null) return null;
	if (mentions) return "yes";
	return "no";
}

function mentionValue(chosen: string | null): boolean | null {
	if (chosen === null) return null;
	return chosen === "yes";
}

function LanguageItem({
	item,
	onChange,
	onRemove,
}: {
	item: Language;
	onChange: (item: Language) => void;
	onRemove: () => void;
}) {
	return (
		<Item label={`the language ${item.code}`} onRemove={onRemove}>
			<div className="grid grid-cols-[8rem_1fr] gap-2">
				<RequiredText
					value={item.code}
					onChange={(code) => onChange({ ...item, code })}
					label="Its code"
					placeholder="ar"
				/>
				<Text
					value={item.notes}
					onChange={(notes) => onChange({ ...item, notes })}
					label="How to write it"
					placeholder="Modern Standard, with the Egyptian names of payroll items"
				/>
			</div>
		</Item>
	);
}

function PreferenceItem({
	item,
	onChange,
	onRemove,
}: {
	item: Preference;
	onChange: (item: Preference) => void;
	onRemove: () => void;
}) {
	return (
		<Item label={`the term ${item.term}`} onRemove={onRemove}>
			<RequiredText
				value={item.term}
				onChange={(term) => onChange({ ...item, term })}
				label="The term to use"
				placeholder="customers"
			/>
			<Words
				values={item.insteadOf}
				onChange={(insteadOf) => onChange({ ...item, insteadOf })}
				label="A term it replaces"
				placeholder="Instead of…"
			/>
		</Item>
	);
}

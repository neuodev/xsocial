import { Avatar, Button, Notice, Skeleton } from "@xsocial/ui";
import { useState } from "react";

import { addable, tally, usePeople } from "@/panel/people";
import { Outdated, Unreachable } from "@/panel/views/standing";
import type { Person } from "@/search";

// The panel beside a page of LinkedIn's people search: everyone on the page, with those who are
// leads already marked, to add all at once or a few picked by hand.
export function Search({ tabId }: { tabId: number }) {
	const page = usePeople(tabId);
	const { app, people } = page;
	if (app.state === "failed") return <Unreachable error={app.error} retry={page.retry} />;
	if (app.state === "outdated") return <Outdated advice={app.advice} retry={page.retry} />;
	if (app.state === "loading" || people === null) return <Loading />;
	if (people.length === 0) return <NoPeople />;
	return (
		<Picker
			people={people}
			leads={app.leads}
			selected={page.selected}
			setSelected={page.setSelected}
			toggle={page.toggle}
			adding={page.adding}
			problem={page.problem}
			add={page.add}
		/>
	);
}

// Three rows in the shape of the list on its way: picture, name, headline.
function Loading() {
	return (
		<div className="flex flex-col gap-4 rounded-md border border-hairline bg-canvas-elevated p-4">
			<Skeleton className="h-4 w-40" label="Reading the search results" />
			<SkeletonRow />
			<SkeletonRow />
			<SkeletonRow />
		</div>
	);
}

function SkeletonRow() {
	return (
		<div className="flex items-center gap-3">
			<Skeleton className="size-9 rounded-full" />
			<div className="flex flex-1 flex-col gap-2">
				<Skeleton className="h-4 w-32" />
				<Skeleton className="h-3 w-48" />
			</div>
		</div>
	);
}

// A search with no people in it, or one LinkedIn has not drawn yet: the panel keeps reading the
// page, so they appear here once it shows them.
function NoPeople() {
	return (
		<Notice tone="info" title="No people on this page yet">
			The people in your search results show up here as LinkedIn lists them, ready to add as leads.
		</Notice>
	);
}

type PickerProps = {
	people: Person[];
	leads: ReadonlySet<string>;
	selected: ReadonlySet<string>;
	setSelected: (selected: ReadonlySet<string>) => void;
	toggle: (profile: string) => void;
	adding: boolean;
	problem: string | null;
	add: (profiles: string[]) => void;
};

function Picker({
	people,
	leads,
	selected,
	setSelected,
	toggle,
	adding,
	problem,
	add,
}: PickerProps) {
	// Only people still to add count as picked: one picked and then added elsewhere is not.
	const open = addable(people, leads).map((person) => person.profile);
	const picked = open.filter((profile) => selected.has(profile));
	return (
		<div className="flex flex-col gap-3">
			<SelectAll
				people={people.length}
				open={open.length}
				all={open.length > 0 && picked.length === open.length}
				onChange={(all) => setSelected(new Set(all ? open : []))}
			/>
			<ul className="divide-y divide-hairline rounded-md border border-hairline bg-canvas-elevated">
				{people.map((person) => (
					<Row
						key={person.profile}
						person={person}
						lead={leads.has(person.profile)}
						picked={selected.has(person.profile)}
						toggle={toggle}
					/>
				))}
			</ul>
			<Problem problem={problem} />
			<Actions picked={picked} open={open} adding={adding} add={add} />
		</div>
	);
}

// The box that picks everyone not yet a lead, or nobody, beside how the page stands:
//   "10 people · 3 already leads"
function SelectAll({
	people,
	open,
	all,
	onChange,
}: {
	people: number;
	open: number;
	all: boolean;
	onChange: (all: boolean) => void;
}) {
	return (
		<div className="flex items-center justify-between gap-3 px-3">
			<label className="flex cursor-pointer items-center gap-3 text-label-sm text-ink">
				<input
					type="checkbox"
					checked={all}
					disabled={open === 0}
					onChange={(event) => onChange(event.target.checked)}
					className="size-4 accent-primary"
				/>
				Select all
			</label>
			<p className="text-body-sm text-mute">{tally(people, people - open)}</p>
		</div>
	);
}

type RowProps = {
	person: Person;
	lead: boolean;
	picked: boolean;
	toggle: (profile: string) => void;
};

// One person, picked by clicking anywhere on the row. A lead's box stays ticked and cannot be
// cleared: there is nothing to add.
function Row({ person, lead, picked, toggle }: RowProps) {
	const label = person.name ?? person.profile;
	return (
		<li>
			<label className="flex cursor-pointer items-start gap-3 p-3 has-disabled:cursor-default">
				<input
					type="checkbox"
					checked={lead || picked}
					disabled={lead}
					onChange={() => toggle(person.profile)}
					className="mt-2.5 size-4 shrink-0 accent-primary"
				/>
				<Avatar label={label} url={person.picture} size="md" />
				<div className="min-w-0 flex-1">
					<p dir="auto" className="truncate text-label-sm text-ink">
						{label}
					</p>
					<Detail text={person.headline} className="line-clamp-2 text-body-sm text-body" />
					<Detail text={person.location} className="truncate text-body-sm text-mute" />
					<LeadNote lead={lead} />
				</div>
			</label>
		</li>
	);
}

function Detail({ text, className }: { text: string | null; className: string }) {
	if (text === null) return null;
	return (
		<p dir="auto" className={className}>
			{text}
		</p>
	);
}

function LeadNote({ lead }: { lead: boolean }) {
	if (!lead) return null;
	return <p className="mt-1 text-body-sm text-mute">Already one of your leads</p>;
}

function Problem({ problem }: { problem: string | null }) {
	if (problem === null) return null;
	return (
		<Notice tone="warning" title="Some people were not added">
			{problem}
		</Notice>
	);
}

// The two ways to add, kept in view at the bottom of the panel while the list scrolls: the
// people picked, or everyone on the page who is not a lead yet.
function Actions({
	picked,
	open,
	adding,
	add,
}: {
	picked: string[];
	open: string[];
	adding: boolean;
	add: (profiles: string[]) => void;
}) {
	// Which button was pressed, so only it reads "Adding…" while both wait.
	const [pressed, setPressed] = useState<"picked" | "all" | null>(null);
	const press = (button: "picked" | "all", profiles: string[]) => {
		setPressed(button);
		add(profiles);
	};
	return (
		<div className="sticky bottom-0 -mx-4 flex gap-2 border-t border-hairline bg-canvas px-4 py-3">
			<Button
				variant="primary"
				disabled={adding || picked.length === 0}
				onClick={() => press("picked", picked)}
			>
				<Count
					adding={adding && pressed === "picked"}
					verb="Add"
					count={picked.length}
					none="Add selected"
				/>
			</Button>
			<Button
				variant="ghost"
				disabled={adding || open.length === 0}
				onClick={() => press("all", open)}
			>
				<Count
					adding={adding && pressed === "all"}
					verb="Add all"
					count={open.length}
					none="Add all"
				/>
			</Button>
		</div>
	);
}

// A button's label with how many it adds, `none` when there is nobody to add (the button is
// then disabled), and "Adding…" while it works:
//
//   verb "Add", count 3                       → "Add 3"
//   verb "Add", count 0, none "Add selected"  → "Add selected"
//   adding                                    → "Adding…"
function Count({
	adding,
	verb,
	count,
	none,
}: {
	adding: boolean;
	verb: string;
	count: number;
	none: string;
}) {
	if (adding) return "Adding…";
	if (count === 0) return none;
	return `${verb} ${count}`;
}

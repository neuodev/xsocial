import { Avatar, Button, IconButton, Notice, Skeleton } from "@xsocial/ui";
import { Archive, ArchiveRestore, Trash2 } from "lucide-react";

import type { Lead, Seen, Versions } from "@/desktop";
import { seenOn } from "@/header";
import { nameFromTitle, profileUrl } from "@/linkedin";
import { Employers } from "@/panel/employers";
import { type Lookup, useLookup } from "@/panel/lookup";
import type { Tab } from "@/panel/tab";
import { updateAdvice } from "@/versions";

/** Writes a day as the card says it: "Oct 11, 2026" in English. */
const dayFormat = new Intl.DateTimeFormat(undefined, { dateStyle: "medium" });

/**
 * Where the tab's profile stands with the app, or a hint when the tab is not on a profile. Adding
 * it sends what the profile's header shows (header.ts), read at that moment.
 */
export function Profile({ tab }: { tab: Tab }) {
	const profile = profileUrl(tab.url);
	const tabId = tab.id;
	if (!profile || tabId === undefined) return <NotAProfile />;

	/** Reads what the profile's header shows, once it is added. */
	const see = () => seenOn(tabId, profile, tab.title);

	/** Keyed by profile, so moving to another profile starts from a fresh lookup. */
	return <Standing key={profile} profile={profile} name={nameFromTitle(tab.title)} see={see} />;
}

/** The hint in place of the card, when the tab is on no profile. */
function NotAProfile() {
	return (
		<Notice tone="info" title="Open a LinkedIn profile, a company or an Apollo person">
			Xsocial shows here whether the person is one of your leads, and adds them in a click; on a
			company's page, whether you follow it, and its leads. On a LinkedIn people search, it lists
			everyone on the page to add at once.
		</Notice>
	);
}

/** A profile to show where it stands, and how to read its page. */
type StandingProps = {
	/** The profile's link: "https://www.linkedin.com/in/jane-doe". */
	profile: string;
	/** The person's name as the tab's title gives it, if it does. */
	name: string | null;
	/** What to send when the profile is added: it and what its page shows about the person. */
	see: () => Promise<Seen>;
};

/**
 * Where one LinkedIn profile stands with the app, whichever page it was found on (a LinkedIn
 * profile, an Apollo person).
 */
export function Standing({ profile, name, see }: StandingProps) {
	const looked = useLookup(profile, see);
	return (
		<Card
			lookup={looked.lookup}
			profile={profile}
			name={name}
			add={looked.add}
			shelve={looked.shelve}
			remove={looked.remove}
			retry={looked.retry}
		/>
	);
}

/** The profile, where it stands, and what the card's buttons do. */
type CardProps = Omit<StandingProps, "see"> & {
	/** Where the profile stands with the app. */
	lookup: Lookup;
	/** Adds the profile as a lead. */
	add: () => void;
	/** Archives the lead (unarchives it, once archived), the card turning at once. */
	shelve: (lead: Lead) => void;
	/** Takes the lead off the list, "Add to leads" showing at once. */
	remove: (lead: Lead) => void;
	/** Asks the app again, after it could not be reached or the extension was updated. */
	retry: () => void;
};

/**
 * The card for where the profile stands (lookup.ts, `Lookup`); for a lead, the companies they
 * work at under it (employers.tsx).
 */
function Card({ lookup, profile, name, add, shelve, remove, retry }: CardProps) {
	if (lookup.state === "loading") return <Loading />;
	if (lookup.state === "failed") return <Unreachable error={lookup.error} retry={retry} />;
	if (lookup.state === "outdated") return <Outdated versions={lookup.versions} retry={retry} />;
	if (lookup.state === "found") {
		return (
			<div className="flex flex-col gap-4">
				<LeadCard
					lead={lookup.lead}
					name={name}
					shelve={() => shelve(lookup.lead)}
					remove={() => remove(lookup.lead)}
				/>
				<Employers key={lookup.lead.id} lead={lookup.lead} />
			</div>
		);
	}
	if (lookup.state === "adding") return <Adding seen={lookup.seen} name={name} />;
	return <Prospect profile={profile} name={name} add={add} />;
}

/** The card's shape while the app answers: picture, name, one line, button. */
function Loading() {
	return (
		<div className="rounded-md border border-hairline bg-canvas-elevated p-4">
			<div className="flex items-center gap-3">
				<Skeleton className="size-12 rounded-full" label="Looking up this profile" />
				<div className="flex flex-1 flex-col gap-2">
					<Skeleton className="h-5 w-32" />
					<Skeleton className="h-4 w-24" />
				</div>
			</div>
		</div>
	);
}

/** The app could not be reached, or refused: why, and "Try again". */
export function Unreachable({ error, retry }: { error: string; retry: () => void }) {
	return (
		<div className="flex flex-col gap-3">
			<Notice tone="warning" title="Can't reach the Xsocial app">
				{error}
			</Notice>
			<Button variant="ghost" onClick={retry} className="self-start">
				Try again
			</Button>
		</div>
	);
}

/**
 * This extension is not the version the app works with, so the panel asks nothing more of the
 * app until it is replaced; "Check again" asks after the user has reloaded it.
 */
export function Outdated({ versions, retry }: { versions: Versions; retry: () => void }) {
	return (
		<div className="flex flex-col gap-3">
			<Notice tone="warning" title="Update the Xsocial extension">
				{updateAdvice(versions)}
			</Notice>
			<Button variant="ghost" onClick={retry} className="self-start">
				Check again
			</Button>
		</div>
	);
}

/**
 * The person, as the panel can name them: the lead's name from the app, else the tab title's,
 * else the profile's address.
 */
function Person({
	label,
	picture,
	headline,
	caption,
}: {
	/** Their name, or the profile's address: "Jane Doe". */
	label: string;
	/** Their picture's link, if known; else their initials. */
	picture: string | null;
	/** What they do, one line: "CTO at Acme". */
	headline: string | null;
	/** Where they stand, under it: "One of your leads now". */
	caption: string;
}) {
	return (
		<div className="flex items-center gap-3">
			<Avatar label={label} url={picture} size="lg" />
			<div className="min-w-0">
				<p className="truncate text-label-sm text-ink">{label}</p>
				<Headline headline={headline} />
				<p className="text-body-sm text-mute">{caption}</p>
			</div>
		</div>
	);
}

/** What they do, one line, as the page they were added from showed it. */
function Headline({ headline }: { headline: string | null }) {
	if (headline === null) return null;
	return (
		<p dir="auto" className="truncate text-body-sm text-body">
			{headline}
		</p>
	);
}

/** A lead, and how to put it aside. */
type LeadCardProps = {
	/** The lead, as the app has it. */
	lead: Lead;
	/** The person's name as the tab's title gives it, if the app has none. */
	name: string | null;
	/** Archives the lead, or unarchives it once archived. */
	shelve: () => void;
	/** Takes the lead off the list. */
	remove: () => void;
};

/**
 * A lead, as the panel shows it beside their profile: on the list, with Archive and Remove icons
 * at the card's corner; or archived, saying so, with Unarchive as the card's one labelled button
 * and Remove at its corner. Each turns the card at once (lookup.ts, `shelve`, `remove`).
 *
 *   (JD) Jane Doe                                 [🗄][🗑]
 *        CTO at Acme
 *        One of your leads since Oct 11, 2026
 *
 *   (JD) Jane Doe                                       [🗑]
 *        Archived Oct 20, 2026: left out of runs and your review
 *   [⟲ Unarchive]
 */
function LeadCard({ lead, name, shelve, remove }: LeadCardProps) {
	const label = lead.name ?? name ?? lead.linkedinUrl;
	if (lead.archivedAt !== null) {
		return (
			<div className="flex flex-col gap-4 rounded-md border border-hairline bg-canvas-elevated p-4">
				<div className="flex items-start gap-2">
					<div className="min-w-0 flex-1">
						<Person
							label={label}
							picture={lead.pictureUrl}
							headline={lead.headline}
							caption={`Archived ${dayFormat.format(lead.archivedAt)}: left out of runs and your review`}
						/>
					</div>
					<Remove remove={remove} />
				</div>
				<Button
					variant="primary"
					onClick={shelve}
					icon={<ArchiveRestore aria-hidden="true" className="size-4" />}
					className="self-start"
				>
					Unarchive
				</Button>
			</div>
		);
	}
	return (
		<div className="flex items-start gap-2 rounded-md border border-hairline bg-canvas-elevated p-4">
			<div className="min-w-0 flex-1">
				<Person
					label={label}
					picture={lead.pictureUrl}
					headline={lead.headline}
					caption={`One of your leads since ${dayFormat.format(lead.createdAt)}`}
				/>
			</div>
			<IconButton
				label="Archive this lead"
				hint="Leaves them out of every run and their posts out of To review, until you unarchive them."
				icon={<Archive aria-hidden="true" className="size-4" />}
				tone="outline"
				onClick={shelve}
			/>
			<Remove remove={remove} />
		</div>
	);
}

/** The card's Remove: stops monitoring the lead, their history kept for when they come back. */
function Remove({ remove }: { remove: () => void }) {
	return (
		<IconButton
			label="Remove this lead"
			hint="Stops monitoring them; their history is kept for when you add them again."
			icon={<Trash2 aria-hidden="true" className="size-4" />}
			tone="outline"
			onClick={remove}
		/>
	);
}

/**
 * The profile just added, as a lead at once, as its page showed them, while the app adds it; its
 * Archive comes once the app has it.
 *
 *   (JD) Jane Doe
 *        CTO at Acme
 *        One of your leads now
 */
function Adding({ seen, name }: { seen: Seen; name: string | null }) {
	return (
		<div className="rounded-md border border-hairline bg-canvas-elevated p-4">
			<Person
				label={seen.name ?? name ?? seen.profile}
				picture={seen.pictureUrl}
				headline={seen.headline}
				caption="One of your leads now"
			/>
		</div>
	);
}

/** A profile not on the list, and how to add it. */
type ProspectProps = {
	/** The profile's link: "https://www.linkedin.com/in/jane-doe". */
	profile: string;
	/** The person's name as the tab's title gives it, if it does. */
	name: string | null;
	/** Adds the profile as a lead. */
	add: () => void;
};

/**
 * A profile not yet a lead, with "Add to leads":
 *
 *   (JD) Jane Doe
 *        Not one of your leads yet
 *   [Add to leads]
 */
function Prospect({ profile, name, add }: ProspectProps) {
	return (
		<div className="flex flex-col gap-4 rounded-md border border-hairline bg-canvas-elevated p-4">
			<Person
				label={name ?? profile}
				picture={null}
				headline={null}
				caption="Not one of your leads yet"
			/>
			<Button variant="primary" onClick={add} className="self-start">
				Add to leads
			</Button>
		</div>
	);
}

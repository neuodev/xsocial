import { Avatar, Button, Notice, Skeleton } from "@xsocial/ui";

import type { Lead, Versions } from "@/desktop";
import { nameFromTitle, profileUrl } from "@/linkedin";
import { type Lookup, useLookup } from "@/panel/lookup";
import type { Tab } from "@/panel/tab";
import { updateAdvice } from "@/versions";

const added = new Intl.DateTimeFormat(undefined, { dateStyle: "medium" });

// Where the tab's profile stands with the app, or a hint when the tab is not on a profile.
export function Profile({ tab }: { tab: Tab }) {
	const profile = profileUrl(tab.url);
	if (!profile) return <NotAProfile />;
	// Keyed by profile, so moving to another profile starts from a fresh lookup.
	return <Standing key={profile} profile={profile} name={nameFromTitle(tab.title)} />;
}

function NotAProfile() {
	return (
		<Notice tone="info" title="Open a LinkedIn profile or an Apollo person">
			Xsocial shows here whether the person is one of your leads, and adds them in a click. On a
			LinkedIn people search, it lists everyone on the page to add at once.
		</Notice>
	);
}

type StandingProps = { profile: string; name: string | null };

// Where one LinkedIn profile stands with the app, whichever page it was found on (a LinkedIn
// profile, an Apollo person).
export function Standing({ profile, name }: StandingProps) {
	const { lookup, add, retry } = useLookup(profile);
	return <Card lookup={lookup} profile={profile} name={name} add={add} retry={retry} />;
}

type CardProps = StandingProps & { lookup: Lookup; add: () => void; retry: () => void };

function Card({ lookup, profile, name, add, retry }: CardProps) {
	if (lookup.state === "loading") return <Loading />;
	if (lookup.state === "failed") return <Unreachable error={lookup.error} retry={retry} />;
	if (lookup.state === "outdated") return <Outdated versions={lookup.versions} retry={retry} />;
	if (lookup.state === "found") return <LeadCard lead={lookup.lead} name={name} />;
	return <Prospect profile={profile} name={name} adding={lookup.state === "adding"} add={add} />;
}

// The card's shape while the app answers: picture, name, one line, button.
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

// This extension is not the version the app works with, so the panel asks nothing more of the
// app until it is replaced; "Check again" asks after the user has reloaded it.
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

// The person, as the panel can name them: the lead's name from the app, else the tab title's,
// else the profile's address.
function Person({
	label,
	picture,
	caption,
}: {
	label: string;
	picture: string | null;
	caption: string;
}) {
	return (
		<div className="flex items-center gap-3">
			<Avatar label={label} url={picture} size="lg" />
			<div className="min-w-0">
				<p className="truncate text-label-sm text-ink">{label}</p>
				<p className="text-body-sm text-mute">{caption}</p>
			</div>
		</div>
	);
}

function LeadCard({ lead, name }: { lead: Lead; name: string | null }) {
	const label = lead.name ?? name ?? lead.linkedinUrl;
	return (
		<div className="rounded-md border border-hairline bg-canvas-elevated p-4">
			<Person
				label={label}
				picture={lead.pictureUrl}
				caption={`One of your leads since ${added.format(lead.createdAt)}`}
			/>
		</div>
	);
}

type ProspectProps = { profile: string; name: string | null; adding: boolean; add: () => void };

function Prospect({ profile, name, adding, add }: ProspectProps) {
	return (
		<div className="flex flex-col gap-4 rounded-md border border-hairline bg-canvas-elevated p-4">
			<Person label={name ?? profile} picture={null} caption="Not one of your leads yet" />
			<Button variant="primary" onClick={add} disabled={adding} className="self-start">
				<AddLabel adding={adding} />
			</Button>
		</div>
	);
}

function AddLabel({ adding }: { adding: boolean }) {
	if (adding) return "Adding…";
	return "Add to leads";
}

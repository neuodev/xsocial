import { Notice, Skeleton } from "@xsocial/ui";
import { useEffect, useState } from "react";

import { type ApolloPerson, person, read } from "@/apollo";
import { Standing } from "@/panel/views/standing";

// The panel beside an Apollo person page: the LinkedIn profile Apollo links to, read from the
// page, then where that profile stands with the app, as beside the profile on LinkedIn.
//
// | page       | meaning                                                 | panel shows                |
// | ---------- | ------------------------------------------------------- | -------------------------- |
// | `reading`  | Apollo has not drawn the person yet                     | a skeleton of the card     |
// | `found`    | the person and their LinkedIn profile                   | the profile's standing     |
// | `missing`  | still no LinkedIn profile after a while                 | why there is nothing to add |
type Reading =
	| { state: "reading" }
	| { state: "found"; person: ApolloPerson }
	| { state: "missing" };

// The page is read again this often until the person is found: Apollo draws them a moment
// after the address changes.
const REREAD_MS = 1000;
// After this many reads without a LinkedIn profile, the panel says so, but keeps reading in
// case Apollo is only slow.
const PATIENCE = 8;

// The person on the Apollo page in tab `tabId`. The caller keys it by the page's address, so
// moving to another person starts reading afresh.
function useApolloPerson(tabId: number): Reading {
	const [reading, setReading] = useState<Reading>({ state: "reading" });

	useEffect(() => {
		let current = true;
		let reads = 0;
		let timer: ReturnType<typeof setTimeout> | undefined;
		const attempt = async () => {
			const page = await read(tabId);
			if (!current) return;
			reads++;
			const shown = page ? person(page) : null;
			if (shown) return setReading({ state: "found", person: shown });
			if (reads >= PATIENCE) setReading({ state: "missing" });
			timer = setTimeout(attempt, REREAD_MS);
		};
		void attempt();
		return () => {
			current = false;
			clearTimeout(timer);
		};
	}, [tabId]);

	return reading;
}

export function Apollo({ tabId }: { tabId: number }) {
	const reading = useApolloPerson(tabId);
	if (reading.state === "reading") return <Loading />;
	if (reading.state === "missing") return <NoLinkedIn />;
	const person = reading.person;
	// Adding sends what the header showed: name, title at company, location.
	const see = async () => ({ ...person, pictureUrl: null });
	return <Standing key={person.profile} profile={person.profile} name={person.name} see={see} />;
}

// The card's shape while Apollo draws the person: picture, name, one line.
function Loading() {
	return (
		<div className="rounded-md border border-hairline bg-canvas-elevated p-4">
			<div className="flex items-center gap-3">
				<Skeleton className="size-12 rounded-full" label="Reading this Apollo page" />
				<div className="flex flex-1 flex-col gap-2">
					<Skeleton className="h-5 w-32" />
					<Skeleton className="h-4 w-24" />
				</div>
			</div>
		</div>
	);
}

function NoLinkedIn() {
	return (
		<Notice tone="info" title="No LinkedIn profile on this page">
			Xsocial follows leads on LinkedIn, so it adds people Apollo links to a LinkedIn profile. This
			person has none in Apollo yet.
		</Notice>
	);
}

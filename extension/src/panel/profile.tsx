import { Notice } from "@xsocial/ui";

import { seenOn } from "@/header";
import { nameFromTitle, profileUrl } from "@/linkedin";
import type { Tab } from "@/panel/tab";
import { Standing } from "@/panel/views/standing";

/**
 * Where the tab's profile stands with the app (views/standing.tsx's `Standing`), or a hint when the
 * tab is not on a profile. Adding it sends what the profile's header shows (header.ts), read at
 * that moment.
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

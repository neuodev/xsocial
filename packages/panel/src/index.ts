// The side panel's views, shared by the extension's side panel and the panel beside the desktop
// window's in-app browser: To review's cards, and where the page's LinkedIn profile or company
// stands. Each asks the app through the host its app gives it (host.ts).
export { companyUrl, isLinkedIn, nameFromTitle, profileUrl } from "@/address";
export { CompanyView } from "@/company";
export {
	type Blocked,
	type PanelClient,
	type PanelHost,
	PanelHostContext,
	usePanelHost,
} from "@/host";
export {
	Answered,
	BESIDE_THE_PANEL,
	ChoiceItem,
	Engaged,
	Lead,
	Open,
	TO_POST,
} from "@/review/card";
export { Review } from "@/review/list";
export { useWaiting } from "@/review/load";
export { Outdated, Standing, Unreachable } from "@/standing";

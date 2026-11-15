import type {
	ActivityCard,
	CardPage,
	Company,
	CompanyId,
	CompanyLeads,
	Engage,
	Followed,
	Importance,
	Lead,
	LeadId,
	Seen,
	ToReview,
} from "@xsocial/common";
import { createContext, useContext } from "react";

/**
 * What the panel asks the app, each answer the very JSON the window and MCP give alike: the
 * extension asks it over MCP (extension/src/desktop.ts), the window through its own commands
 * (desktop/src/components/browser/panel.ts).
 */
export type PanelClient = {
	/** The lead of a profile, on the list or archived (its `archivedAt` set); null for neither. */
	findLead: (profile: string) => Promise<Lead | null>;
	/** Adds a profile as a lead, with what its page shows about the person. */
	addLead: (person: Seen) => Promise<Lead>;
	/** Archives a lead: out of runs and the review until unarchived; whether it was on the list. */
	archiveLead: (leadId: string) => Promise<boolean>;
	/** Puts an archived lead back on the list; whether it was archived. */
	unarchiveLead: (leadId: string) => Promise<boolean>;
	/** Stops monitoring a lead, its history kept for when they are added again; whether there was one. */
	removeLead: (leadId: LeadId) => Promise<boolean>;
	/** The company the org follows at a company page (any of its pages); null for none. */
	findCompany: (page: string) => Promise<Company | null>;
	/** Follows the company of a page; one followed already comes back as it is (`added` false). */
	followCompany: (page: string) => Promise<Followed>;
	/** The companies followed holding every word of `search` ("" for all), a page of them. */
	companies: (search: string) => Promise<Company[]>;
	/** A page of a company's leads, from the lead `cursor` on (null for the first). */
	companyLeads: (companyId: CompanyId, cursor: LeadId | null) => Promise<CompanyLeads>;
	/** Links leads to a company; how many were linked anew. */
	linkLeads: (companyId: CompanyId, leads: LeadId[]) => Promise<number>;
	/** Unlinks leads from a company; how many were linked. */
	unlinkLeads: (companyId: CompanyId, leads: LeadId[]) => Promise<number>;
	/** The companies a lead works at. */
	leadCompanies: (leadId: LeadId) => Promise<Company[]>;
	/**
	 * A page of the activities waiting for review, the most important first, then newest: of one
	 * level (null for all), from the activity `cursor` on (null for the first page).
	 */
	review: (importance: Importance | null, cursor: string | null) => Promise<CardPage>;
	/** How many activities wait for review, in all and at each level. */
	countToReview: () => Promise<ToReview>;
	/** A page of the activities snoozed out of the review until later. */
	snoozed: (cursor: string | null) => Promise<CardPage>;
	/** Snoozes an activity until tomorrow, when it is back on its own. */
	snoozeActivity: (activityId: string) => Promise<ActivityCard>;
	/** Wakes a snoozed activity: back in the review now. */
	wakeActivity: (activityId: string) => Promise<ActivityCard>;
	/** Settles an activity, taking it off the review. */
	settleActivity: (activityId: string) => Promise<ActivityCard>;
	/**
	 * Schedules what the user composed for an activity in the paced queue, or sends it at once
	 * (`now`); refused, saying why, while scheduling is off or for nothing to send.
	 */
	scheduleEngagement: (request: {
		activityId: string;
		engage: Engage;
		now: boolean;
	}) => Promise<ActivityCard>;
	/** A page of the activities archived out of the review. */
	archived: (cursor: string | null) => Promise<CardPage>;
	/** Archives an activity out of the review, until unarchived or deleted. */
	archiveActivity: (activityId: string) => Promise<ActivityCard>;
	/** Unarchives an activity: back in the review now. */
	unarchiveActivity: (activityId: string) => Promise<ActivityCard>;
	/** Deletes an activity for good. */
	deleteActivity: (activityId: string) => Promise<ActivityCard>;
};

/**
 * Why the panel cannot ask the app anything: it could not be reached, or (the extension only) it
 * does not work with this copy's version, `advice` saying how to update.
 */
export type Blocked = { state: "failed"; error: string } | { state: "outdated"; advice: string };

/**
 * What hosts the panel gives it, the one thing that differs between the extension's side panel
 * and the panel beside the desktop window's browser:
 *
 * | part        | extension                                  | window                                  |
 * | ----------- | ------------------------------------------ | --------------------------------------- |
 * | `client`    | MCP over native messaging, reconnecting    | the window's commands                   |
 * | `blocked`   | the app unreachable, or another version    | never: the window is the app            |
 * | `open`      | the address in the tab beside the panel    | the address in the in-app browser       |
 * | `onChanged` | every 30 s, and each engagement it records | the app's `monitor-changed`             |
 * | `onLeadAdded` | the service worker's auto-add            | the app's `monitor-changed`             |
 */
export type PanelHost = {
	/** The app's client, asked anew on each call (the extension's reconnects after the app quit). */
	client: () => PanelClient;
	/** What stops the panel from asking the app, or null when nothing does. */
	blocked: () => Promise<Blocked | null>;
	/** Opens `url` beside the panel, which stays open on it: a post, a lead's profile. */
	open: (url: string) => void;
	/** Calls `listener` each time what the panel shows may have changed; answers how to stop. */
	onChanged: (listener: () => void) => () => void;
	/** Calls `listener` with a profile each time it is added as a lead elsewhere; answers how to stop. */
	onLeadAdded: (listener: (profile: string) => void) => () => void;
};

/** The host the panel's views ask, given once round the panel by its app. */
export const PanelHostContext = createContext<PanelHost | null>(null);

/** The panel's host; refused outside a `PanelHostContext.Provider`, a mistake of the app's. */
export function usePanelHost(): PanelHost {
	const host = useContext(PanelHostContext);
	if (host === null) throw new Error("The panel's views need a PanelHostContext.Provider.");
	return host;
}

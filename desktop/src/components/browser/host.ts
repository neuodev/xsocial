import { ActivityIdSchema, type Lead, LeadIdSchema } from "@xsocial/common";
import type { PanelClient, PanelHost } from "@xsocial/panel";

import { api, toastFailure } from "@/api";
import { LEAD_TOPICS } from "@/changes";
import { onChanged } from "@/hooks/pages";

/**
 * The panel's calls (@xsocial/panel's `PanelClient`) as the window's commands answer them: the
 * same JSON MCP gives the extension, each id parsed where it enters as the window's commands
 * take it.
 */
const WINDOW_CLIENT: PanelClient = {
	findLead: api.findLead,
	addLead: addOneLead,
	archiveLead: async (leadId) => {
		const archived = await api.archiveLeads([LeadIdSchema.parse(leadId)]);
		return archived > 0;
	},
	unarchiveLead: async (leadId) => {
		const unarchived = await api.unarchiveLeads([LeadIdSchema.parse(leadId)]);
		return unarchived > 0;
	},
	removeLead: api.removeLead,
	findCompany: api.findCompany,
	followCompany: (page) => api.followCompany({ page, name: null, logoUrl: null }),
	companies: async (search) => {
		const page = await api.companies({ search }, null);
		return page.items;
	},
	companyLeads: async (companyId, cursor) => {
		const page = await api.companyLeads(companyId, cursor);
		return { leads: page.items, total: page.total, next: page.next };
	},
	linkLeads: (companyId, leads) => api.linkLeads({ id: companyId, leads }),
	unlinkLeads: (companyId, leads) => api.unlinkLeads({ id: companyId, leads }),
	leadCompanies: api.leadCompanies,
	review: api.review,
	countToReview: api.countToReview,
	snoozed: api.snoozed,
	archived: api.archived,
	snoozeActivity: (activityId) => api.snoozeActivity(ActivityIdSchema.parse(activityId)),
	wakeActivity: (activityId) => api.wakeActivity(ActivityIdSchema.parse(activityId)),
	settleActivity: (activityId) => api.settleActivity(ActivityIdSchema.parse(activityId)),
	archiveActivity: (activityId) => api.archiveActivity(ActivityIdSchema.parse(activityId)),
	unarchiveActivity: (activityId) => api.unarchiveActivity(ActivityIdSchema.parse(activityId)),
	deleteActivity: (activityId) => api.deleteActivity(ActivityIdSchema.parse(activityId)),
	scheduleEngagement: (request) =>
		api.scheduleEngagement({ ...request, activityId: ActivityIdSchema.parse(request.activityId) }),
};

/**
 * Adds the profile open as a lead, with what its page showed; refused when the app didn't take
 * it for a profile (it answers no lead).
 */
async function addOneLead(person: Parameters<PanelClient["addLead"]>[0]): Promise<Lead> {
	const added = await api.addSeenLeads([person]);
	const lead = added.leads.at(0);
	if (lead === undefined) throw new Error(NOT_A_PROFILE);
	return lead;
}

/** Why adding the page open answered no lead: the app took it for no LinkedIn profile. */
const NOT_A_PROFILE = "The Xsocial app did not recognise this page as a profile.";

/**
 * The host of the panel beside the in-app browser (@xsocial/panel's `PanelHost`): the window's
 * commands; never blocked, the window being the app; a post or profile opened in the browser
 * itself; what the panel shows (the review, its counts, the lead open: the leads' side) read
 * again on the app's `monitor-changed` about it. The app names no
 * profile when a lead is added elsewhere (by the agent, the extension), so the profile open
 * shows it once opened again; the panel's own "Add to leads" shows at once.
 */
export const WINDOW_HOST: PanelHost = {
	client: () => WINDOW_CLIENT,
	blocked: async () => null,
	open: (url) => void toastFailure(api.navigateBrowser(url)),
	onChanged: (listener) => onChanged(listener, LEAD_TOPICS),
	onLeadAdded: () => () => undefined,
};

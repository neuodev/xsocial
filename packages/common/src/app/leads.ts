import { z } from "zod";

import { StageSchema } from "@/app/stages";
import { LeadIdSchema, SubjectTagIdSchema, UserIdSchema } from "@/ids";

/**
 * What the app knows about a lead (`Lead` in desktop/src-tauri/src/models/leads.rs), as the window
 * and the extension's panel read it alike.
 */
export const LeadSchema = z.strictObject({
	id: LeadIdSchema,
	/** The member who owns it, by user id: whose review its activities go to. */
	ownerId: UserIdSchema,
	linkedinUrl: z.string(),
	/** Null until a scrape names them. */
	name: z.string().nullable(),
	/** Their LinkedIn profile picture; the link expires after a few weeks, so it may not load. */
	pictureUrl: z.string().nullable(),
	/**
	 * What they do and where they are, as the page they were added from showed it:
	 * "SR HR at Estarta Solutions", "Egypt".
	 */
	headline: z.string().nullable(),
	location: z.string().nullable(),
	createdAt: z.int(),
	removedAt: z.int().nullable(),
	/** When its owner archived it: off the list, out of runs and the review; null while on it. */
	archivedAt: z.int().nullable(),
	/** The org's lead tags it has, by id, in no order. */
	tagIds: z.array(SubjectTagIdSchema),
	/**
	 * The org's company tags on the companies it works at, by id, each once, in no order: at
	 * Neuodev (Hiring, Customer) and Globex (Hiring), Hiring and Customer.
	 */
	companyTagIds: z.array(SubjectTagIdSchema),
	/** Its stage in the cycle from the first comment to a customer; null until first decided. */
	stage: StageSchema.nullable(),
});
export type Lead = z.infer<typeof LeadSchema>;

/**
 * A profile to add, with what its page shows about the person, any of it unknown (`Seen` in
 * desktop/src-tauri/src/models/leads.rs). The app fills only what it does not know yet.
 *
 *   { profile: "https://www.linkedin.com/in/nada", name: "Nada Moussa",
 *     headline: "SR HR at Estarta Solutions", location: "Egypt", pictureUrl: null }
 */
export type Seen = {
	profile: string;
	name: string | null;
	headline: string | null;
	location: string | null;
	pictureUrl: string | null;
};

/** A profile to add with nothing known about the person but its address. */
export function unseen(profile: string): Seen {
	return { profile, name: null, headline: null, location: null, pictureUrl: null };
}

/** A page of a company's leads, in the order they were linked (`list_company_leads`). */
export const CompanyLeadsSchema = z.strictObject({
	leads: z.array(LeadSchema),
	/** How many work there, across every page. */
	total: z.int(),
	/** The lead the next page starts at; null after the last. */
	next: LeadIdSchema.nullable(),
});
export type CompanyLeads = z.infer<typeof CompanyLeadsSchema>;

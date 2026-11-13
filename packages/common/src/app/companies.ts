import { uniqueBy } from "remeda";
import { z } from "zod";

import { CompanyIdSchema, SubjectTagIdSchema, UserIdSchema } from "@/ids";

/**
 * A company the org follows, one per LinkedIn company page (`Company` in
 * desktop/src-tauri/src/models/companies.rs): what HarvestAPI told of it, the member assigned
 * it, its company tags and how many of the org's leads work there. The window and the
 * extension's panel both parse it.
 *
 *   { id: "…", linkedinUrl: "https://www.linkedin.com/company/neuodev", name: "Neuodev",
 *     industries: ["Software Development"], employeeRange: "11-50", lookedUpAt: 1767225600000,
 *     assigneeId: "…", leadCount: 3, tagIds: ["…"], … }
 */
export const CompanySchema = z.strictObject({
	id: CompanyIdSchema,
	/** Its page, canonical: "https://www.linkedin.com/company/neuodev". */
	linkedinUrl: z.string(),
	/** LinkedIn's numeric id of it, once HarvestAPI gave it: "1035". */
	linkedinId: z.string().nullable(),
	/** Null until the page it was added from, or HarvestAPI, names it. */
	name: z.string().nullable(),
	/** The one line under its name. */
	tagline: z.string().nullable(),
	/** Its "About". */
	description: z.string().nullable(),
	website: z.string().nullable(),
	/** Its logo on LinkedIn's servers; the link may expire, so it may not load. */
	logoUrl: z.string().nullable(),
	industries: z.array(z.string()),
	specialities: z.array(z.string()),
	/** How many members LinkedIn counts as working there. */
	employeeCount: z.int().nullable(),
	/** The size it declares: "51-200". */
	employeeRange: z.string().nullable(),
	followerCount: z.int().nullable(),
	foundedYear: z.int().nullable(),
	/** Where its headquarters are: "Redmond, Washington, US". */
	headquarters: z.string().nullable(),
	/** "Privately Held", "Public Company", … */
	companyType: z.string().nullable(),
	phone: z.string().nullable(),
	/** The member it is assigned to; null while no one is. */
	assigneeId: UserIdSchema.nullable(),
	/** The member who followed it. */
	createdBy: UserIdSchema,
	/** When HarvestAPI last told of it; null while it is still being looked up. */
	lookedUpAt: z.int().nullable(),
	/** How many of the org's leads (on the list or archived) work there. */
	leadCount: z.int(),
	/** Its company tags, in no order. */
	tagIds: z.array(SubjectTagIdSchema),
	createdAt: z.int(),
	updatedAt: z.int(),
});
export type Company = z.infer<typeof CompanySchema>;

/** A page of the companies, the latest added first; `next` null after the last. */
export const CompanyPageSchema = z.strictObject({
	companies: z.array(CompanySchema),
	/** How many match, across every page. */
	total: z.int(),
	/** The company the next page starts at. */
	next: CompanyIdSchema.nullable(),
});

/** What following a company answered: it, and whether it is new (false: followed already). */
export const FollowedSchema = z.strictObject({
	company: CompanySchema,
	added: z.boolean(),
});
export type Followed = z.infer<typeof FollowedSchema>;

/** What a lead or company tag is put on. */
export const SUBJECTS = ["lead", "company"] as const;
export type Subject = (typeof SUBJECTS)[number];

/**
 * A lead's or a company's tag (`SubjectTag` in desktop/src-tauri/src/models/tagging.rs): a name,
 * and what a lead or company must be to get it.
 */
export const SubjectTagSchema = z.strictObject({
	id: SubjectTagIdSchema,
	/** "Decision maker"; unique in its set whatever its case. */
	name: z.string(),
	/** What a lead or company must be to get it, which the agent tags by. */
	description: z.string(),
	createdBy: UserIdSchema,
	createdAt: z.int(),
	updatedAt: z.int(),
});
export type SubjectTag = z.infer<typeof SubjectTagSchema>;

/**
 * The companies a lead's company menu offers (the window's lead profile, the extension's panel):
 * the lead's own first, then the latest followed not among them, each once.
 *
 *   own [Neuodev], latest [Acme, Neuodev, Globex] → [Neuodev, Acme, Globex]
 */
export function companiesOffered(own: Company[], latest: Company[]): Company[] {
	return uniqueBy([...own, ...latest], (company) => company.id);
}

/**
 * A company's name, or, until it is known, its page's slug.
 *
 *   name "Neuodev"                                        → "Neuodev"
 *   name null, "https://www.linkedin.com/company/neuodev" → "neuodev"
 *   name null, "…/company/%D8%A3"                          → "أ"
 */
export function companyName(company: Pick<Company, "name" | "linkedinUrl">): string {
	if (company.name !== null) return company.name;
	const slug = company.linkedinUrl.split("/").at(-1);
	if (slug === undefined || slug === "") return company.linkedinUrl;
	return decodeURIComponent(slug);
}

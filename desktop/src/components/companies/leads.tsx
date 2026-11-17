import type { CompanyId, LeadId } from "@xsocial/common";
import { Avatar, Button, Dialog, GrowingText, IconButton, More, Skeleton } from "@xsocial/ui";
import { Link2, Unlink } from "lucide-react";
import { startTransition, useOptimistic, useState } from "react";

import { type Added, api, type Lead, toastFailure } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { leadLabel, plural } from "@/format";
import { usePages } from "@/hooks/pages";
import { toastDone } from "@/toasts";

/**
 * The leads who work at a company, on its page (page.tsx): a heading with how many, then one line
 * each, their picture, name and headline, opening their profile; on hover, unlinking them (they
 * stay leads). Paged by cursor, as they may be many (hooks/pages.ts).
 *
 *   Leads  3
 *   (JD) Jane Doe     CTO at Neuodev                                   ⊘
 *   (OK) Omar Kamal   Head of Talent                                   ⊘
 */
export function CompanyLeads({
	companyId,
	onOpen,
}: {
	/** The company whose leads show. */
	companyId: CompanyId;
	/** Opens a lead's profile. */
	onOpen: (leadId: LeadId) => void;
}) {
	const [leads, more, reload] = usePages((from) => api.companyLeads(companyId, from), companyId, {
		id: (lead) => lead.id,
		topics: ["companies", "leads"],
	});
	/** The leads unlinked in this visit, hidden at once, until the reload lists them no more. */
	const [unlinked, hide] = useOptimistic<LeadId[], LeadId>([], (now, id) => [...now, id]);

	/**
	 * Unlinks one optimistically: gone at once, the change sent, held until the list reloads
	 * without them; a refusal toasts, and the reload shows them again.
	 */
	function unlink(leadId: LeadId) {
		startTransition(async () => {
			hide(leadId);
			await toastFailure(api.unlinkLeads({ id: companyId, leads: [leadId] }));
			await reload();
		});
	}

	if (leads.state === "loading") return <LeadsSkeleton />;
	if (leads.state === "failed") return <Unavailable what="its leads" />;
	const shown = leads.data.items.filter((lead) => !unlinked.includes(lead.id));
	return (
		<section aria-label="Its leads" className="flex flex-col gap-1">
			<h2 className="flex h-8 items-center gap-2 text-label-sm text-ink">
				Leads
				<span className="text-mute tabular-nums">{leads.data.total}</span>
			</h2>
			<Rows shown={shown} onOpen={onOpen} onUnlink={unlink} />
			<More next={leads.data.next} onMore={more}>
				<RowSkeleton />
			</More>
		</section>
	);
}

/** What a list of the company's leads does with a lead: open their profile, or unlink them. */
type LeadActions = {
	/** Opens a lead's profile. */
	onOpen: (leadId: LeadId) => void;
	/** Unlinks a lead from the company; they stay a lead. */
	onUnlink: (leadId: LeadId) => void;
};

/** The leads shown, or what a company with none says. */
function Rows({ shown, onOpen, onUnlink }: LeadActions & { shown: Lead[] }) {
	if (shown.length === 0) {
		return (
			<p className="py-3 text-body-sm text-mute">
				No leads linked yet. Link the leads who work here: their LinkedIn profiles, added as leads
				if they aren't yet.
			</p>
		);
	}
	return (
		<ul className="-mx-3 flex flex-col">
			{shown.map((lead) => (
				<LeadRow key={lead.id} lead={lead} onOpen={onOpen} onUnlink={onUnlink} />
			))}
		</ul>
	);
}

/** One lead: their picture, name and headline, opening their profile; unlinking them on hover. */
function LeadRow({ lead, onOpen, onUnlink }: LeadActions & { lead: Lead }) {
	const name = leadLabel(lead);
	return (
		<li className="group flex h-10 items-center gap-2 rounded-sm px-3 hover:bg-hairline-soft/50">
			<button
				type="button"
				onClick={() => onOpen(lead.id)}
				className="flex min-w-0 flex-1 cursor-pointer items-center gap-2.5 text-start"
			>
				<Avatar label={name} url={lead.pictureUrl} size="sm" />
				<span dir="auto" className="shrink-0 truncate text-body-md text-ink">
					<bdi>{name}</bdi>
				</span>
				<Headline headline={lead.headline} />
			</button>
			<IconButton
				label={`Unlink ${name}`}
				hint="They stay a lead."
				size="sm"
				icon={<Unlink aria-hidden="true" className="size-4" />}
				onClick={() => onUnlink(lead.id)}
				className="opacity-0 transition-opacity focus-visible:opacity-100 group-hover:opacity-100"
			/>
		</li>
	);
}

/** What they do, in grey after their name; nothing without it. */
function Headline({ headline }: { headline: string | null }) {
	if (headline === null) return null;
	return (
		<span dir="auto" className="min-w-0 truncate text-body-sm text-mute">
			{headline}
		</span>
	);
}

/**
 * Linking leads to the company (@xsocial/ui's `Dialog`), as Add leads is (leads/add.tsx): their
 * LinkedIn profiles pasted, one or several; each not yet a lead is added as one (to the user, or
 * the member the org gives new leads to), then all are linked. Closes saying how many, unless
 * some lines were refused: then it stays, saying which.
 *
 *   ╭──────────────────────────────────────────────────────────────╮
 *   │ (Company) › Link leads                                   [×] │
 *   │ Paste LinkedIn profiles…                                     │
 *   │ Each not yet a lead is added as one.        (🔗 Link leads)  │
 *   ╰──────────────────────────────────────────────────────────────╯
 */
export function LinkLeads({
	companyId,
	open,
	onClose,
}: {
	/** The company the leads are linked to. */
	companyId: CompanyId;
	/** Whether the dialog shows. */
	open: boolean;
	/** Closes it. */
	onClose: () => void;
}) {
	if (!open) return null;
	return (
		<Dialog
			open
			onOpenChange={(next) => {
				if (!next) onClose();
			}}
			context="Company"
			title="Link leads"
			size="medium"
		>
			<LinkForm companyId={companyId} onClose={onClose} />
		</Dialog>
	);
}

/** The field of profiles and Link leads; refused lines stay said under the field. */
function LinkForm({ companyId, onClose }: { companyId: CompanyId; onClose: () => void }) {
	const [text, setText] = useState("");
	const [busy, setBusy] = useState(false);
	const [refused, setRefused] = useState<Added | null>(null);

	/**
	 * Adds the profiles pasted as leads (those already leads stay as they are), links them all,
	 * then closes saying how many; with some lines refused, stays, emptied, saying which.
	 */
	async function link() {
		if (busy || text.trim() === "") return;
		setBusy(true);

		/** Adds the profiles as leads, links them, and says what came of it. */
		async function addAndLink() {
			const added = await api.addLeads(text);
			const linked = await api.linkLeads({
				id: companyId,
				leads: added.leads.map((lead) => lead.id),
			});
			setText("");
			toastDone(`Linked ${plural(linked, "lead", "leads")}.`);
			if (added.rejected.length > 0 || added.blocked.length > 0) return setRefused(added);
			onClose();
		}

		await toastFailure(addAndLink());
		setBusy(false);
	}

	return (
		<div className="flex flex-col gap-4">
			<div className="flex min-h-24 flex-col gap-2">
				<GrowingText
					value={text}
					onChange={(next) => {
						setText(next);
						setRefused(null);
					}}
					label="LinkedIn profiles"
					placeholder="Paste LinkedIn profiles…"
					focusOnMount
					onSubmit={link}
					className="text-heading-md text-ink"
				/>
				<Refused added={refused} />
			</div>
			<div className="flex items-center justify-end">
				<Button variant="primary" icon={<Link2 aria-hidden="true" />} busy={busy} onClick={link}>
					Link leads
				</Button>
			</div>
		</div>
	);
}

/**
 * Under the field: what happens to a profile not yet a lead, in grey; or, after a link, which
 * lines were refused, in red.
 */
function Refused({ added }: { added: Added | null }) {
	if (added === null) {
		return (
			<p className="text-body-sm text-mute">
				One or several, separated by spaces, commas or new lines. Each not yet a lead is added as
				one.
			</p>
		);
	}
	return (
		<p role="alert" className="text-body-sm text-error">
			Not linked, not a profile or on your blocklist:{" "}
			{[...added.rejected, ...added.blocked].join(", ")}
		</p>
	);
}

/** The section's shape while it loads. */
function LeadsSkeleton() {
	return (
		<div className="flex flex-col gap-1">
			<span className="sr-only">Loading its leads</span>
			<Skeleton className="h-4 w-16" />
			<RowSkeleton />
			<RowSkeleton />
		</div>
	);
}

/** One lead's row's shape while it loads. */
function RowSkeleton() {
	return (
		<div className="flex h-10 items-center gap-2.5">
			<Skeleton className="size-6 rounded-full" />
			<Skeleton className="h-4 w-40" />
			<Skeleton className="h-4 w-1/3" />
		</div>
	);
}

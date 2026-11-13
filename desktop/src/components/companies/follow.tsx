import { type CompanyId, companyName } from "@xsocial/common";
import { Button, Dialog, GrowingText } from "@xsocial/ui";
import { Plus } from "lucide-react";
import { useState } from "react";

import { api, toastFailure } from "@/api";
import { toastDone } from "@/toasts";

/**
 * Linear's New issue, for a company (@xsocial/ui's `Dialog`), as Add leads is (leads/add.tsx):
 * its LinkedIn page, or any of its subpages, pasted into a large borderless field; then "Follow
 * company", the dialog's one primary action, which ⌘↵ presses too.
 *
 *   ╭──────────────────────────────────────────────────────────────╮
 *   │ (Companies) › Follow company                             [×] │
 *   │                                                              │
 *   │ Paste a LinkedIn company page…                               │
 *   │ Its details come from LinkedIn within a minute.              │
 *   │                                                              │
 *   │                                      (+ Follow company)      │
 *   ╰──────────────────────────────────────────────────────────────╯
 *
 * Followed, it closes and the company's page opens (`onFollowed`), its details landing there as
 * HarvestAPI tells them; one followed already opens as it is, a toast saying so. Mounted only
 * while open, so each opening starts afresh.
 */
export function FollowCompany({
	open,
	onClose,
	onFollowed,
}: {
	/** Whether the dialog shows. */
	open: boolean;
	/** Closes it, unfollowed. */
	onClose: () => void;
	/** Opens the company followed, by its id. */
	onFollowed: (id: CompanyId) => void;
}) {
	if (!open) return null;
	return (
		<Dialog
			open
			onOpenChange={(next) => {
				if (!next) onClose();
			}}
			context="Companies"
			title="Follow company"
			size="medium"
		>
			<Form onFollowed={onFollowed} />
		</Dialog>
	);
}

/** The field and Follow company; refused, the page stays in the field to fix. */
function Form({ onFollowed }: { onFollowed: (id: CompanyId) => void }) {
	const [page, setPage] = useState("");
	const [busy, setBusy] = useState(false);
	/**
	 * Pressed with nothing pasted: the field says what it needs, rather than the button being
	 * disabled with no word why.
	 */
	const [missing, setMissing] = useState(false);

	/**
	 * Follows what was pasted and opens it; a page that is no company's is refused in a toast, the
	 * field kept to fix.
	 */
	async function follow() {
		if (busy) return;
		if (page.trim() === "") return setMissing(true);
		setBusy(true);

		/** Follows the page, says so if it was followed already, and opens it. */
		async function followPage() {
			const followed = await api.followCompany({ page: page.trim(), name: null, logoUrl: null });
			if (!followed.added) toastDone(`Already following ${companyName(followed.company)}.`);
			onFollowed(followed.company.id);
		}

		await toastFailure(followPage());
		setBusy(false);
	}

	return (
		<div className="flex flex-col gap-4">
			<div className="flex min-h-24 flex-col gap-2">
				<GrowingText
					value={page}
					onChange={(next) => {
						setPage(next);
						setMissing(false);
					}}
					label="LinkedIn company page"
					placeholder="Paste a LinkedIn company page…"
					focusOnMount
					onSubmit={follow}
					className="text-heading-md text-ink"
				/>
				<Hint missing={missing} />
			</div>
			<div className="flex items-center justify-end">
				<Button variant="primary" icon={<Plus aria-hidden="true" />} busy={busy} onClick={follow}>
					Follow company
				</Button>
			</div>
		</div>
	);
}

/**
 * The line under the field: what happens next, in grey; or, once pressed with nothing pasted,
 * that a page is needed, in red, until something is typed.
 */
function Hint({ missing }: { missing: boolean }) {
	if (missing) {
		return (
			<p role="alert" className="text-body-sm text-error">
				Paste a LinkedIn company page to follow.
			</p>
		);
	}
	return (
		<p className="text-body-sm text-mute">
			Any of its pages: linkedin.com/company/acme, its People or Posts. Its details come from
			LinkedIn within a minute, billed to your Apify account.
		</p>
	);
}

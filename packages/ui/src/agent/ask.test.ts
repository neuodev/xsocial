import { describe, expect, it } from "vitest";

import { revisionDraft } from "@/agent/ask";

describe("revisionDraft", () => {
	it("names the lead, what the proposal answers and its day", () => {
		const occurred = new Date(2026, 9, 9, 12);
		// The day as the user's locale writes it: "Oct 9" in English.
		const day = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });

		const draft = revisionDraft({
			proposal: { kind: "reply" },
			activity: { kind: "comment", occurredAt: occurred.getTime() },
			lead: "Mohamed Hatem",
		});

		expect(draft).toBe(
			`Let's revise the suggested replies to Mohamed Hatem's comment from ${day.format(occurred)}. `,
		);
	});

	it("leaves the day out when the activity has none", () => {
		const draft = revisionDraft({
			proposal: { kind: "comment" },
			activity: { kind: "post", occurredAt: null },
			lead: "Jane Doe",
		});
		expect(draft).toBe("Let's revise the suggested comments on Jane Doe's post. ");
	});
});

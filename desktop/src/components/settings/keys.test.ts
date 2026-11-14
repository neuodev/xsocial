import { PubloraKeyIdSchema, UserIdSchema } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import type { PubloraKey } from "@/api";
import { changedKeys, isPendingKey, pendingKey } from "@/components/settings/keys";

/** A saved key named `name`, publishing or not. */
function savedKey(id: string, name: string, publishes: boolean): PubloraKey {
	return {
		id: PubloraKeyIdSchema.parse(id),
		name,
		hint: "sk_pub_4bWn…Wu5m",
		publishes,
		status: "working",
		syncedAt: 1,
		createdBy: UserIdSchema.parse("u1"),
		createdAt: 1,
		updatedAt: 1,
	};
}

const acmeKey = savedKey("k1", "Acme", true);
const agencyKey = savedKey("k2", "Agency", false);

describe("changedKeys", () => {
	it("lists a key brought last", () => {
		expect(changedKeys([acmeKey], { kind: "added", key: agencyKey })).toEqual([acmeKey, agencyKey]);
	});

	it("renames a key in its place", () => {
		const renamedKeys = changedKeys([acmeKey, agencyKey], {
			kind: "renamed",
			id: acmeKey.id,
			name: "Acme EU",
		});
		expect(renamedKeys.map((key) => key.name)).toEqual(["Acme EU", "Agency"]);
	});

	it("publishes through one key, the others no longer", () => {
		const switchedKeys = changedKeys([acmeKey, agencyKey], {
			kind: "publishing",
			id: agencyKey.id,
		});
		expect(switchedKeys.map((key) => key.publishes)).toEqual([false, true]);
	});

	it("takes a key removed off", () => {
		expect(changedKeys([acmeKey, agencyKey], { kind: "removed", id: acmeKey.id })).toEqual([
			agencyKey,
		]);
	});
});

describe("pendingKey", () => {
	it("shows a key brought by its name and last characters, the first publishing", () => {
		const firstKey = pendingKey({
			name: " Agency ",
			value: "sk_pub_4bWnbAWu5m",
			keys: [],
			by: "u1",
			at: 1700000000000,
		});
		expect(firstKey.name).toBe("Agency");
		expect(firstKey.hint).toBe("…Wu5m");
		expect(firstKey.publishes).toBe(true);
		expect(isPendingKey(firstKey)).toBe(true);
		expect(isPendingKey(acmeKey)).toBe(false);
	});

	it("does not publish beside a key that does", () => {
		const secondKey = pendingKey({
			name: "Agency",
			value: "sk_pub_9q2c",
			keys: [acmeKey],
			by: "u1",
			at: 1700000000000,
		});
		expect(secondKey.publishes).toBe(false);
	});
});

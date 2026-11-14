import { PubloraKeyIdSchema, UserIdSchema } from "@xsocial/common";

import type { PubloraKey } from "@/api";

/**
 * One change to the org's Publora keys, as it shows at once while the app answers (publora.tsx):
 * one brought, one renamed, one made the org's publishing key, or one removed.
 */
export type KeyListChange =
	| {
			kind: "added";
			/** The key brought, under a stand-in id until it is saved (`pendingKey`). */
			key: PubloraKey;
	  }
	| {
			kind: "renamed";
			/** The key renamed, by its id. */
			id: PubloraKey["id"];
			/** Its new name: "Agency EU". */
			name: string;
	  }
	| {
			kind: "publishing";
			/** The key the org's posts go out through from now on, by its id. */
			id: PubloraKey["id"];
	  }
	| {
			kind: "removed";
			/** The key removed, by its id. */
			id: PubloraKey["id"];
	  };

/** What a stand-in id starts with, before the time it was added at: "pending:1700000000000". */
const PENDING_PREFIX = "pending:";

/** How many of a key's last characters its hint shows, as the app's `hint` does. */
const HINT_TAIL = 4;

/**
 * The keys as `change` leaves them: one added goes last; one renamed keeps its place; one made the
 * publishing key publishes and every other stops; one removed goes.
 *
 *   [Acme] + added Agency               → [Acme, Agency]
 *   [Acme] + renamed Acme "Acme EU"     → [Acme EU]
 *   [Acme ✓, Agency] + publishing Agency → [Acme, Agency ✓]
 *   [Acme, Agency] + removed Acme       → [Agency]
 */
export function changedKeys(keys: PubloraKey[], change: KeyListChange): PubloraKey[] {
	if (change.kind === "added") return [...keys, change.key];
	if (change.kind === "removed") return keys.filter((key) => key.id !== change.id);
	if (change.kind === "renamed") {
		return keys.map((key) => {
			if (key.id !== change.id) return key;
			return { ...key, name: change.name };
		});
	}
	return keys.map((key) => ({ ...key, publishes: key.id === change.id }));
}

/**
 * A key just brought, under a stand-in id ("pending:<at>") until its own comes back with the
 * reload: its name, a hint of its last characters, publishing when the org has none yet, as the
 * API decides.
 *
 *   name "Agency", value "sk_pub_4bWnbAWu5m", none publishing → hint "…Wu5m", publishes
 */
export function pendingKey({
	name,
	value,
	keys,
	by,
	at,
}: {
	/** Its name, as typed. */
	name: string;
	/** The key itself, as typed; only its last characters show. */
	value: string;
	/** The org's keys as shown: the first one brought publishes. */
	keys: PubloraKey[];
	/** The member bringing it. */
	by: string;
	/** When it was brought, in milliseconds since the epoch: its stand-in id and its dates. */
	at: number;
}): PubloraKey {
	return {
		id: PubloraKeyIdSchema.parse(`${PENDING_PREFIX}${at}`),
		name: name.trim(),
		hint: `…${value.trim().slice(-HINT_TAIL)}`,
		publishes: !keys.some((key) => key.publishes),
		status: "working",
		syncedAt: null,
		createdBy: UserIdSchema.parse(by),
		createdAt: at,
		updatedAt: at,
	};
}

/** Whether `key` is one just brought, not yet saved: shown without its buttons, which need it. */
export function isPendingKey(key: PubloraKey): boolean {
	return key.id.startsWith(PENDING_PREFIX);
}

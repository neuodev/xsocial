import type { UserId } from "@xsocial/common";
import {
	Avatar,
	Button,
	FilterBar,
	type FilterGroup,
	FilterMenu,
	IconButton,
	INPUT,
	LinkedinIcon,
	Menu,
	Skeleton,
} from "@xsocial/ui";
import { cva } from "class-variance-authority";
import { Layers, Megaphone, Pencil, RefreshCw, Trash2, TriangleAlert } from "lucide-react";
import { type FormEvent, startTransition, useOptimistic, useState } from "react";
import { z } from "zod";

import {
	type AccountStanding,
	type AddedKey,
	api,
	type KeyChange,
	type Member,
	type Org,
	PLATFORMS,
	type Platform,
	type PubloraAccount,
	type PubloraKey,
	toastFailure,
} from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { PLATFORM_NAMES } from "@/components/content/channels";
import { optionOf, ownerOf, ownerOptions } from "@/components/content/owner";
import { orgOf } from "@/components/org/org";
import { Block, Group, Row } from "@/components/settings/card";
import {
	changedKeys,
	isPendingKey,
	type KeyListChange,
	pendingKey,
} from "@/components/settings/keys";
import { type Loaded, useCommand } from "@/hooks/command";
import { useSaved } from "@/hooks/optimistic/saved";
import { toast } from "@/toasts";

/** Where accounts are connected, reconnected and removed: Publora's own app. */
const PUBLORA = "https://app.publora.com";

/** The platform filter's value for every platform at once. */
const ALL_PLATFORMS = "all";

/**
 * Settings → Publora (docs/publora.md): the org's Publora keys, every one the org's, and the
 * social accounts they reach, once each however many keys reach them, with whose each is. The
 * admins bring, rename, replace, publish through and remove keys; any member refreshes one and
 * takes a free account as theirs. Every change shows at once (keys.ts, saved.ts), held until the
 * lists load again, which undoes what the app refused (a toast says why).
 *
 *   Keys
 *   ┌──────────────────────────────────────────────────────────────┐
 *   │ Acme                                  Publishes   ↻  ✎  🗑     │
 *   │ sk_pub_4bWn…Wu5m                                               │
 *   │ Agency                       Refused  📣  ↻  ✎  🗑              │
 *   │ sk_pub_9q2c…x9Zq                                               │
 *   │ Add a key   [Name] [sk_pub_…] (Add key)                        │
 *   └──────────────────────────────────────────────────────────────┘
 *   Accounts                                                      (≡)   ← the platform filter
 *   ┌──────────────────────────────────────────────────────────────┐
 *   │ (JD) Jane Doe   in LinkedIn · Acme, Agency          (Jane Doe ▾)│
 *   │ (TR) Tom Reed   in LinkedIn · Agency  ⚠ Reconnect   (Nobody ▾)  │
 *   └──────────────────────────────────────────────────────────────┘
 */
export function Publora({ account }: { account: AccountStanding }) {
	const org = orgOf(account);
	const userId = signedUserOf(account);
	if (org === null || userId === null) return <Unavailable what="the org's Publora keys" />;
	return <OrgPublora org={org} userId={userId} />;
}

/** The signed-in user's id; null while signed out or out of reach of the server. */
export function signedUserOf(account: AccountStanding): UserId | null {
	if (account.state !== "signed-in") return null;
	return account.user.id;
}

/**
 * Shows a change to the keys at once (`shown`), runs its command (a refusal a toast, then
 * `onRefused`), then holds `shown` until the keys, and the accounts they reach, load again.
 *
 *   changeKeys({ kind: "removed", id }, () => api.deletePubloraKey(id));
 */
type ChangeKeys = (
	shown: KeyListChange,
	command: () => Promise<unknown>,
	onRefused?: () => void,
) => void;

/** The page, for the org `org` and the signed-in user `userId`. */
function OrgPublora({ org, userId }: { org: Org; userId: UserId }) {
	const [platform, setPlatform] = useState<Platform | null>(null);
	const [loadedKeys, reloadKeys] = useCommand(api.publoraKeys, "", { topics: ["settings"] });
	const [accounts, reloadAccounts] = useCommand(() => api.publoraAccounts({}), "", {
		topics: ["settings"],
	});
	const [members] = useCommand(() => api.orgMembers(org.id), org.id, { topics: ["members"] });
	const [keys, showKeyChange] = useOptimistic(loadedKeys, withKeyChange);
	const isAdmin = org.role === "admin";

	/** Reloads the keys and the accounts they reach, settling once both have. */
	async function reloadBoth() {
		await Promise.all([reloadKeys(), reloadAccounts()]);
	}

	const changeKeys: ChangeKeys = (shown, command, onRefused) => {
		startTransition(async () => {
			showKeyChange(shown);
			const done = await toastFailure(command());
			if (!done) onRefused?.();
			await reloadBoth();
		});
	};
	const platformFilter = buildPlatformFilter({ accounts, platform, onPlatform: setPlatform });
	return (
		<>
			<Group
				title="Keys"
				help="Every key is the org's. Its posts go out through the one that publishes; each key's accounts are read from Publora as it is added, and again every 10 minutes. Only a hint of each key shows: the key itself never leaves Xsocial's server."
			>
				<KeyList keys={keys} isAdmin={isAdmin} changeKeys={changeKeys} onRefreshed={reloadBoth} />
				<AddKey keys={keys} userId={userId} isAdmin={isAdmin} changeKeys={changeKeys} />
			</Group>
			<Group
				title="Accounts"
				help="Every account the org's keys reach, once each however many keys reach it. Whose each is decides whose voice the agent writes in on it: a member takes a free one as theirs, an admin gives any."
				action={<FilterMenu groups={[platformFilter]} />}
			>
				<FilterBar groups={[platformFilter]} />
				<AccountList
					accounts={filterAccountsByPlatform(accounts, platform)}
					keys={keys}
					members={members}
					onChanged={reloadAccounts}
				/>
			</Group>
		</>
	);
}

/** The keys loaded with `change` shown on them; still loading or failed, as they are. */
function withKeyChange(keys: Loaded<PubloraKey[]>, change: KeyListChange): Loaded<PubloraKey[]> {
	if (keys.state !== "ready") return keys;
	return { state: "ready", data: changedKeys(keys.data, change) };
}

// --- Keys -----------------------------------------------------------------------------------

/**
 * The org's keys, a row each: a skeleton while they load, a note when they could not be (its
 * toast says why), and what to do while there are none.
 */
function KeyList({
	keys,
	isAdmin,
	changeKeys,
	onRefreshed,
}: {
	keys: Loaded<PubloraKey[]>;
	/** Whether the user may change the keys: the admins alone. */
	isAdmin: boolean;
	changeKeys: ChangeKeys;
	/** Loads the keys and their accounts again, once one was refreshed. */
	onRefreshed: () => Promise<void>;
}) {
	if (keys.state === "loading") {
		return (
			<Block>
				<Skeleton className="h-16 w-full" label="Loading the Publora keys" />
			</Block>
		);
	}
	if (keys.state === "failed") {
		return (
			<Block>
				<Unavailable what="the Publora keys" />
			</Block>
		);
	}
	if (keys.data.length === 0) return <NoKeys isAdmin={isAdmin} />;
	return (
		<>
			{keys.data.map((key) => (
				<KeyItem
					key={key.id}
					publoraKey={key}
					isAdmin={isAdmin}
					changeKeys={changeKeys}
					onRefreshed={onRefreshed}
				/>
			))}
		</>
	);
}

/** What shows while the org has no key: where one comes from, and who adds it. */
function NoKeys({ isAdmin }: { isAdmin: boolean }) {
	if (isAdmin) {
		return (
			<Block>
				<p className="text-body-sm text-mute">
					No keys yet. Add one from app.publora.com, under Settings, then API: the first one
					publishes the org's posts.
				</p>
			</Block>
		);
	}
	return (
		<Block>
			<p className="text-body-sm text-mute">No keys yet: an admin of the org adds them.</p>
		</Block>
	);
}

/** How a key's marks read: the publishing key's in ink, a refused key's in the danger colour. */
const keyMark = cva("text-body-sm", {
	variants: {
		tone: {
			publishing: "text-ink",
			refused: "text-danger",
		},
	},
});

/**
 * A key as a row: its name over its hint, whether it publishes or Publora refused it, and its
 * buttons (refresh for anyone; publish through, edit and remove for an admin); while editing, its
 * form in its place. One just added, not saved yet, is its row alone.
 */
function KeyItem({
	publoraKey,
	isAdmin,
	changeKeys,
	onRefreshed,
}: {
	publoraKey: PubloraKey;
	isAdmin: boolean;
	changeKeys: ChangeKeys;
	onRefreshed: () => Promise<void>;
}) {
	const [editing, setEditing] = useState(false);
	if (isPendingKey(publoraKey)) return <Row label={publoraKey.name} help={publoraKey.hint} />;
	if (editing) {
		return (
			<EditKey publoraKey={publoraKey} changeKeys={changeKeys} onDone={() => setEditing(false)} />
		);
	}
	return (
		<Row label={publoraKey.name} help={publoraKey.hint}>
			<PublishingMark publoraKey={publoraKey} />
			<RefusedMark publoraKey={publoraKey} />
			<PublishThrough publoraKey={publoraKey} isAdmin={isAdmin} changeKeys={changeKeys} />
			<RefreshKey publoraKey={publoraKey} onRefreshed={onRefreshed} />
			<AdminKeyButtons
				publoraKey={publoraKey}
				isAdmin={isAdmin}
				changeKeys={changeKeys}
				onEdit={() => setEditing(true)}
			/>
		</Row>
	);
}

/** "Publishes", on the key the org's posts go out through. */
function PublishingMark({ publoraKey }: { publoraKey: PubloraKey }) {
	if (!publoraKey.publishes) return null;
	return <span className={keyMark({ tone: "publishing" })}>Publishes</span>;
}

/** "Refused", on a key Publora refused at its last sync: its value to be replaced. */
function RefusedMark({ publoraKey }: { publoraKey: PubloraKey }) {
	if (publoraKey.status !== "refused") return null;
	return <span className={keyMark({ tone: "refused" })}>Refused</span>;
}

/** For an admin, on a key that doesn't publish: the org's posts go out through it from now on. */
function PublishThrough({
	publoraKey,
	isAdmin,
	changeKeys,
}: {
	publoraKey: PubloraKey;
	isAdmin: boolean;
	changeKeys: ChangeKeys;
}) {
	if (!isAdmin || publoraKey.publishes) return null;
	const change: KeyChange = { publishes: true };
	return (
		<IconButton
			label={`Publish through ${publoraKey.name}`}
			hint="The org's posts go out through this key's Publora from now on."
			icon={<Megaphone aria-hidden="true" className="size-4" />}
			onClick={() =>
				changeKeys({ kind: "publishing", id: publoraKey.id }, () =>
					api.updatePubloraKey({ id: publoraKey.id, change }),
				)
			}
		/>
	);
}

/**
 * Reads the key's accounts from its Publora now, its button disabled until they have loaded again;
 * a refusal toasts.
 */
function RefreshKey({
	publoraKey,
	onRefreshed,
}: {
	publoraKey: PubloraKey;
	onRefreshed: () => Promise<void>;
}) {
	const [refreshing, setRefreshing] = useState(false);

	/** Syncs the key, then reloads what it reaches, the button disabled meanwhile. */
	function refresh() {
		setRefreshing(true);
		startTransition(async () => {
			await toastFailure(api.syncPubloraKey(publoraKey.id));
			await onRefreshed();
			setRefreshing(false);
		});
	}

	return (
		<IconButton
			label={`Refresh ${publoraKey.name}`}
			hint="Reads its accounts from Publora now."
			icon={<RefreshCw aria-hidden="true" className="size-4" />}
			disabled={refreshing}
			onClick={refresh}
		/>
	);
}

/** An admin's buttons on a key: edit it (its name, its value), and remove it. */
function AdminKeyButtons({
	publoraKey,
	isAdmin,
	changeKeys,
	onEdit,
}: {
	publoraKey: PubloraKey;
	isAdmin: boolean;
	changeKeys: ChangeKeys;
	/** Opens the key's form in its row's place. */
	onEdit: () => void;
}) {
	if (!isAdmin) return null;
	return (
		<>
			<IconButton
				label={`Edit ${publoraKey.name}`}
				icon={<Pencil aria-hidden="true" className="size-4" />}
				onClick={onEdit}
			/>
			<IconButton
				label={`Remove ${publoraKey.name}`}
				hint="Its accounts stay, reached by the org's other keys or by none."
				icon={<Trash2 aria-hidden="true" className="size-4" />}
				onClick={() =>
					changeKeys({ kind: "removed", id: publoraKey.id }, () =>
						api.deletePubloraKey(publoraKey.id),
					)
				}
			/>
		</>
	);
}

/**
 * A key's name, and a new value to replace its own (blank keeps it). Saved, the row shows the new
 * name at once, in the form's place; refused, a toast says why and the row shows what is saved.
 */
function EditKey({
	publoraKey,
	changeKeys,
	onDone,
}: {
	publoraKey: PubloraKey;
	changeKeys: ChangeKeys;
	/** Closes the form, the row back in its place. */
	onDone: () => void;
}) {
	const [name, setName] = useState(publoraKey.name);
	const [newValue, setNewValue] = useState("");

	/** Closes the form and shows the key renamed at once, then saves it. */
	function save(event: FormEvent) {
		event.preventDefault();
		onDone();
		const change = keyChangeOf({ publoraKey, name, newValue });
		changeKeys({ kind: "renamed", id: publoraKey.id, name: name.trim() }, () =>
			api.updatePubloraKey({ id: publoraKey.id, change }),
		);
	}

	return (
		<Block label={`Edit ${publoraKey.name}`}>
			<form onSubmit={save} className="flex flex-col gap-2">
				<input
					aria-label="The key's name"
					dir="auto"
					type="text"
					value={name}
					onChange={(event) => setName(event.currentTarget.value)}
					className={INPUT}
				/>
				<input
					aria-label="A new value for the key"
					type="password"
					autoComplete="off"
					value={newValue}
					placeholder="A new key from app.publora.com, to replace it (optional)"
					onChange={(event) => setNewValue(event.currentTarget.value)}
					className={`${INPUT} font-mono`}
				/>
				<div className="flex gap-2">
					<Button variant="primary" type="submit" disabled={name.trim() === ""}>
						Save
					</Button>
					<Button variant="ghost" onClick={onDone}>
						Cancel
					</Button>
				</div>
			</form>
		</Block>
	);
}

/**
 * What the form changes of a key: its name when it differs, its value when one is given.
 *
 *   "Acme" → "Acme EU", no value     → { name: "Acme EU" }
 *   "Acme" → "Acme", value "sk_…"    → { key: "sk_…" }
 */
export function keyChangeOf({
	publoraKey,
	name,
	newValue,
}: {
	publoraKey: PubloraKey;
	/** The name as typed. */
	name: string;
	/** The new value as typed; blank keeps the key's own. */
	newValue: string;
}): KeyChange {
	const trimmedName = name.trim();
	const trimmedValue = newValue.trim();
	return {
		...(trimmedName !== publoraKey.name && { name: trimmedName }),
		...(trimmedValue !== "" && { key: trimmedValue }),
	};
}

/**
 * The last block, for an admin: a key's name and the key itself. Added, it is listed at once and
 * the fields clear; refused, they fill again with what was typed. A key the org has already (under
 * another name) is kept as its own, and a toast says so.
 */
function AddKey({
	keys,
	userId,
	isAdmin,
	changeKeys,
}: {
	keys: Loaded<PubloraKey[]>;
	userId: UserId;
	isAdmin: boolean;
	changeKeys: ChangeKeys;
}) {
	const [name, setName] = useState("");
	const [value, setValue] = useState("");
	if (!isAdmin) return null;

	/** Fills the fields with `typed`, emptied with ""s. */
	function fill(typed: { name: string; key: string }) {
		setName(typed.name);
		setValue(typed.key);
	}

	/** Lists the key at once, under a stand-in id, and clears the fields, then adds it. */
	function add(event: FormEvent) {
		event.preventDefault();
		const typed = { name, key: value };
		const shownKeys = keys.state === "ready" ? keys.data : [];
		const pending = pendingKey({ name, value, keys: shownKeys, by: userId, at: Date.now() });
		fill({ name: "", key: "" });
		changeKeys(
			{ kind: "added", key: pending },
			() => addAndTellSame(typed),
			() => fill(typed),
		);
	}

	/** Whether there is enough to add: a name and a key. */
	const complete = name.trim() !== "" && value.trim() !== "";
	return (
		<Block label="Add a key" help="On app.publora.com, under Settings, then API.">
			<form onSubmit={add} className="flex flex-col gap-2">
				<input
					aria-label="The key's name"
					dir="auto"
					type="text"
					value={name}
					placeholder="What the org calls it, e.g. Agency"
					onChange={(event) => setName(event.currentTarget.value)}
					className={INPUT}
				/>
				<input
					aria-label="The Publora key"
					type="password"
					autoComplete="off"
					value={value}
					placeholder="sk_publora_4bWnbAWuXzYqZfC1aBcD2eFgH3iJkL5m"
					onChange={(event) => setValue(event.currentTarget.value)}
					className={`${INPUT} font-mono`}
				/>
				<div>
					<Button variant="ghost" type="submit" disabled={!complete}>
						Add key
					</Button>
				</div>
			</form>
		</Block>
	);
}

/** Adds the key `typed`, then says which of the org's keys it is the same as, if any. */
async function addAndTellSame(typed: { name: string; key: string }): Promise<AddedKey> {
	const addedKey = await api.addPubloraKey(typed);
	const sameNames = addedKey.sameAs.map((sameKey) => sameKey.name);
	if (sameNames.length > 0) {
		toast(`The same key as ${sameNames.join(", ")}, kept as a key of its own.`);
	}
	return addedKey;
}

// --- Accounts -------------------------------------------------------------------------------

/**
 * The accounts list's one filter, Linear's: the platform, offering only those the org's accounts
 * are on, each with how many (none to offer until they load).
 *
 *   Jane on LinkedIn and X, Tom on LinkedIn → All platforms 3 · LinkedIn 2 · X 1
 */
function buildPlatformFilter({
	accounts,
	platform,
	onPlatform,
}: {
	accounts: Loaded<PubloraAccount[]>;
	/** The platform shown; null for all of them. */
	platform: Platform | null;
	onPlatform: (platform: Platform | null) => void;
}): FilterGroup {
	const loadedAccounts = listLoadedAccounts(accounts);
	const countOnPlatform = (listed: Platform) =>
		loadedAccounts.filter((account) => account.platform === listed).length;
	const platformOptions = PLATFORMS.filter((listed) => countOnPlatform(listed) > 0).map(
		(listed) => ({ value: listed, label: PLATFORM_NAMES[listed], count: countOnPlatform(listed) }),
	);
	return {
		label: "Platform",
		icon: <Layers aria-hidden="true" />,
		options: [
			{ value: ALL_PLATFORMS, label: "All platforms", count: loadedAccounts.length },
			...platformOptions,
		],
		value: platform ?? ALL_PLATFORMS,
		all: ALL_PLATFORMS,
		onChange: (value) => onPlatform(platformOf(value)),
	};
}

/** The accounts on `platform`, all of them for none; loading or failed, as they are. */
function filterAccountsByPlatform(
	accounts: Loaded<PubloraAccount[]>,
	platform: Platform | null,
): Loaded<PubloraAccount[]> {
	if (accounts.state !== "ready" || platform === null) return accounts;
	return {
		state: "ready",
		data: accounts.data.filter((account) => account.platform === platform),
	};
}

/** The accounts loaded, or none while they load or if they could not be. */
function listLoadedAccounts(accounts: Loaded<PubloraAccount[]>): PubloraAccount[] {
	if (accounts.state !== "ready") return [];
	return accounts.data;
}

/** The platform a filter value names; null for "all", or a value the filter never gives. */
function platformOf(value: string): Platform | null {
	const parsed = z.enum(PLATFORMS).safeParse(value);
	if (!parsed.success) return null;
	return parsed.data;
}

/**
 * The org's accounts, a row each: a skeleton while they load, a note when they could not be, and
 * where accounts come from while there are none.
 */
function AccountList({
	accounts,
	keys,
	members,
	onChanged,
}: {
	accounts: Loaded<PubloraAccount[]>;
	/** The org's keys, to name the ones reaching each account. */
	keys: Loaded<PubloraKey[]>;
	/** The org's members, to pick an owner from. */
	members: Loaded<Member[]>;
	/** Loads the accounts again, settling once it has. */
	onChanged: () => Promise<void>;
}) {
	if (accounts.state === "loading") {
		return (
			<Block>
				<Skeleton className="h-16 w-full" label="Loading the accounts" />
			</Block>
		);
	}
	if (accounts.state === "failed") {
		return (
			<Block>
				<Unavailable what="the accounts" />
			</Block>
		);
	}
	if (accounts.data.length === 0) {
		return (
			<Block>
				<p className="text-body-sm text-mute">
					No accounts yet: connect them on app.publora.com, then add its key above.
				</p>
			</Block>
		);
	}
	return (
		<ul className="flex flex-col">
			{accounts.data.map((account) => (
				<AccountRow
					key={account.id}
					account={account}
					keys={keys}
					members={members}
					onChanged={onChanged}
				/>
			))}
		</ul>
	);
}

/** How an account's row reads: greyed when no key reaches it any more. */
const accountRow = cva("flex min-h-12 items-center gap-3 py-2 text-body-md", {
	variants: { reached: { true: "", false: "opacity-50" } },
});

/**
 * One account, one line: its picture, its name, its platform and the keys reaching it in grey; at
 * the end, a warning when it must be connected again, and whose it is.
 *
 *   (JD)  Jane Doe   LinkedIn · Acme, Agency                   (Jane Doe ▾)
 */
function AccountRow({
	account,
	keys,
	members,
	onChanged,
}: {
	account: PubloraAccount;
	keys: Loaded<PubloraKey[]>;
	members: Loaded<Member[]>;
	onChanged: () => Promise<void>;
}) {
	const name = accountName(account);
	return (
		<li className={accountRow({ reached: account.keyIds.length > 0 })}>
			<Avatar label={name} url={account.pictureUrl} size="sm" />
			<span className="flex min-w-0 flex-1 items-baseline gap-2">
				<bdi className="max-w-[50%] shrink-0 truncate text-ink">{name}</bdi>
				<span className="flex min-w-0 items-center gap-1 truncate text-body-sm text-mute">
					<PlatformMark platform={account.platform} />
					{reachText(account, keys)}
				</span>
			</span>
			<Reconnect account={account} />
			<AccountOwner account={account} members={members} onChanged={onChanged} />
		</li>
	);
}

/** An account by the name Publora gave it, else its handle, else Publora's id. */
function accountName(account: PubloraAccount): string {
	if (account.name !== null) return account.name;
	if (account.username !== null) return account.username;
	return account.platformId;
}

/** LinkedIn's mark before the account's line; the other platforms go by their name alone. */
function PlatformMark({ platform }: { platform: Platform }) {
	if (platform !== "linkedin") return null;
	return <LinkedinIcon className="size-3.5 shrink-0" />;
}

/**
 * The account's platform and the keys reaching it, by name, oldest first; "reached by no key"
 * once none does.
 *
 *   linkedin, [Acme, Agency] → "LinkedIn · Acme, Agency"
 *   linkedin, []             → "LinkedIn · reached by no key"
 */
export function reachText(account: PubloraAccount, keys: Loaded<PubloraKey[]>): string {
	const platformName = PLATFORM_NAMES[account.platform];
	if (account.keyIds.length === 0) return `${platformName} · reached by no key`;
	if (keys.state !== "ready") return platformName;
	const keyNames = account.keyIds.flatMap((keyId) =>
		keys.data.filter((key) => key.id === keyId).map((key) => key.name),
	);
	return `${platformName} · ${keyNames.join(", ")}`;
}

/** A warning, on an account Publora says must be connected again; it opens Publora. */
function Reconnect({ account }: { account: PubloraAccount }) {
	if (account.connectionStatus !== "reconnect_required") return null;
	return (
		<button
			type="button"
			onClick={() => toastFailure(api.openLink(PUBLORA))}
			className="flex shrink-0 cursor-pointer items-center gap-1.5 rounded-sm px-2 py-1 text-body-sm text-warning-deep hover:bg-warning-soft"
		>
			<TriangleAlert aria-hidden="true" className="size-3.5" />
			Reconnect on Publora
		</button>
	);
}

/**
 * Whose the account is, as a menu: nobody yet, the org, or a member; nothing until the members
 * load. Optimistic (saved.ts): the owner picked shows at once and holds until the accounts load
 * again; a refusal toasts, and the reload puts back whose it was.
 */
function AccountOwner({
	account,
	members,
	onChanged,
}: {
	account: PubloraAccount;
	members: Loaded<Member[]>;
	onChanged: () => Promise<void>;
}) {
	const [shownOwner, pickOwner] = useSaved({
		saved: optionOf(account.owner),
		save: (picked) => api.setPubloraAccountOwner({ id: account.id, owner: ownerOf(picked) }),
		reload: onChanged,
	});
	if (members.state !== "ready") return null;
	return (
		<Menu
			aria-label={`Whose ${accountName(account)} is`}
			value={shownOwner}
			options={ownerOptions(members.data)}
			onChange={pickOwner}
		/>
	);
}

import type { OrgId } from "@xsocial/common";
import { createContext, useContext } from "react";

import { type AccountStanding, api, type Member } from "@/api";
import { TOPICS, type Topic } from "@/changes";
import { useCommand } from "@/hooks/command";

// The org's members, loaded once for the whole window (app.tsx, `Workspace`) and loaded again
// only when they change ("members": one joined, left, renamed themselves or set a picture), for
// what shows a member by their id alone, with no members of its own to look them up in: the
// discs of who has an item open (common/viewers.tsx), which presence names by id. An empty list
// while they load, or with no org.

export const DirectoryContext = createContext<Member[]>([]);

// The org's members, as the window last loaded them.
export function useDirectory(): Member[] {
	return useContext(DirectoryContext);
}

// The members of the org `account` works in, loaded and kept loaded: none while they load, fail
// to, or there is no org.
export function useLoadedDirectory(account: AccountStanding): Member[] {
	const org = orgOf(account);
	const [members] = useCommand(() => membersOf(org), keyOf(org), { unshown: NOT_MEMBERS });
	if (members.state !== "ready") return [];
	return members.data;
}

// Every topic but the members': what leaves the directory as it is ("everything" still loads it
// again: changes.ts, `skipped`, never leaves that alone).
const NOT_MEMBERS: readonly Topic[] = TOPICS.filter((topic) => topic !== "members");

// The org this device works in; null while signed out, out of reach, or in none.
function orgOf(account: AccountStanding): OrgId | null {
	if (account.state !== "signed-in") return null;
	return account.org;
}

// The org's members; none while there is no org to have them.
async function membersOf(org: OrgId | null): Promise<Member[]> {
	if (org === null) return [];
	return api.orgMembers(org);
}

// The load's key: the org, or "none".
function keyOf(org: string | null): string {
	if (org === null) return "none";
	return org;
}

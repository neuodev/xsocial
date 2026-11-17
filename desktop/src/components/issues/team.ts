import type { OrgId, UserId } from "@xsocial/common";
import { createContext, useContext } from "react";

import { type AccountStanding, api, type Member } from "@/api";
import { ACCOUNT_TOPICS } from "@/changes";
import type { Team } from "@/components/issues/people";
import { type Loaded, useCommand } from "@/hooks/command";

// What every issue's row, page and dialog picks from (people.ts, `Team`): the org's members and
// labels and who is asking, loaded once by a screen and reloaded as they change. Work loads it
// from the account it is given (`useTeam`); Content's Ideas board, which shows who is on its
// ideas' issues, loads the account too (`useOwnTeam`) and hands the team down (`TeamContext`).

// Who is signed in, and the org they work in; null while signed out or out of reach.
export function signedOf(account: AccountStanding): { me: UserId; org: OrgId | null } | null {
	if (account.state !== "signed-in") return null;
	return { me: account.user.id, org: account.org };
}

// The members and labels, and who is asking, of the account `account` is.
export function useTeam(account: AccountStanding): Loaded<Team> {
	const signed = signedOf(account);
	const org = signed === null ? null : signed.org;
	const me = signed === null ? null : signed.me;
	const [members] = useCommand(() => membersOf(org), keyOf(org), { topics: ["members"] });
	const [labels] = useCommand(api.issueLabels, "", { topics: ["issue-labels"] });
	if (members.state !== "ready") return members;
	if (labels.state !== "ready") return labels;
	return { state: "ready", data: { members: members.data, labels: labels.data, me } };
}

// The team of the account signed in on this device, read here, for a screen not given it.
export function useOwnTeam(): Loaded<Team> {
	const [account] = useCommand(api.account, "", { topics: ACCOUNT_TOPICS, quiet: true });
	return useTeam(account.state === "ready" ? account.data : SIGNED_OUT);
}

// No one signed in yet: what the account is while it loads.
const SIGNED_OUT: AccountStanding = { state: "signed-out" };

// The team of the screen a component is on, once loaded; null before, or outside one.
export const TeamContext = createContext<Team | null>(null);

export function useTeamContext(): Team | null {
	return useContext(TeamContext);
}

// The team, once loaded; null before.
export function loadedTeam(team: Loaded<Team>): Team | null {
	if (team.state !== "ready") return null;
	return team.data;
}

// The org's members; none while there is no org to have them.
async function membersOf(org: OrgId | null): Promise<Member[]> {
	if (org === null) return [];
	return api.orgMembers(org);
}

// The members' load's key: the org, or "none".
function keyOf(org: string | null): string {
	if (org === null) return "none";
	return org;
}

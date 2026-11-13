import type { UserId } from "@xsocial/common";

import type { IssueLabel, Member } from "@/api";

// What every issue's row, page and dialog picks from: the org's members and labels, and the
// member asking (null while unknown), loaded once by the screen (issues.tsx).
export type Team = { members: Member[]; labels: IssueLabel[]; me: UserId | null };

// What a member is called wherever the window names them: the name they gave themselves in
// Account ("Jane Doe"; their email's part before the @ until they do); "someone" for one who
// left the org, so no longer among its members.
//
//   Jane Doe → "Jane Doe"; null → "someone"
export function nameOf(member: Member | null): string {
	if (member === null) return "someone";
	return member.name;
}

// The member `id` is, among `members`; null for one not among them (they left the org).
export function memberOf(members: Member[], id: string | null): Member | null {
	if (id === null) return null;
	return members.find((member) => member.userId === id) ?? null;
}

// The members, the one asking first (Linear's "Assign to me" sits on top), the rest by name.
//
//   me Omar, [Jane, Omar, Lina] → [Omar, Jane, Lina]
export function ordered(members: Member[], me: UserId | null): Member[] {
	const byName = [...members].sort((a, b) => a.name.localeCompare(b.name));
	const mine = byName.filter((member) => member.userId === me);
	const others = byName.filter((member) => member.userId !== me);
	return [...mine, ...others];
}

import type { IssueLabel, Member } from "@/api";

// What every issue's row, peek and dialog picks from: the org's members and labels, and the
// member asking (null while unknown), loaded once by the screen (issues.tsx).
export type Team = { members: Member[]; labels: IssueLabel[]; me: string | null };

// The org's members as an issue names them. The app knows a member by their email alone, so
// their name is its part before the @, as a mention would say it.
//
//   "jane@acme.com" → "jane"; "omar.ali@acme.com" → "omar.ali"; "nobody" → "nobody"
export function nameOf(email: string): string {
	const at = email.indexOf("@");
	if (at <= 0) return email;
	return email.slice(0, at);
}

// The member `id` is, among `members`; null for one not among them (they left the org).
export function memberOf(members: Member[], id: string | null): Member | null {
	if (id === null) return null;
	return members.find((member) => member.userId === id) ?? null;
}

// The members, the one asking first (Linear's "Assign to me" sits on top), the rest by name.
//
//   me omar, [jane, omar, lina] → [omar, jane, lina]
export function ordered(members: Member[], me: string | null): Member[] {
	const byName = [...members].sort((a, b) => nameOf(a.email).localeCompare(nameOf(b.email)));
	const mine = byName.filter((member) => member.userId === me);
	const others = byName.filter((member) => member.userId !== me);
	return [...mine, ...others];
}

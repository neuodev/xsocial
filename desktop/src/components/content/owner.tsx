import { Menu } from "@xsocial/ui";

import { api, attempt, type Channel, type Member, type Owner } from "@/api";
import { connectionName } from "@/components/common/connection";
import type { Loaded } from "@/hooks/command";

// Whose a channel is, at the end of its row on Channels, as a ghost pill naming its owner: the
// org (its own page: posts there are the org's, as "we") or a member (their own account: posts
// there are theirs, in their voice), or nobody yet. Picked, the channel is that one's; the API
// says who may (an admin any; a member only takes a channel nobody has, or lets theirs go), and a
// refusal shows as a toast. The agent writes for a channel in its owner's voice.
//
//   (JM)  Jane Mock   @jane-mock          1,234 followers   (jane@acme.com ▾)
export function ChannelOwner({
	channel,
	members,
	onChanged,
}: {
	channel: Channel;
	members: Loaded<Member[]>;
	onChanged: () => void;
}) {
	if (members.state !== "ready") return null;

	async function change(value: string) {
		const owner = ownerOf(value);
		if (await attempt(() => api.setChannelOwner({ channel: channel.platformId, owner }))) {
			onChanged();
		}
	}

	return (
		<Menu
			aria-label={`Whose ${connectionName(channel)} is`}
			value={optionOf(channel.owner)}
			options={ownerOptions(members.data)}
			onChange={change}
		/>
	);
}

// The menu's options: nobody yet, the org, then each member by email, in the order they joined.
//
//   jane@acme.com, omar@acme.com → Nobody yet, The org, jane@acme.com, omar@acme.com
export function ownerOptions(members: Member[]): { value: string; label: string }[] {
	return [
		{ value: NOBODY, label: "Nobody yet" },
		{ value: ORG, label: "The org" },
		...members.map((member) => ({ value: `${MEMBER}${member.userId}`, label: member.email })),
	];
}

const NOBODY = "";
const ORG = "org";
const MEMBER = "member:";

// A channel's owner as the menu's value, and back.
//
// | owner                          | value        |
// | ------------------------------ | ------------ |
// | null                           | ""           |
// | { kind: "org" }                | "org"        |
// | { kind: "member", memberId: u1 } | "member:u1" |
export function optionOf(owner: Owner | null): string {
	if (owner === null) return NOBODY;
	if (owner.kind === "org") return ORG;
	return `${MEMBER}${owner.memberId}`;
}

export function ownerOf(value: string): Owner | null {
	if (value === ORG) return { kind: "org" };
	if (value.startsWith(MEMBER)) return { kind: "member", memberId: value.slice(MEMBER.length) };
	return null;
}

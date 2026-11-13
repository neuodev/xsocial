import { Menu } from "@xsocial/ui";

import { api, type Channel, type Member, type Owner } from "@/api";
import { connectionName } from "@/components/common/connection";
import type { Loaded } from "@/hooks/command";
import { useSaved } from "@/hooks/optimistic/saved";

// Whose a channel is, at the end of its row on Channels, as a ghost pill naming its owner: the
// org (its own page: posts there are the org's, as "we") or a member (their own account: posts
// there are theirs, in their voice), or nobody yet. Picked, the channel is that one's; the API
// says who may (an admin any; a member only takes a channel nobody has, or lets theirs go), and a
// refusal shows as a toast. The agent writes for a channel in its owner's voice.
//
//   (JM)  Jane Mock   @jane-mock          1,234 followers   (Jane Doe ▾)
export function ChannelOwner({
	channel,
	members,
	onChanged,
}: {
	channel: Channel;
	members: Loaded<Member[]>;
	// Loads the channels again, settling once it has: what a change holds out for.
	onChanged: () => Promise<void>;
}) {
	if (members.state !== "ready") return null;
	return <OwnerMenu channel={channel} members={members.data} reload={onChanged} />;
}

// The menu, once the members are loaded. Optimistic (hooks/optimistic/saved.ts): the owner picked shows
// at once and holds until the channels load again; a refusal toasts and the reload puts back
// whose it was.
function OwnerMenu({
	channel,
	members,
	reload,
}: {
	channel: Channel;
	members: Member[];
	reload: () => Promise<void>;
}) {
	const [shown, change] = useSaved({
		saved: optionOf(channel.owner),
		save: (value) => api.setChannelOwner({ channel: channel.platformId, owner: ownerOf(value) }),
		reload,
	});
	return (
		<Menu
			aria-label={`Whose ${connectionName(channel)} is`}
			value={shown}
			options={ownerOptions(members)}
			onChange={change}
		/>
	);
}

// The menu's options: nobody yet, the org, then each member by name, in the order they joined.
//
//   Jane Doe, Omar Ali → Nobody yet, The org, Jane Doe, Omar Ali
export function ownerOptions(members: Member[]): { value: string; label: string }[] {
	return [
		{ value: NOBODY, label: "Nobody yet" },
		{ value: ORG, label: "The org" },
		...members.map((member) => ({ value: `${MEMBER}${member.userId}`, label: member.name })),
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

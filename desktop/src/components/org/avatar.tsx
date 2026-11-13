import { Avatar } from "@xsocial/ui";

import { type Member, pictureOf } from "@/api";

// A member of the org, as their disc shows them wherever they appear (an issue's assignee, a
// comment's writer, the org's members): their picture, or their name's initials on their own
// colour, picked by their id so it stays theirs (@xsocial/ui's `Avatar`); a "?" for one who left
// the org.
//
//   (j)  jane's issue row, `xs`        (JD)  the org's members, `sm`, or Jane's picture
export function MemberAvatar({
	member,
	size,
}: {
	member: Member | null;
	size: "xs" | "sm" | "md";
}) {
	if (member === null) return <Avatar label="?" url={null} size={size} tint="" />;
	const url = pictureOf({ id: member.userId, pictureAt: member.pictureAt });
	return <Avatar label={member.name} url={url} size={size} tint={member.userId} />;
}

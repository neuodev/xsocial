import type { Response } from "@xsocial/common";
import { ago, Clamped, REACTION_LOOKS } from "@xsocial/ui";
import { Reply, SmilePlus } from "lucide-react";

// What people did in answer to one of the user's comments, as LinkedIn's notifications told the
// extension, the earliest first, under the comment, one line each:
//
//   👍 Ahmed Nagib liked it
//      Your lead · yesterday
//   ↩ Ahmed Nagib replied
//      "Thanks! It was planned from the start…"
//      Your lead · yesterday
//
// Their times are as near as the notification said ("1d").
export function Responses({ responses }: { responses: Response[] }) {
	if (responses.length === 0) return null;
	return (
		<ul className="flex flex-col gap-2 border-hairline border-s-2 ps-3">
			{responses.map((response) => (
				<ResponseItem key={response.id} response={response} />
			))}
		</ul>
	);
}

function ResponseItem({ response }: { response: Response }) {
	return (
		<li className="flex items-start gap-2">
			<ResponseIcon response={response} />
			<div className="flex min-w-0 flex-1 flex-col gap-1">
				<span className="text-body-sm text-ink">
					<bdi>{response.by.name}</bdi> {did(response)}
				</span>
				<ReplyText response={response} />
				<span className="text-body-sm text-mute">
					{whose(response.byLead)}
					{ago(response.madeAt, Date.now())}
				</span>
			</div>
		</li>
	);
}

// What they did, after their name:
//
//   reaction like       → "liked it"
//   reaction insightful → "reacted with Insightful"
//   reaction null       → "reacted"
//   reply               → "replied"
function did(response: Response): string {
	if (response.part === "reply") return "replied";
	if (response.reaction === null) return "reacted";
	if (response.reaction === "like") return "liked it";
	return `reacted with ${REACTION_LOOKS[response.reaction].label}`;
}

function ResponseIcon({ response }: { response: Response }) {
	const className = "mt-0.5 size-4 shrink-0 text-mute";
	if (response.part === "reply") return <Reply aria-hidden="true" className={className} />;
	if (response.reaction === null) return <SmilePlus aria-hidden="true" className={className} />;
	const { Icon } = REACTION_LOOKS[response.reaction];
	return <Icon aria-hidden="true" className={className} />;
}

function ReplyText({ response }: { response: Response }) {
	if (response.part !== "reply") return null;
	return <Clamped text={response.text} lines={3} className="text-body-md text-ink" />;
}

// "Your lead · " before the time of a response the lead made; nothing for anyone else's.
function whose(byLead: boolean): string {
	if (!byLead) return "";
	return "Your lead · ";
}

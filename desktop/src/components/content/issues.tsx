import { type Choice, IconButton, Property } from "@xsocial/ui";
import { Link2, Plus, X } from "lucide-react";

import { api, attempt, type Idea, type IssueFilter, type LinkedIssue, type Member } from "@/api";
import { summary } from "@/components/content/board";
import { OPEN_STATUSES } from "@/components/issues/grouping";
import { StatusIcon } from "@/components/issues/icons";
import { memberOf, nameOf } from "@/components/issues/people";
import { Card } from "@/components/issues/sidebar";
import { useTeamContext } from "@/components/issues/team";
import { MemberAvatar } from "@/components/org/avatar";
import { useCommand } from "@/hooks/command";
import { request } from "@/showing";
import { toastDone } from "@/toasts";

// The issues that carry an idea out (docs/issues.md, §5.2), as Content shows them: on the idea's
// card, who is on it and how far (`IssueBadges`); on its page, each opening in Work, with ways to
// make one from the idea, link one, or unlink one (`IdeaIssues`). An issue opens on its page,
// from Work › All issues (showing.ts).

// The longest title an issue takes, as the API allows.
const MAX_TITLE = 255;

// An idea card's issues, in its footer's row beside its tags: each one's status and number as a
// pill shaped as a tag's, and who has it right after it. Laid out by the row it is put in.
//
//   (◔ #42) j  (○ #43)  (Hiring)                  Oct 20
export function IssueBadges({ issues }: { issues: LinkedIssue[] }) {
	return issues.map((issue) => <Badge key={issue.id} issue={issue} />);
}

function Badge({ issue }: { issue: LinkedIssue }) {
	return (
		<span title={`#${issue.number} ${issue.title}`} className="flex items-center gap-1">
			<span className="flex items-center gap-1 rounded-full bg-hairline py-0.5 ps-1.5 pe-2 text-eyebrow text-body tabular-nums">
				<StatusIcon status={issue.status} />#{issue.number}
			</span>
			<Who assigneeId={issue.assigneeId} />
		</span>
	);
}

// The initial of who has it; nothing for no one, or before the team loads.
function Who({ assigneeId }: { assigneeId: string | null }) {
	const team = useTeamContext();
	if (team === null) return null;
	const member = memberOf(team.members, assigneeId);
	if (member === null) return null;
	return <MemberAvatar member={member} size="xs" />;
}

// An idea's issues, a card of its page's sidebar (components/issues/sidebar.tsx), Linear's linked
// issues: each a row opening it in Work, who has it at its end, unlink on hover; "+" makes one
// from the idea's first line, linked to it; the link picks one of the org's open issues.
//
//   ┌ Issues ────────────────────────── (+) (🔗) ┐
//   │ ◔ #42 Draft the hiring post        (j)  × │
//   └────────────────────────────────────────────┘
export function IdeaIssues({ idea }: { idea: Idea }) {
	return (
		<Card
			title="Issues"
			actions={
				<>
					<CreateIssue idea={idea} />
					<LinkIssue idea={idea} />
				</>
			}
		>
			<IssueLines idea={idea} />
		</Card>
	);
}

// The issues' rows; a line saying so for none.
function IssueLines({ idea }: { idea: Idea }) {
	if (idea.issues.length === 0) {
		return <p className="px-2 pb-1 text-body-sm text-mute">No issue carries it out yet.</p>;
	}
	return (
		<ul className="flex flex-col">
			{idea.issues.map((issue) => (
				<IssueLine key={issue.id} issue={issue} idea={idea.id} />
			))}
		</ul>
	);
}

function IssueLine({ issue, idea }: { issue: LinkedIssue; idea: string }) {
	const team = useTeamContext();
	const member = team === null ? null : memberOf(team.members, issue.assigneeId);
	return (
		<li className="group/issue flex h-8 items-center gap-2 rounded-sm px-2 hover:bg-hairline-soft">
			<button
				type="button"
				title={`#${issue.number} ${issue.title}`}
				onClick={() => request({ kind: "issue", id: issue.id, page: "all" })}
				className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 text-start"
			>
				<StatusIcon status={issue.status} />
				<span className="shrink-0 text-body-sm text-mute tabular-nums">#{issue.number}</span>
				<span dir="auto" className="truncate text-body-sm text-ink">
					{issue.title}
				</span>
			</button>
			<Assignee member={member} />
			<span className="opacity-0 transition-opacity group-focus-within/issue:opacity-100 group-hover/issue:opacity-100">
				<IconButton
					label="Unlink this issue"
					size="sm"
					icon={<X aria-hidden="true" className="size-3.5" />}
					onClick={() => attempt(() => unlink(issue.id, idea))}
				/>
			</span>
		</li>
	);
}

// Who has it, their disc, named on hover; nothing for no one.
function Assignee({ member }: { member: Member | null }) {
	if (member === null) return null;
	return (
		<span title={nameOf(member.email)} className="flex shrink-0">
			<MemberAvatar member={member} size="xs" />
		</span>
	);
}

// Makes an issue from the idea, its title the idea's first line, linked to it, ready to do; said
// in a toast ("#42 created"), the idea's page showing it as it reloads.
function CreateIssue({ idea }: { idea: Idea }) {
	async function create() {
		const title = summary(idea.body).slice(0, MAX_TITLE);
		await attempt(async () => {
			const issue = await api.addIssue({
				title,
				description: null,
				status: "todo",
				priority: "none",
				assigneeId: null,
				dueOn: null,
				labelIds: [],
				parentId: null,
				projectId: null,
				ideaIds: [idea.id],
			});
			toastDone(`#${issue.number} created`);
		});
	}
	return (
		<IconButton
			label="Create an issue from this idea"
			hint="Its title is the idea's first line; it starts as todo, linked to the idea."
			size="sm"
			icon={<Plus aria-hidden="true" className="size-3.5" />}
			onClick={create}
		/>
	);
}

// The org's open issues a link is picked from.
const OPEN_ISSUES: IssueFilter = {
	statuses: OPEN_STATUSES,
	priorities: [],
	assignee: null,
	label: null,
	parent: null,
	project: null,
	search: null,
};

// Links one of the org's open issues (the first page of them) not linked yet.
function LinkIssue({ idea }: { idea: Idea }) {
	const [open] = useCommand(() => api.issues(OPEN_ISSUES, null), "open-issues");
	const listed = open.state === "ready" ? open.data.items : [];
	const linked = idea.issues.map((issue) => issue.id);
	const choices: Choice[] = listed
		.filter((issue) => !linked.includes(issue.id))
		.map((issue) => ({
			value: issue.id,
			label: `#${issue.number} ${issue.title}`,
			icon: <StatusIcon status={issue.status} />,
		}));
	return (
		<Property
			aria-label="Link an issue"
			placeholder="Link an issue…"
			look="bare"
			choices={choices}
			value=""
			onChange={(id) => attempt(() => link(id, idea.id))}
			trigger={<Link2 aria-hidden="true" className="size-3.5" />}
		/>
	);
}

// Adds the idea to the issue's ideas, keeping those it has.
async function link(issue: string, idea: string) {
	const shown = await api.issue(issue);
	const ideaIds = [...shown.ideas.map((each) => each.id), idea];
	await api.updateIssue({ key: issue, change: { ideaIds } });
}

// Takes the idea off the issue's ideas, keeping the others.
async function unlink(issue: string, idea: string) {
	const shown = await api.issue(issue);
	const ideaIds = shown.ideas.map((each) => each.id).filter((id) => id !== idea);
	await api.updateIssue({ key: issue, change: { ideaIds } });
}

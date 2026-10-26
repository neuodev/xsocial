import { type Choice, IconButton, Property } from "@xsocial/ui";
import { Link2, Plus, X } from "lucide-react";

import { api, attempt, type Idea, type IssueFilter, type LinkedIssue, type Member } from "@/api";
import { summary } from "@/components/content/board";
import { OPEN_STATUSES } from "@/components/issues/grouping";
import { StatusIcon } from "@/components/issues/icons";
import { memberOf, nameOf } from "@/components/issues/people";
import { Initial } from "@/components/issues/pickers";
import { useTeamContext } from "@/components/issues/team";
import { useCommand } from "@/hooks/command";
import { request } from "@/showing";
import { toast } from "@/toasts";

// The issues that carry an idea out (docs/issues.md, §5.2), as Content shows them: on the idea's
// card, who is on it and how far (`IssueBadges`); in its peek, each opening in Tasks, with ways to
// make one from the idea, link one, or unlink one (`IdeaIssues`). An issue opens in its peek on
// Tasks › All issues (showing.ts).

// The longest title an issue takes, as the API allows.
const MAX_TITLE = 255;

// An idea card's issues, at its foot: each one's status and number, and who has it.
//
//   (◔ #42 j) (○ #43)
export function IssueBadges({ issues }: { issues: LinkedIssue[] }) {
	if (issues.length === 0) return null;
	return (
		<div className="flex flex-wrap gap-1">
			{issues.map((issue) => (
				<Badge key={issue.id} issue={issue} />
			))}
		</div>
	);
}

function Badge({ issue }: { issue: LinkedIssue }) {
	return (
		<span
			title={`#${issue.number} ${issue.title}`}
			className="flex h-6 items-center gap-1 rounded-full border border-hairline px-1.5 text-body-sm text-body tabular-nums"
		>
			<StatusIcon status={issue.status} />#{issue.number}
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
	return <Initial email={member.email} />;
}

// An idea's issues in its peek, Linear's linked issues: each a row opening it in Tasks, with
// unlink on hover; "+ Create issue" makes one from the idea's first line, linked to it; "Link
// issue" picks one of the org's open issues.
//
//   Issues                                 (+ Create issue) (🔗 Link issue)
//   ◔ #42 Draft the hiring post          (j) jane                     ×
export function IdeaIssues({ idea }: { idea: Idea }) {
	return (
		<section aria-label="Issues" className="flex flex-col gap-1.5">
			<header className="flex h-7 items-center gap-1.5">
				<h3 className="me-auto text-label-sm text-mute">Issues</h3>
				<CreateIssue idea={idea} />
				<LinkIssue idea={idea} />
			</header>
			<ul className="flex flex-col">
				{idea.issues.map((issue) => (
					<IssueLine key={issue.id} issue={issue} idea={idea.id} />
				))}
			</ul>
		</section>
	);
}

function IssueLine({ issue, idea }: { issue: LinkedIssue; idea: string }) {
	const team = useTeamContext();
	const member = team === null ? null : memberOf(team.members, issue.assigneeId);
	return (
		<li className="group/issue flex h-8 items-center gap-2 rounded-sm px-1 hover:bg-hairline-soft">
			<button
				type="button"
				onClick={() => request({ kind: "issue", id: issue.id, page: "all" })}
				className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 text-start"
			>
				<StatusIcon status={issue.status} />
				<span className="shrink-0 text-body-sm text-mute tabular-nums">#{issue.number}</span>
				<span dir="auto" className="truncate text-body-md text-ink">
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

function Assignee({ member }: { member: Member | null }) {
	if (member === null) return null;
	return (
		<span className="flex shrink-0 items-center gap-1.5 text-body-sm text-body">
			<Initial email={member.email} />
			{nameOf(member.email)}
		</span>
	);
}

// Makes an issue from the idea, its title the idea's first line, linked to it, ready to do; said
// in a toast ("#42 created"), the idea's peek showing it as the board reloads.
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
			toast(`#${issue.number} created`);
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

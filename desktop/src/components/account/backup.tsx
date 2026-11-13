import { Button, Notice } from "@xsocial/ui";
import { useEffect } from "react";

import {
	api,
	type Backup,
	type BackupOutcome,
	type BackupStatus,
	type BackupTable,
	type BackupWait,
	toastFailure,
} from "@/api";
import { Welcome } from "@/components/account/welcome";

// The only screen until this device's data is in the cloud (app.tsx, `Door`), once, after the
// update that brings the cloud. It starts the backup as it opens (src-tauri/src/backup.rs), which
// first lets what is under way finish, then copies the data, sends the copy and checks it; and
// shows where it is, and what was left out. A backup cut short resumes where it stopped. Once
// done, the app opens as before.
//
//               xsocial
//   ┌──────────────────────────────────────┐
//   │ Moving your data to the cloud        │
//   │ Xsocial now keeps your work in …     │
//   │ Sending activities · 120 of 2,480    │
//   │ ▬▬▬▬▬▬────────────────────────       │
//   │ Left out                             │
//   │ Blocked profiles: 1 · not a Link…    │
//   └──────────────────────────────────────┘
export function BackUpFirst({ backup }: { backup: Backup }) {
	useStart(backup.status);
	return (
		<Welcome
			title="Moving your data to the cloud"
			help="Xsocial now keeps your work in the cloud, with your org. What is on this computer is copied there once; nothing here is changed or deleted."
		>
			<Where status={backup.status} />
			<LeftOut tables={backup.tables} />
		</Welcome>
	);
}

// Starts the backup as the screen opens, unless it is under way or has failed (then the user
// tries again). Starting it twice does nothing: the native side runs one at a time.
function useStart(status: BackupStatus) {
	useEffect(() => {
		if (status.state === "needed") toastFailure(api.backUp());
	}, [status.state]);
}

// Where the backup is, in a line, with a bar while it sends a table.
function Where({ status }: { status: BackupStatus }) {
	if (status.state === "failed") return <Failed reason={status.reason} />;
	if (status.state === "sending")
		return <Sending table={status.table} sent={status.sent} total={status.total} />;
	if (status.state === "waiting")
		return <Line text={`Waiting for ${waits(status.on)} to finish first.`} />;
	if (status.state === "checking")
		return <Line text={`Checking ${TABLES[status.table].toLowerCase()} arrived.`} />;
	if (status.state === "copying") return <Line text="Copying your data on this computer." />;
	if (status.state === "done") return <Line text="Done. Opening Xsocial." />;
	return <Line text="Starting." />;
}

function Line({ text }: { text: string }) {
	return (
		<p className="text-body-md text-body" aria-live="polite">
			{text}
		</p>
	);
}

//   Sending activities · 120 of 2,480
//   ▬▬▬▬▬▬────────────────────────
function Sending({ table, sent, total }: { table: BackupTable; sent: number; total: number }) {
	const done = total === 0 ? 1 : Math.min(sent / total, 1);
	return (
		<div className="flex flex-col gap-2">
			<Line text={`Sending ${TABLES[table].toLowerCase()} · ${count(sent)} of ${count(total)}`} />
			<div
				role="progressbar"
				aria-label={`Sending ${TABLES[table].toLowerCase()}`}
				aria-valuemin={0}
				aria-valuemax={total}
				aria-valuenow={sent}
				className="h-1 w-full rounded-full bg-hairline"
			>
				<div className="h-1 rounded-full bg-ink" style={{ width: `${done * 100}%` }} />
			</div>
		</div>
	);
}

// The backup stopped, with why; trying again resumes where it stopped.
function Failed({ reason }: { reason: string }) {
	return (
		<>
			<Notice tone="warning" title="The backup stopped">
				{reason}
			</Notice>
			<div>
				<Button variant="primary" onClick={() => toastFailure(api.backUp())}>
					Try again
				</Button>
			</div>
		</>
	);
}

// The tables with rows left out, each with how many and the first reason; nothing when none
// was.
function LeftOut({ tables }: { tables: BackupOutcome[] }) {
	const left = tables.filter((table) => table.skipped.length > 0);
	if (left.length === 0) return null;
	return (
		<div className="flex flex-col gap-1 border-hairline-soft border-t pt-4">
			<p className="text-label-sm text-ink">Left out</p>
			{left.map((table) => (
				<Skipped key={table.table} outcome={table} />
			))}
		</div>
	);
}

//   Blocked profiles: 1 · not a LinkedIn profile: https://example.com/jane
function Skipped({ outcome }: { outcome: BackupOutcome }) {
	const first = outcome.skipped.at(0);
	if (!first) return null;
	return (
		<p className="text-body-sm text-mute">
			{TABLES[outcome.table]}: {count(outcome.skipped.length)} · {first.reason}
		</p>
	);
}

// The work a backup waits for, in words: "the run collecting your leads' activity and Claude
// finishing a proposal".
function waits(on: BackupWait[]): string {
	const words = on.map((wait) => WAITS[wait]);
	if (words.length < 2) return words.join("");
	return `${words.slice(0, -1).join(", ")} and ${words.at(-1)}`;
}

const WAITS: Record<BackupWait, string> = {
	run: "the run collecting your leads' activity",
	writer: "Claude finishing a proposal",
	chat: "Claude finishing an answer in a chat",
};

const TABLES: Record<BackupTable, string> = {
	leads: "Leads",
	blocklist: "Blocked profiles",
	tags: "Tags",
	notes: "Notes",
	runs: "Runs",
	scrapes: "Checks",
	usage: "Usage",
	researches: "Research",
	activities: "Activities",
	"activity-tags": "Activities' tags",
	proposals: "Proposals",
	choices: "Proposed comments",
	transcripts: "How Claude wrote them",
	engagements: "Engagements",
	schedules: "Schedules",
	responses: "Responses",
	"profile-views": "Profile views",
	refs: "Refs",
	chats: "Chats",
	messages: "Messages",
	"message-images": "Images in chats",
	links: "Saved pages",
	files: "Uploaded files",
};

// A count as the window writes one: 2480 → "2,480".
function count(value: number): string {
	return value.toLocaleString("en-US");
}

import { Button } from "@xsocial/ui";
import { Download } from "lucide-react";
import { useState } from "react";

import { api, attempt } from "@/api";
import { Row } from "@/components/settings/card";
import { toast } from "@/toasts";

// The app's log (src-tauri/src/logs.rs): what went wrong on this computer in the last week, such
// as calls to Xsocial's server that failed, exported to share when reporting a problem. Export
// opens the save dialog, named for today; saved, the file shows in Finder and a toast says how
// much it holds. The agent reads the same log (get_logs).
//
//   Logs                                                       (⤓ Export…)
//   What went wrong on this computer in the last week, …
export function Logs() {
	const [exporting, setExporting] = useState(false);

	async function exportLogs() {
		setExporting(true);
		await attempt(async () => {
			const saved = await api.exportLogs();
			if (saved !== null) toast(savedOf(saved));
		});
		setExporting(false);
	}

	return (
		<Row
			label="Logs"
			help="What went wrong on this computer in the last week, such as calls to Xsocial's server that failed. Export it to share when you report a problem."
		>
			<Button
				variant="ghost"
				busy={exporting}
				onClick={exportLogs}
				className="flex items-center gap-1.5"
			>
				<Download aria-hidden="true" className="size-4" />
				Export…
			</Button>
		</Row>
	);
}

// What the toast says once the log is saved: how many entries, and the file's name.
//
//   12, ".../Xsocial logs 2026-10-26.jsonl" → "Saved 12 entries to Xsocial logs 2026-10-26.jsonl."
//   1                                       → "Saved 1 entry to …"
//   0                                       → "Saved the log to …: nothing went wrong this week."
export function savedOf(saved: { path: string; entries: number }): string {
	const name = saved.path.split(/[/\\]/).at(-1) ?? saved.path;
	if (saved.entries === 0) return `Saved the log to ${name}: nothing went wrong this week.`;
	const entries = saved.entries === 1 ? "1 entry" : `${saved.entries} entries`;
	return `Saved ${entries} to ${name}.`;
}

import { safeAsync } from "@xsocial/common";
import { Button, Notice, Skeleton } from "@xsocial/ui";
import { useCallback, useEffect, useState } from "react";

import { clearLogs, countLogs, readLogs, requestFlush, toJsonLines } from "@/log";

// What the extension's service worker did, as its log keeps it (log.ts), for the user to send
// when something did not work: how many entries are kept, then Export, which downloads them as
// one file (JSON Lines), and Clear, which empties the log. The service worker writes what it
// still holds first, so the export ends with what it just did.
//
//   Logs
//   1,284 entries from the last week.      [Export] [Clear]
export function Logs() {
	const [count, setCount] = useState<number | null>(null);
	const [error, setError] = useState<string | null>(null);

	const refresh = useCallback(async () => {
		await requestFlush();
		const counted = await safeAsync(countLogs);
		if (counted.errored()) return setError(counted.error().message);
		setCount(counted.unwrap());
	}, []);

	useEffect(() => {
		void refresh();
	}, [refresh]);

	async function exportLogs() {
		await requestFlush();
		const entries = await safeAsync(readLogs);
		if (entries.errored()) return setError(entries.error().message);
		download(toJsonLines(entries.unwrap()));
		await refresh();
	}

	async function clear() {
		const cleared = await safeAsync(clearLogs);
		if (cleared.errored()) return setError(cleared.error().message);
		await refresh();
	}

	return (
		<div className="flex flex-col gap-3">
			<div>
				<p className="text-label-sm text-ink">Logs</p>
				<p className="text-body-sm text-mute">
					Everything the extension does on LinkedIn, kept for a week, to send when something did not
					work.
				</p>
			</div>
			<div className="flex items-center gap-2">
				<Count count={count} />
				<Button variant="ghost" onClick={exportLogs}>
					Export
				</Button>
				<Button variant="ghost" onClick={clear}>
					Clear
				</Button>
			</div>
			<Failure error={error} />
		</div>
	);
}

function Count({ count }: { count: number | null }) {
	if (count === null) return <Skeleton className="h-4 w-32 flex-1" label="Counting the log" />;
	return <p className="flex-1 text-body-sm text-mute">{entries(count)}</p>;
}

// "1 entry", "1,284 entries".
function entries(count: number): string {
	if (count === 1) return "1 entry";
	return `${count.toLocaleString()} entries`;
}

function Failure({ error }: { error: string | null }) {
	if (error === null) return null;
	return (
		<Notice tone="warning" title="Could not read the log">
			{error}
		</Notice>
	);
}

// Downloads the log as a file named for when it was taken: "xsocial-logs-2026-10-14T19-55.jsonl".
function download(text: string) {
	const url = URL.createObjectURL(new Blob([text], { type: "application/x-ndjson" }));
	const anchor = document.createElement("a");
	anchor.href = url;
	anchor.download = `xsocial-logs-${new Date().toISOString().slice(0, 16).replace(":", "-")}.jsonl`;
	anchor.click();
	URL.revokeObjectURL(url);
}

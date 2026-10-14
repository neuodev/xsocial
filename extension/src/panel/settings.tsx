import { Button, Skeleton, Switch } from "@xsocial/ui";
import { useEffect, useState } from "react";

import { Blocklist } from "@/panel/blocklist";
import { Logs } from "@/panel/logs";
import { loadSettings, saveSettings, type Settings as Values, watchSettings } from "@/settings";

// The settings stored for this copy of the extension (settings.ts), kept current when they
// change elsewhere (another window's panel); null until first read. `change` saves at once.
function useSettings() {
	const [settings, setSettings] = useState<Values | null>(null);

	useEffect(() => {
		let current = true;
		void loadSettings().then((loaded) => {
			if (current) setSettings(loaded);
		});
		const stop = watchSettings(setSettings);
		return () => {
			current = false;
			stop();
		};
	}, []);

	const change = (next: Values) => {
		setSettings(next);
		void saveSettings(next);
	};

	return { settings, change };
}

// The panel's settings page, opened from the gear in its header: adding as you visit, the
// blocklist, which the desktop app keeps, and the extension's log, to export. `close` goes back
// to the page.
export function Settings({ close }: { close: () => void }) {
	const { settings, change } = useSettings();
	return (
		<div className="flex flex-col gap-4">
			<div className="flex items-center justify-between">
				<h1 className="text-heading-md text-ink">Settings</h1>
				<Button variant="ghost" onClick={close}>
					Done
				</Button>
			</div>
			<div className="rounded-md border border-hairline bg-canvas-elevated p-4">
				<AutoAdd settings={settings} change={change} />
			</div>
			<div className="rounded-md border border-hairline bg-canvas-elevated p-4">
				<Blocklist />
			</div>
			<div className="rounded-md border border-hairline bg-canvas-elevated p-4">
				<Logs />
			</div>
		</div>
	);
}

type AutoAddProps = { settings: Values | null; change: (next: Values) => void };

// Adding leads without a click, as you open their pages (visit.ts).
function AutoAdd({ settings, change }: AutoAddProps) {
	if (!settings) return <Skeleton className="h-10 w-full" label="Reading your settings" />;
	return (
		<div className="flex items-start gap-3">
			<div className="flex-1">
				<p className="text-label-sm text-ink">Add leads as you visit them</p>
				<p className="text-body-sm text-mute">
					Every LinkedIn profile and Apollo person you open becomes a lead, without opening this
					panel. Someone you removed is added back when you visit them again.
				</p>
			</div>
			<Switch
				checked={settings.autoAdd}
				onChange={(autoAdd) => change({ ...settings, autoAdd })}
				label="Add leads as you visit them"
			/>
		</div>
	);
}

import { Pill } from "@xsocial/ui";
import { useState } from "react";

import { Group, Row } from "@/components/settings/card";
import { MAX, MIN, PRESETS, setSize, useSize } from "@/size";
import { setTheme, THEMES, type Theme, useTheme } from "@/theme";

const LABELS: Record<Theme, string> = {
	system: "System",
	light: "Light",
	dark: "Dark",
};

// How the window looks, as the Interface group: its theme, and the size of its text, each a row
// with its pills on the right. Each choice applies at once and holds for the next launch.
//
//   Interface
//   ┌──────────────────────────────────────────────────────────────┐
//   │ Theme                               (System) (Light) (Dark)  │
//   │ Light, dark, or the same as your computer.                    │
//   ├──────────────────────────────────────────────────────────────┤
//   │ Text size                          (14) (16) (18) (Custom)   │
//   └──────────────────────────────────────────────────────────────┘
export function Appearance() {
	return (
		<Group title="Interface">
			<Row label="Theme" help="Light, dark, or the same as your computer.">
				<Themes />
			</Row>
			<Row label="Text size" help="How big the window's text is, in pixels.">
				<TextSize />
			</Row>
		</Group>
	);
}

// The theme as pills like the feed's filters: light, dark, or the computer's.
function Themes() {
	const theme = useTheme();
	return (
		<fieldset className="flex gap-2">
			<legend className="sr-only">Theme</legend>
			{THEMES.map((item) => (
				<Pill
					key={item}
					label={LABELS[item]}
					active={item === theme}
					onClick={() => setTheme(item)}
				/>
			))}
		</fieldset>
	);
}

// The size of body text: 14, 16 or 18 pixels, or a custom one typed in. Custom is active for a
// saved size that is no preset (e.g. 15), and once picked, until a preset is.
function TextSize() {
	const size = useSize();
	const [picking, setPicking] = useState(false);
	const custom = picking || !PRESETS.some((preset) => preset === size);

	function pickPreset(preset: number) {
		setPicking(false);
		setSize(preset);
	}

	return (
		<fieldset className="flex flex-wrap items-center justify-end gap-2">
			<legend className="sr-only">Text size</legend>
			{PRESETS.map((preset) => (
				<Pill
					key={preset}
					label={`${preset}`}
					active={!custom && preset === size}
					onClick={() => pickPreset(preset)}
				/>
			))}
			<Pill label="Custom" active={custom} onClick={() => setPicking(true)} />
			<CustomSize shown={custom} size={size} />
		</fieldset>
	);
}

// A whole size from MIN to MAX pixels, applied as soon as what is typed is one: typing "1" on
// the way to "15" changes nothing until the "5".
function CustomSize({ shown, size }: { shown: boolean; size: number }) {
	const [draft, setDraft] = useState(String(size));
	if (!shown) return null;
	return (
		<label className="flex items-center gap-2 text-body-sm text-mute">
			<span className="sr-only">Custom text size in pixels</span>
			<input
				type="number"
				inputMode="numeric"
				min={MIN}
				max={MAX}
				value={draft}
				onChange={(event) => {
					setDraft(event.target.value);
					setSize(Number(event.target.value));
				}}
				className="h-8 w-20 rounded-sm border border-hairline bg-canvas-elevated px-3 text-end text-body-md text-ink tabular-nums focus-visible:outline-2 focus-visible:outline-link"
			/>
			px ({MIN}–{MAX})
		</label>
	);
}

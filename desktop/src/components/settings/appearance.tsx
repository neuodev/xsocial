import { Pill } from "@/components/common/pill";
import { Card } from "@/components/settings/card";
import { setTheme, THEMES, type Theme, useTheme } from "@/theme";

const LABELS: Record<Theme, string> = {
	system: "System",
	light: "Light",
	dark: "Dark",
};

// The window's theme: light, dark, or the computer's, as pills like the feed's filters. The
// choice applies at once and holds for the next launch.
export function Appearance() {
	const theme = useTheme();
	return (
		<Card title="Appearance" help="Light, dark, or the same as your computer.">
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
		</Card>
	);
}

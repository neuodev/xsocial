import { Button, Skeleton } from "@xsocial/ui";
import { useState } from "react";
import { z } from "zod";

import { api, type ClaudeCodeSetup, type Guide, type Status, toastFailure } from "@/api";
import { Snippet } from "@/components/common/snippet";
import { Unavailable } from "@/components/common/unavailable";
import { Block, Group, Row } from "@/components/settings/card";
import { EngineChoice } from "@/components/settings/engine";
import { type Loaded, useCommand } from "@/hooks/command";

// Anthropic's installers, which put `claude` where the app looks for it
// (src-tauri/src/agent.rs, `candidates`), as its setup guide gives them.
const INSTALL = {
	mac: { app: "Terminal", command: "curl -fsSL https://claude.ai/install.sh | bash" },
	windows: { app: "PowerShell", command: "irm https://claude.ai/install.ps1 | iex" },
};

// The window runs in the system's own web view, whose user agent names Windows there.
const PLATFORM = navigator.userAgent.includes("Windows") ? "windows" : "mac";

// Xsocial's AI engine (Claude Code underneath) writes the suggestions and runs the Xsocial agent,
// on the user's own AI plan, so it must be installed and signed in. The window calls it the AI
// engine; the product name shows only where the user must type or find it (the install command,
// Anthropic's guides), and the models only where the user picks one (engine.tsx), once it is
// ready. The people using Xsocial may never have used a terminal, so each step says what to do in
// plain words, and links to those guides, which show it with pictures: how to open a terminal and
// paste into it, and how to install.
//
//   AI engine
//   Suggests how to engage with each post and comment and runs the Xsocial agent, …
//   ┌──────────────────────────────────────────────────────────────┐
//   │ Status                                                 Ready  │
//   │ Signed in. New posts and comments get suggestions on their own.│
//   ├──────────────────────────────────────────────────────────────┤
//   │ Model                                        (Sonnet 5.5 ▾)  │
//   ├──────────────────────────────────────────────────────────────┤
//   │ Thinking                                           (High ▾)  │
//   └──────────────────────────────────────────────────────────────┘
//
// Not installed or not signed in, the status row gives way to a block of numbered steps.
export function ClaudeCode({
	status,
	onChanged,
}: {
	status: Loaded<Status>;
	onChanged: () => Promise<void>;
}) {
	const [setup, check] = useCommand(api.claudeCode, "", { topics: [] });
	const [preview, setPreview] = useState<PreviewCase>("real");
	return (
		<Group
			title="AI engine"
			help="Suggests how to engage with each post and comment and runs the Xsocial agent, on an AI plan you already have (Pro or Max), so Xsocial needs no separate AI subscription."
		>
			<Preview value={preview} onChange={setPreview} />
			<Body
				setup={previewed(setup, preview)}
				platform={previewPlatform(preview)}
				onCheck={check}
				status={status}
				onChanged={onChanged}
			/>
		</Group>
	);
}

type Platform = keyof typeof INSTALL;

function Body({
	setup,
	platform,
	onCheck,
	status,
	onChanged,
}: {
	setup: Loaded<ClaudeCodeSetup>;
	platform: Platform;
	onCheck: () => void;
	status: Loaded<Status>;
	onChanged: () => Promise<void>;
}) {
	if (setup.state === "loading") {
		return (
			<Block>
				<Skeleton className="h-8 w-56" label="Checking the AI engine" />
			</Block>
		);
	}
	if (setup.state === "failed") {
		return (
			<Block>
				<Unavailable what="the AI engine's status" />
			</Block>
		);
	}
	if (setup.data.version === null) {
		return (
			<Block>
				<Install platform={platform} onCheck={onCheck} />
			</Block>
		);
	}
	if (!setup.data.signedIn) {
		return (
			<Block>
				<SignIn onCheck={onCheck} />
			</Block>
		);
	}
	return (
		<>
			<Row label="Status" help="Signed in. New posts and comments get suggestions on their own.">
				<span className="text-body-sm text-ink">Ready</span>
			</Row>
			<Choice status={status} onChanged={onChanged} />
		</>
	);
}

// The model and thinking level, once the app's settings have loaded; the status row covers the
// wait before that.
function Choice({ status, onChanged }: { status: Loaded<Status>; onChanged: () => Promise<void> }) {
	if (status.state !== "ready") return null;
	return <EngineChoice status={status.data} onChanged={onChanged} />;
}

// Development only: shows the card as someone without Claude Code, or not signed in, would see
// it, on this computer or on Windows. `import.meta.env.DEV` is false in a release build, which
// drops the switch and keeps every card on the real status.
const PreviewCaseSchema = z.enum([
	"real",
	"not-installed-mac",
	"not-installed-windows",
	"signed-out",
]);

type PreviewCase = z.infer<typeof PreviewCaseSchema>;

const PREVIEW_LABELS: Record<PreviewCase, string> = {
	real: "Real status",
	"not-installed-mac": "Not installed (Mac)",
	"not-installed-windows": "Not installed (Windows)",
	"signed-out": "Not signed in",
};

// The status to show for a preview case: the real one, or one made up to match the case.
function previewed(setup: Loaded<ClaudeCodeSetup>, preview: PreviewCase): Loaded<ClaudeCodeSetup> {
	if (preview === "real") return setup;
	if (preview === "signed-out") {
		return { state: "ready", data: { version: "2.1.285 (Claude Code)", signedIn: false } };
	}
	return { state: "ready", data: { version: null, signedIn: false } };
}

function previewPlatform(preview: PreviewCase): Platform {
	if (preview === "not-installed-windows") return "windows";
	if (preview === "not-installed-mac") return "mac";
	return PLATFORM;
}

function Preview({
	value,
	onChange,
}: {
	value: PreviewCase;
	onChange: (value: PreviewCase) => void;
}) {
	if (!import.meta.env.DEV) return null;
	return (
		<Block>
			<label className="flex items-center gap-2 rounded-sm border border-warning border-dashed bg-warning-soft px-3 py-2 text-body-sm text-warning-deep">
				Dev preview
				<select
					value={value}
					onChange={(event) => onChange(previewCase(event.currentTarget.value))}
					className="rounded-sm border border-hairline bg-canvas-elevated px-2 py-1 text-ink"
				>
					{PreviewCaseSchema.options.map((option) => (
						<option key={option} value={option}>
							{PREVIEW_LABELS[option]}
						</option>
					))}
				</select>
			</label>
		</Block>
	);
}

// The select only offers the cases above; anything else falls back to the real status.
function previewCase(value: string): PreviewCase {
	const parsed = PreviewCaseSchema.safeParse(value);
	if (parsed.success) return parsed.data;
	return "real";
}

// Not installed: open a terminal, paste one line, then sign in.
function Install({ platform, onCheck }: { platform: Platform; onCheck: () => void }) {
	const install = INSTALL[platform];
	return (
		<Steps intro="The AI engine is not installed yet, so no suggestions can be written. It takes about five minutes:">
			<Step number={1}>
				Open the {install.app} app. Never used it?{" "}
				<GuideLink guide="terminal">This guide shows how</GuideLink>.
			</Step>
			<Step number={2}>
				<Snippet
					label="Paste this line into it and press Enter. It shows nothing while it downloads; wait until it says it is done."
					text={install.command}
				/>
			</Step>
			<Step number={3}>
				<SignInSteps />
			</Step>
			<Check
				onCheck={onCheck}
				help="Stuck? Anthropic's install guide covers the common problems."
			/>
		</Steps>
	);
}

// Installed, not signed in: one command, then the browser.
function SignIn({ onCheck }: { onCheck: () => void }) {
	return (
		<Steps intro="The AI engine is installed but not signed in to your account yet.">
			<Step number={1}>
				<SignInSteps />
			</Step>
			<Check onCheck={onCheck} help="Need help signing in? See Anthropic's guide." />
		</Steps>
	);
}

function SignInSteps() {
	return (
		<Snippet
			label="Open a new terminal window, paste this and press Enter. Your browser opens: sign in with your AI plan's account. If the terminal asks for a code, copy it from the browser and paste it back."
			text="claude"
		/>
	);
}

function Steps({ intro, children }: { intro: string; children: React.ReactNode }) {
	return (
		<div className="flex flex-col gap-4">
			<p className="text-body-md text-ink">{intro}</p>
			<ol className="flex flex-col gap-4">{children}</ol>
		</div>
	);
}

function Step({ number, children }: { number: number; children: React.ReactNode }) {
	return (
		<li className="flex gap-3">
			<span className="flex size-6 shrink-0 items-center justify-center rounded-full bg-hairline-soft text-eyebrow text-body">
				{number}
			</span>
			<div className="min-w-0 flex-1 text-body-md text-ink">{children}</div>
		</li>
	);
}

// The last step: check again, with the install guide beside it for when something went wrong.
function Check({ onCheck, help }: { onCheck: () => void; help: string }) {
	return (
		<div className="flex flex-wrap items-center gap-3">
			<Button variant="primary" onClick={onCheck}>
				Check again
			</Button>
			<p className="text-body-sm text-mute">
				{help} <GuideLink guide="install">Open it</GuideLink>.
			</p>
		</div>
	);
}

// Opens one of Anthropic's guides in the browser; the native side holds their links.
function GuideLink({ guide, children }: { guide: Guide; children: string }) {
	return (
		<button
			type="button"
			className="cursor-pointer text-link hover:text-link-deep hover:underline"
			onClick={() => toastFailure(api.openGuide(guide))}
		>
			{children}
		</button>
	);
}

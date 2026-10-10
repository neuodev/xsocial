import { api, attempt, type ClaudeCodeSetup, type Guide } from "@/api";
import { Button } from "@/components/common/button";
import { Skeleton } from "@/components/common/skeleton";
import { Snippet } from "@/components/common/snippet";
import { Unavailable } from "@/components/common/unavailable";
import { Card } from "@/components/settings/card";
import { type Loaded, useCommand } from "@/hooks/command";

// Anthropic's installers, which put `claude` where the app looks for it
// (src-tauri/src/agent.rs, `candidates`), as its setup guide gives them.
const INSTALL = {
	mac: { app: "Terminal", command: "curl -fsSL https://claude.ai/install.sh | bash" },
	windows: { app: "PowerShell", command: "irm https://claude.ai/install.ps1 | iex" },
};

// The window runs in the system's own web view, whose user agent names Windows there.
const PLATFORM = navigator.userAgent.includes("Windows") ? "windows" : "mac";

// Claude Code writes the engagement proposals on the user's own Claude plan, so it must be
// installed and signed in. The people using Xsocial may never have used a terminal, so each step
// says what to do in plain words, and links to Anthropic's own guides, which show it with
// pictures: how to open a terminal and paste into it, and how to install.
export function ClaudeCode() {
	const [setup, check] = useCommand(api.claudeCode);
	return (
		<Card
			title="Claude Code"
			help="Writes the proposed comments and replies on your own Claude plan (Pro or Max), so Xsocial needs no separate AI subscription."
		>
			<Body setup={setup} onCheck={check} />
		</Card>
	);
}

function Body({ setup, onCheck }: { setup: Loaded<ClaudeCodeSetup>; onCheck: () => void }) {
	if (setup.state === "loading")
		return <Skeleton className="h-8 w-56" label="Checking Claude Code" />;
	if (setup.state === "failed") return <Unavailable what="Claude Code's status" />;
	if (setup.data.version === null) return <Install onCheck={onCheck} />;
	if (!setup.data.signedIn) return <SignIn onCheck={onCheck} />;
	return (
		<p className="text-body-md text-ink">
			Ready: {setup.data.version}, signed in. New posts and comments get proposals on their own.
		</p>
	);
}

// Not installed: open a terminal, paste one line, then sign in.
function Install({ onCheck }: { onCheck: () => void }) {
	const install = INSTALL[PLATFORM];
	return (
		<Steps intro="Claude Code is not installed yet, so no proposals can be written. It takes about five minutes:">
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
		<Steps intro="Claude Code is installed but not signed in to your Claude account yet.">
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
			label="Open a new terminal window, paste this and press Enter. Your browser opens: sign in with your Claude account. If the terminal asks for a code, copy it from the browser and paste it back."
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
			onClick={() => attempt(() => api.openGuide(guide))}
		>
			{children}
		</button>
	);
}

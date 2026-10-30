import { CircleAlert, CircleCheck, X } from "lucide-react";
import { useSyncExternalStore } from "react";

import { IconButton } from "@/button";

// Toasts, of two tones: errors, failures not tied to one field (a command failing, a chat that
// could not load), raised with `toast(message)`; and confirmations of something just done that
// shows nowhere else on screen ("#42 created", "Password changed"), raised with
// `toastDone(message)`. The `Toasts` component, placed once in each app's shell (the desktop
// window, the extension's panel), shows them, newest last, each for a few seconds.

// Which a toast is: a failure, or something done.
export type Tone = "error" | "done";

// A toast: what it says, what it stands for (`key`: its message, unless the caller groups
// several under one, as the desktop does every failure to reach its server), its tone, and how
// many times it was raised while up.
export type Toast = { id: number; message: string; key: string; tone: Tone; times: number };

// How long a toast stays up.
const VISIBLE_MS = 6000;

let toasts: Toast[] = [];
let nextId = 1;
const listeners = new Set<() => void>();

function emit() {
	for (const listener of listeners) listener();
}

// Shows `message`. One raised again while a toast of its `key` is up (the same message, unless
// the caller groups several under one key) takes that one's place, the latest message showing,
// with how many times it came ("3×"), its time restarted: a screen refreshing every few seconds,
// or several calls failing at once, make one toast, not a stack.
//
//   toast("cut short: …/leads/all", "connection")  → 1 toast
//   toast("cut short: …/chats/c1", "connection")   → the same toast, its message the latest, 2×
export function toast(message: string, key = message) {
	raise({ message, key, tone: "error" });
}

// Shows `message` as something done, a check beside it rather than the error's mark:
// `toastDone("#42 created")`. Raised again while up, it counts, as an error does.
export function toastDone(message: string) {
	raise({ message, key: message, tone: "done" });
}

// Puts up a toast of `key`, in place of one of the same key, counting how many came while it was
// up, and takes it down after [`VISIBLE_MS`].
function raise({ message, key, tone }: { message: string; key: string; tone: Tone }) {
	const id = nextId++;
	const times = (toasts.find((item) => item.key === key)?.times ?? 0) + 1;
	toasts = [...toasts.filter((item) => item.key !== key), { id, message, key, tone, times }];
	emit();
	setTimeout(() => dismiss(id), VISIBLE_MS);
}

export function dismiss(id: number) {
	toasts = toasts.filter((item) => item.id !== id);
	emit();
}

function subscribe(listener: () => void) {
	listeners.add(listener);
	return () => {
		listeners.delete(listener);
	};
}

// The toasts showing now, re-rendering the caller when they change.
export function useToasts(): Toast[] {
	return useSyncExternalStore(subscribe, () => toasts);
}

// The toasts, stacked at the bottom right over every screen, above the strip at the app's foot
// that holds the agent's button (`AgentPanel`, 36px tall): 36 + 16 = 52px up. Each card says how
// a screen reader reads it out (`ToastCard`'s role), so the stack itself says nothing.
export function Toasts() {
	const toasts = useToasts();
	return (
		<div className="pointer-events-none fixed end-6 bottom-13 z-[70] flex w-96 max-w-[calc(100%-3rem)] flex-col gap-2">
			{toasts.map((item) => (
				<ToastCard key={item.id} toast={item} />
			))}
		</div>
	);
}

// One toast, DESIGN.md's floating surface (white, hairline, layered soft shadow) with its tone's
// colour kept to its icon: what went wrong (or was done) as its title, the cause under it,
// quieter, and the close button in its corner. An error is an alert, read out at once; something
// done a status, read out once the reader is free.
//
//   (!)  Could not reach Publora                           (×)
//        error sending request for url (https://api.publora.com/…)
//   (✓)  Password changed. Your other devices were signed out.   (×)
//
// The title is cut to two lines and the cause to three, each breaking anywhere, so no message (a
// long address in it) runs out of the card. Its icon, title and close button each sit in a 20px
// line, the title's own height, so a title
// alone is one centred row and a cause under it leaves the three on the title's line: 12px
// above and below, 16px to the icon's side, 12px to the close button's (a 24px circle, whose
// own 2px of room around the icon ends it at 14px).
function ToastCard({ toast }: { toast: Toast }) {
	const { title, detail } = parts(toast.message);
	return (
		<div
			role={ROLES[toast.tone]}
			className="pointer-events-auto flex items-start gap-3 rounded-md border border-hairline bg-canvas-elevated py-3 ps-4 pe-3 shadow-[0_2px_2px_rgba(0,0,0,0.04),0_8px_16px_-4px_rgba(0,0,0,0.08)]"
		>
			<span className="flex h-5 shrink-0 items-center">
				<ToneIcon tone={toast.tone} />
			</span>
			<div className="flex min-w-0 flex-1 flex-col gap-0.5">
				<p className="line-clamp-2 text-label-sm text-ink leading-5 wrap-anywhere">
					{title}
					<Times times={toast.times} />
				</p>
				<Detail detail={detail} />
			</div>
			<span className="-my-0.5 flex h-6 shrink-0 items-center">
				<IconButton
					label="Dismiss"
					size="sm"
					icon={<X aria-hidden="true" />}
					onClick={() => dismiss(toast.id)}
				/>
			</span>
		</div>
	);
}

// How a screen reader reads each tone out: an error at once, something done when it is free.
const ROLES: Record<Tone, "alert" | "status"> = { error: "alert", done: "status" };

// A tone's mark: the error's in its red; something done a check in the link blue, which DESIGN.md
// gives success.
function ToneIcon({ tone }: { tone: Tone }) {
	if (tone === "done") return <CircleCheck aria-hidden="true" className="size-4 text-link" />;
	return <CircleAlert aria-hidden="true" className="size-4 text-error" />;
}

// How many times it came while up, after its title, in the muted grey: " 3×"; nothing once.
function Times({ times }: { times: number }) {
	if (times < 2) return null;
	return <span className="text-mute tabular-nums"> {times}×</span>;
}

// The cause under the title, cut to three lines; a link or path in it breaks anywhere rather than
// running out of the card. Nothing for a message with no cause.
function Detail({ detail }: { detail: string | null }) {
	if (detail === null) return null;
	return <p className="line-clamp-3 text-body-sm text-mute wrap-anywhere">{detail}</p>;
}

// A message split into what went wrong and why: errors from the app read "what: why", the part
// before the first ": " the title, begun with a capital, and the rest its detail. One with no
// ": " is all title.
//
// | message                                                    | title                   | detail                        |
// | ---------------------------------------------------------- | ----------------------- | ----------------------------- |
// | "could not reach Publora: error sending request for url…"  | "Could not reach Publora" | "error sending request for url…" |
// | "the database failed: no such table: leads"                | "The database failed"   | "no such table: leads"        |
// | "Couldn't save your note: the app closed"                  | "Couldn't save your note" | "the app closed"            |
// | "no such lead"                                             | "No such lead"          | null                          |
// | "error: : nothing"                                         | "Error"                 | ": nothing"                   |
export function parts(message: string): { title: string; detail: string | null } {
	const split = message.indexOf(": ");
	if (split === -1) return { title: capitalized(message), detail: null };
	const detail = message.slice(split + 2).trim();
	return {
		title: capitalized(message.slice(0, split)),
		detail: detail === "" ? null : detail,
	};
}

// "could not reach" → "Could not reach"; "" stays "".
function capitalized(text: string): string {
	return text.charAt(0).toUpperCase() + text.slice(1);
}

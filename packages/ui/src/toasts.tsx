import { CircleAlert, X } from "lucide-react";
import { useSyncExternalStore } from "react";

import { IconButton } from "@/button";

// Error toasts: failures not tied to one field (a command failing, a chat that could not load).
// Any code can raise one with `toast(message)`; the `Toasts` component, placed once in each app's
// shell (the desktop window, the extension's panel), shows them, newest last, each for a few
// seconds.

export type Toast = { id: number; message: string };

// How long a toast stays up.
const VISIBLE_MS = 6000;

let toasts: Toast[] = [];
let nextId = 1;
const listeners = new Set<() => void>();

function emit() {
	for (const listener of listeners) listener();
}

// Shows `message`. The same message raised again while it is up is not doubled (a screen
// refreshing every few seconds would otherwise stack copies); its time restarts instead.
export function toast(message: string) {
	const id = nextId++;
	toasts = [...toasts.filter((item) => item.message !== message), { id, message }];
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

// The toasts, stacked at the bottom right over every screen.
export function Toasts() {
	const toasts = useToasts();
	return (
		<div
			aria-live="assertive"
			className="pointer-events-none fixed end-4 bottom-4 z-50 flex w-96 max-w-[calc(100%-2rem)] flex-col gap-2"
		>
			{toasts.map((item) => (
				<ToastCard key={item.id} toast={item} />
			))}
		</div>
	);
}

// One toast, DESIGN.md's floating surface (white, hairline, layered soft shadow) with the error
// colour kept to its icon: what went wrong as its title, the cause under it, quieter, and the
// close button in its corner.
//
//   (!)  Could not reach Publora                           (×)
//        error sending request for url (https://api.publora.com/…)
function ToastCard({ toast }: { toast: Toast }) {
	const { title, detail } = parts(toast.message);
	return (
		<div
			role="alert"
			className="pointer-events-auto flex items-start gap-3 rounded-md border border-hairline bg-canvas-elevated py-3 ps-4 pe-2 shadow-[0_2px_2px_rgba(0,0,0,0.04),0_8px_16px_-4px_rgba(0,0,0,0.08)]"
		>
			<CircleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-error" />
			<div className="flex min-w-0 flex-1 flex-col gap-0.5">
				<p className="text-label-sm text-ink">{title}</p>
				<Detail detail={detail} />
			</div>
			<IconButton
				label="Dismiss"
				icon={<X aria-hidden="true" />}
				className="-mt-1.5"
				onClick={() => dismiss(toast.id)}
			/>
		</div>
	);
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

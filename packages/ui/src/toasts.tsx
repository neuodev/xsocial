import { useSyncExternalStore } from "react";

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

// The toasts, stacked at the bottom right over every screen: DESIGN.md's floating surface (white,
// hairline, layered soft shadow), with the error colour reserved for the edge that marks it.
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

function ToastCard({ toast }: { toast: Toast }) {
	return (
		<div
			role="alert"
			className="pointer-events-auto flex items-start gap-3 rounded-md border border-hairline border-s-4 border-s-error bg-canvas-elevated p-4 shadow-[0px_2px_2px_rgba(0,0,0,0.04),0px_8px_16px_-4px_rgba(0,0,0,0.08)]"
		>
			<p className="flex-1 text-body-md text-ink">{toast.message}</p>
			<button
				type="button"
				aria-label="Dismiss"
				className="flex size-6 cursor-pointer items-center justify-center rounded-full text-body-md text-mute hover:bg-hairline-soft hover:text-ink"
				onClick={() => dismiss(toast.id)}
			>
				×
			</button>
		</div>
	);
}

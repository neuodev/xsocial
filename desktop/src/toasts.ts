import { useSyncExternalStore } from "react";

// The window's error toasts: failures not tied to one field (a command failing, Run now
// refused, a screen that could not load). Any code can raise one with `toast(message)`; the
// Toasts component in the app shell shows them, newest last, each for a few seconds.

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

import { unseen } from "@xsocial/common";
import {
	CompanyView,
	companyUrl,
	nameFromTitle,
	PanelHostContext,
	profileUrl,
	Review,
	Standing,
	useWaiting,
} from "@xsocial/panel";
import { Chip, isMac, isShortcut, keysOf, Notice, useLatest, usePresence } from "@xsocial/ui";
import { cva } from "class-variance-authority";
import { type KeyboardEvent, type PointerEvent, useEffect, useState } from "react";
import { z } from "zod";

import type { BrowserNavigation } from "@/api";
import { WINDOW_HOST } from "@/components/browser/host";
import {
	dragged,
	FIRST_WIDTH,
	keyed,
	MAX_WIDTH,
	MIN_WIDTH,
	WidthSchema,
	widthWithin,
} from "@/components/browser/width";
import { useRemembered } from "@/hooks/remembered";

const MAC = isMac(navigator.userAgent);

/** The letter of the panel's shortcut: ⌘I on a Mac, Ctrl+I elsewhere. */
const TOGGLE_LETTER = "i";

/** The panel's shortcut's keys, as the bar's toggle's tooltip shows them: ["⌘", "I"]. */
export const TOGGLE_KEYS = keysOf(MAC, TOGGLE_LETTER);

/**
 * Whether the panel shows beside the browser, as it was last left (open the first time), and
 * how to show or hide it: the bar's toggle and ⌘I (Ctrl+I off a Mac), wherever the focus is in
 * the window but a rich text field, where ⌘I is italic. A key pressed while the focus is in the
 * browser goes to the site, not the window, so the shortcut works once the window has it back.
 */
export function usePanelOpen(): [boolean, () => void] {
	const [open, setOpen] = useRemembered("browser-panel-open", z.boolean(), true);
	const toggle = () => setOpen(!open);
	const latest = useLatest(toggle);

	/** Listened for once; the latest toggle is the one called. */
	useEffect(() => {
		function keys(event: globalThis.KeyboardEvent) {
			if (!isShortcut(event, MAC, TOGGLE_LETTER) || inRichText(event.target)) return;
			event.preventDefault();
			latest.current();
		}
		window.addEventListener("keydown", keys);
		return () => window.removeEventListener("keydown", keys);
	}, [latest]);

	return [open, toggle];
}

/** Whether a key goes to a rich text field (contenteditable), where ⌘I makes the text italic. */
function inRichText(target: EventTarget | null): boolean {
	return target instanceof HTMLElement && target.isContentEditable;
}

/** The panel's views: where the page open stands, and the activities waiting for review. */
type View = "page" | "review";

/** The views the chips switch between, in their order, as the extension's side panel's. */
const TABS: { view: View; label: string }[] = [
	{ view: "page", label: "This page" },
	{ view: "review", label: "To review" },
];

/**
 * The panel beside the in-app browser: the Chrome extension's side panel, the same views
 * (@xsocial/panel) asking the app through the window's commands (host.ts). It sits at the
 * screen's right as Linear's properties rail sits beside an issue (DESIGN.md §6): on the same
 * surface, past one hairline, which is its edge to drag (`Handle`); as wide as it was last left
 * (360px the first time), scrolling on its own, the browser filling the rest.
 *
 *   ┌──────────────────────────────────────┃──────────────────────────┐
 *   │                                      ┃ [This page]  To review 3 │
 *   │  the site                            ┃                          │
 *   │                                      ┃ (JD) Jane Doe            │
 *   │                                      ┃      One of your leads…  │
 *   └──────────────────────────────────────┃──────────────────────────┘
 *                                          ↔ dragged, or ← → on focus
 *
 * "This page" follows the browser: the lead of the LinkedIn profile open, the company of a
 * company page; "To review" counts what waits for review, nothing when none does. A card's post
 * or a lead's profile opens in the browser beside it. Hidden (`open` false, ⌘I), the browser
 * takes its room.
 *
 * It slides in and out from the screen's right edge as the docked agent does (@xsocial/ui's
 * agent/panel.tsx, with its keyframes): its slot widens from nothing to its width over 200ms,
 * the panel held at its width against the slot's right edge, so it slides rather than squeezes;
 * hiding, the slot narrows back to nothing over 160ms, then the panel is taken away
 * (`usePresence`), out of reach meanwhile. The browser follows the slot's edge as it moves.
 */
export function BrowserPanel({
	open,
	navigation,
}: {
	open: boolean;
	navigation: BrowserNavigation | null;
}) {
	const [width, setWidth] = useRemembered("browser-panel-width", WidthSchema, FIRST_WIDTH);
	const { presence, onLeft } = usePresence(open);
	if (presence === "gone") return null;
	const shown = widthWithin(width);
	return (
		<PanelHostContext.Provider value={WINDOW_HOST}>
			<div
				inert={presence === "leaving"}
				onAnimationEnd={onLeft}
				style={{ width: shown }}
				className={slot({ presence })}
			>
				<Handle width={shown} onResize={setWidth} />
				<Panel width={shown} navigation={navigation} />
			</div>
		</PanelHostContext.Provider>
	);
}

/**
 * The panel's slot, sliding in as it opens and out as it leaves, as the docked agent's does; at
 * once with reduced motion (1ms, so its end still takes it away).
 */
const slot = cva(
	"flex h-full shrink-0 justify-end overflow-hidden motion-reduce:[animation-duration:1ms]",
	{ variants: { presence: { open: "animate-agent-widen", leaving: "animate-agent-narrow" } } },
);

/**
 * The panel's left edge, to resize it: a 1px hairline against the browser, in the link's colour
 * on hover, focus or while dragged, with 8px to grab on the panel's side (the browser, a native
 * view over the window, takes every click on its own side). Dragged, the width follows the
 * pointer, held by the handle (`setPointerCapture`) even over the browser; focused, ← widens
 * and → narrows it a step.
 */
function Handle({ width, onResize }: { width: number; onResize: (width: number) => void }) {
	/** Follows the pointer from where the drag began until it is let go. */
	function drag(event: PointerEvent<HTMLDivElement>) {
		event.preventDefault();
		const handle = event.currentTarget;
		const from = event.clientX;
		const was = width;
		handle.setPointerCapture(event.pointerId);
		const move = (moved: globalThis.PointerEvent) =>
			onResize(dragged({ was, from, to: moved.clientX }));
		const stop = () => {
			handle.removeEventListener("pointermove", move);
			handle.removeEventListener("pointerup", stop);
		};
		handle.addEventListener("pointermove", move);
		handle.addEventListener("pointerup", stop);
	}

	/** ← and → move the edge a step; any other key is left alone. */
	function key(event: KeyboardEvent<HTMLDivElement>) {
		const next = keyed(width, event.key);
		if (next === null) return;
		event.preventDefault();
		onResize(next);
	}

	return (
		// biome-ignore lint/a11y/useSemanticElements: a focusable separator, as ARIA's window splitter is; <hr> takes no focus.
		<div
			role="separator"
			aria-orientation="vertical"
			aria-label="Resize the Xsocial panel"
			aria-valuenow={width}
			aria-valuemin={MIN_WIDTH}
			aria-valuemax={MAX_WIDTH}
			tabIndex={0}
			onPointerDown={drag}
			onKeyDown={key}
			className="group -me-2 relative z-10 flex w-2 shrink-0 cursor-col-resize outline-none"
		>
			<span className="w-px bg-hairline transition-colors group-hover:bg-link group-focus-visible:bg-link group-active:bg-link" />
		</div>
	);
}

/** The panel's chips over the view picked, which opens on the page beside it. */
function Panel({ width, navigation }: { width: number; navigation: BrowserNavigation | null }) {
	const [view, setView] = useState<View>("page");
	const waiting = useWaiting();
	return (
		<aside aria-label="Xsocial" style={{ width }} className="flex h-full shrink-0 flex-col">
			<nav aria-label="Views" className="flex h-11 shrink-0 items-center gap-1 ps-4 pe-3">
				{TABS.map((tab) => (
					<Chip
						key={tab.view}
						label={tab.label}
						count={countOf(tab.view, waiting)}
						active={tab.view === view}
						onClick={() => setView(tab.view)}
					/>
				))}
			</nav>
			<div className="min-h-0 flex-1 overflow-y-auto px-4 pb-4">
				<Body view={view} navigation={navigation} />
			</div>
		</aside>
	);
}

/** A chip's count: what waits for review on "To review"; none on "This page". */
function countOf(view: View, waiting: number | null): number | null {
	if (view === "review") return waiting;
	return null;
}

function Body({ view, navigation }: { view: View; navigation: BrowserNavigation | null }) {
	if (view === "review") return <Review />;
	return <ThisPage navigation={navigation} />;
}

/**
 * Where the page open stands with the app: the company of a LinkedIn company page (or any of its
 * subpages), the lead of a LinkedIn profile, else a hint. Each is keyed by its address, so moving
 * to another starts from a fresh lookup. Adding a profile sends its name as the page's title
 * gives it ("Jane Doe | LinkedIn"); the browser reads nothing more of the page.
 */
function ThisPage({ navigation }: { navigation: BrowserNavigation | null }) {
	const address = addressOf(navigation);
	const company = companyUrl(address);
	if (company !== null) return <CompanyView key={company} page={company} />;
	const profile = profileUrl(address);
	if (profile === null) return <NotAProfile />;
	const name = nameFromTitle(titleOf(navigation));

	/** The profile to add: its address and the name its title gives. */
	const see = async () => ({ ...unseen(profile), name });
	return <Standing key={profile} profile={profile} name={name} see={see} />;
}

/** The page's address, as the address rules take it; undefined before the first page has one. */
function addressOf(navigation: BrowserNavigation | null): string | undefined {
	if (navigation === null || navigation.address === null) return undefined;
	return navigation.address;
}

/** The page's title, as `nameFromTitle` takes it; undefined before the first page told one. */
function titleOf(navigation: BrowserNavigation | null): string | undefined {
	if (navigation === null || navigation.title === null) return undefined;
	return navigation.title;
}

/** The hint in place of a card, when the browser is on no profile or company. */
function NotAProfile() {
	return (
		<Notice tone="info" title="Open a LinkedIn profile or a company">
			Xsocial shows here whether the person is one of your leads, and adds them in a click; on a
			company's page, whether you follow it, and its leads.
		</Notice>
	);
}

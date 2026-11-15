import { IconButton, INPUT_WITH_END_MARK, Spinner } from "@xsocial/ui";
import {
	ArrowLeft,
	ArrowRight,
	ExternalLink,
	PanelRightClose,
	PanelRightOpen,
	RotateCw,
} from "lucide-react";
import { type FormEvent, useLayoutEffect, useRef, useState } from "react";

import { api, type BrowserNavigation, toastFailure } from "@/api";
import { TOGGLE_KEYS } from "@/components/browser/panel";
import { BarActions, BarCenter } from "@/components/frame";

/**
 * What the Browser screen puts in the panel's top bar (frame.tsx), so the site gets every row under
 * it: centred on the bar, the address field, to type an address or a search in, the turning ring
 * inside its end while a page loads; at the bar's end, back, forward, reload, the page opened
 * in the system's browser, and the Xsocial panel shown or hidden (⌘I). Each works through the
 * window's commands, never through the page; before the browser has opened (`navigation` null),
 * all but the panel's are disabled.
 *
 *   Browser          [ www.linkedin.com/login/       ◌ ]       (←) (→) (↻)  (↗) (◫)
 *
 * A navigation shows at once as a load (`onNavigate`), until the page's own load tells the truth.
 */
export function BrowserBar({
	navigation,
	onNavigate,
	panel,
}: {
	navigation: BrowserNavigation | null;
	onNavigate: (command: Promise<unknown>) => void;
	/** Whether the Xsocial panel shows, and showing or hiding it (panel.tsx, `usePanelOpen`). */
	panel: { open: boolean; toggle: () => void };
}) {
	return (
		<>
			<BarCenter>
				<AddressField navigation={navigation} onNavigate={onNavigate} />
			</BarCenter>
			<BarActions>
				<HistoryButtons navigation={navigation} onNavigate={onNavigate} />
				<IconButton
					label="Open in your browser"
					hint="Opens this page in your system's browser."
					icon={<ExternalLink aria-hidden="true" />}
					disabled={navigation === null}
					onClick={() => void toastFailure(api.openBrowserPageInSystemBrowser())}
				/>
				<PanelToggle open={panel.open} onToggle={panel.toggle} />
			</BarActions>
		</>
	);
}

/** The Xsocial panel's toggle: what pressing it does, named, and its icon. */
function toggleOf(open: boolean) {
	if (open) return { label: "Hide the Xsocial panel", Icon: PanelRightClose };
	return { label: "Show the Xsocial panel", Icon: PanelRightOpen };
}

/** Shows or hides the Xsocial panel beside the browser, its tooltip naming ⌘I. */
function PanelToggle({ open, onToggle }: { open: boolean; onToggle: () => void }) {
	const toggle = toggleOf(open);
	return (
		<IconButton
			label={toggle.label}
			icon={<toggle.Icon aria-hidden="true" />}
			keys={TOGGLE_KEYS}
			aria-pressed={open}
			onClick={onToggle}
		/>
	);
}

/** Back, forward and reload, side by side as a browser's. */
function HistoryButtons({
	navigation,
	onNavigate,
}: {
	navigation: BrowserNavigation | null;
	onNavigate: (command: Promise<unknown>) => void;
}) {
	return (
		<div className="flex items-center gap-1">
			<IconButton
				label="Back"
				icon={<ArrowLeft aria-hidden="true" />}
				disabled={!navigation?.back}
				onClick={() => onNavigate(api.goBackInBrowser())}
			/>
			<IconButton
				label="Forward"
				icon={<ArrowRight aria-hidden="true" />}
				disabled={!navigation?.forward}
				onClick={() => onNavigate(api.goForwardInBrowser())}
			/>
			<IconButton
				label="Reload"
				icon={<RotateCw aria-hidden="true" />}
				disabled={navigation === null}
				onClick={() => onNavigate(api.reloadBrowserPage())}
			/>
		</div>
	);
}

/**
 * The address field, as a browser's: unfocused, the page's host and path (`shortAddress`), its
 * whole address on hover; focused, the whole address, all selected to type over. Enter opens
 * what was typed, which the app reads as a browser does (src-tauri/src/browser/address.rs):
 *
 * | typed                  | opens                                    |
 * | ---------------------- | ---------------------------------------- |
 * | `linkedin.com/in/jane` | `https://linkedin.com/in/jane`           |
 * | `who is jane doe`      | Google's search for `who is jane doe`    |
 *
 * Escape, or leaving the field, puts the page's address back; while the user types, the pages
 * loading never overwrite what they typed (`typed` is theirs until they leave).
 */
function AddressField({
	navigation,
	onNavigate,
}: {
	navigation: BrowserNavigation | null;
	onNavigate: (command: Promise<unknown>) => void;
}) {
	/** What the user is typing; null while they aren't, the field showing the page's address. */
	const [typed, setTyped] = useState<string | null>(null);
	const field = useRef<HTMLInputElement>(null);
	const address = navigation?.address ?? null;
	const editing = typed !== null;

	/** The whole address selected as the field is focused, once it shows it rather than the short one. */
	useLayoutEffect(() => {
		if (editing) field.current?.select();
	}, [editing]);

	/** Opens what was typed and leaves the field, which shows the page's address again. */
	function open(event: FormEvent) {
		event.preventDefault();
		if (typed === null) return;
		setTyped(null);
		field.current?.blur();
		onNavigate(api.navigateBrowser(typed));
	}

	/** Escape: what was typed dropped, and the field left. */
	function cancel(key: string) {
		if (key !== "Escape") return;
		setTyped(null);
		field.current?.blur();
	}

	return (
		<form onSubmit={open} className={FIELD_WIDTH}>
			<input
				ref={field}
				type="text"
				dir="ltr"
				aria-label="Address"
				placeholder="Search or type an address"
				spellCheck={false}
				autoComplete="off"
				title={address ?? undefined}
				disabled={navigation === null}
				value={shownText(typed, address)}
				onFocus={() => setTyped(editableText(address))}
				onBlur={() => setTyped(null)}
				onChange={(event) => setTyped(event.target.value)}
				onKeyDown={(event) => cancel(event.key)}
				className={`${INPUT_WITH_END_MARK} w-full`}
			/>
			<LoadMark loading={navigation?.loading === true} />
		</form>
	);
}

/**
 * The address field's width, centred on the bar: 32rem (512px), narrower when the bar is, keeping
 * 22rem (352px) clear for the path and the actions, 176px on each side, as centring needs both
 * sides alike. The actions are the widest: four 28px buttons, their gaps and the bar's 12px inset.
 *
 *   a bar 1,100px wide → min(512, 1,100 − 352) = 512px
 *   a bar   700px wide → min(512,   700 − 352) = 348px
 */
const FIELD_WIDTH = "relative w-[min(32rem,calc(100%-22rem))]";

/**
 * What the field shows: what the user types while they do, else the page's short address; empty
 * before the first page has one.
 */
function shownText(typed: string | null, address: string | null): string {
	if (typed !== null) return typed;
	if (address === null) return "";
	return shortAddress(address);
}

/** What the field starts with as it is focused: the page's whole address, or nothing to edit. */
function editableText(address: string | null): string {
	if (address === null) return "";
	return address;
}

/** An address's `http://` or `https://`, left out of what the field shows unfocused. */
const WEB_SCHEME = /^https?:\/\//;

/** Where an address's query (`?`) or fragment (`#`) starts, left out of what the field shows unfocused. */
const QUERY_OR_FRAGMENT = /[?#]/;

/**
 * The address as the field shows it unfocused: its host and path, without the scheme, query or
 * fragment.
 *
 * | address                                                           | shows                             |
 * | ----------------------------------------------------------------- | --------------------------------- |
 * | `https://www.linkedin.com/login/?session_redirect=https%3A%2F…`   | `www.linkedin.com/login/`         |
 * | `https://www.linkedin.com/in/jane-doe/#experience`                | `www.linkedin.com/in/jane-doe/`   |
 * | `about:blank`                                                     | `about:blank`                     |
 */
function shortAddress(address: string): string {
	const withoutScheme = address.replace(WEB_SCHEME, "");
	return withoutScheme.split(QUERY_OR_FRAGMENT).at(0) ?? withoutScheme;
}

/**
 * The turning ring inside the field's end while a page loads, 10px from its edge, in the 32px the
 * field keeps for it (`INPUT_WITH_END_MARK`); nothing once it has.
 */
function LoadMark({ loading }: { loading: boolean }) {
	if (!loading) return null;
	return (
		<span className="pointer-events-none absolute inset-y-0 end-2.5 flex items-center">
			<Spinner label="Loading the page" />
		</span>
	);
}

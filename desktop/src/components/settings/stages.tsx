import { type StagePreview, type StageRule, safe } from "@xsocial/common";
import { Button, INPUT, Skeleton, Spinner, STAGE_NAMES, StageIcon, useLatest } from "@xsocial/ui";
import { ArrowRight } from "lucide-react";
import { type FormEvent, useEffect, useState } from "react";
import { isDeepEqual } from "remeda";

import { api } from "@/api";
import type { Topic } from "@/changes";
import { Unavailable } from "@/components/common/unavailable";
import { Block, Group, Row } from "@/components/settings/card";
import {
	DEFAULT_STAGE_RULE,
	draftRule,
	findSettingBounds,
	isDaySetting,
	isSameRule,
	listStageMoves,
	parseDraft,
	parseSetting,
	RULE_SETTINGS,
	type RuleSetting,
	readSetting,
	type StageMove,
	writeSettingValue,
} from "@/components/settings/rule";
import { type Loaded, useCommand } from "@/hooks/command";
import { useSaved } from "@/hooks/optimistic/saved";
import { toast } from "@/toasts";

/** What the org's stage settings hold, as topics: the API says "settings" when they change. */
const STAGE_RULE_TOPICS: readonly Topic[] = ["settings"];

/** How long typing must pause before the preview counts the leads again, in milliseconds. */
const PREVIEW_DELAY_MS = 400;

/** Each setting's name and what it means, in a line, as its row says them. */
const TEXTS_BY_SETTING: Record<RuleSetting, { label: string; help: string }> = {
	warmWindowDays: {
		label: "Window",
		help: "How far back their signals and your comments count.",
	},
	warmSignals: {
		label: "Signals to be warm",
		help: "Signals (a reply, a reaction to your comment, a view of your profile), one of them a reply, that make a lead warm.",
	},
	warmComments: {
		label: "Comments before one signal",
		help: "Your comments after which a single signal makes a lead warm.",
	},
	coldComments: {
		label: "Comments before cold",
		help: "Your comments with no signal back after which a lead can go cold.",
	},
	coldSilenceDays: {
		label: "Silence before cold",
		help: "Days with no signal, after those comments, before a lead is cold.",
	},
	inviteDays: {
		label: "Invitation pending",
		help: "Days an invitation may stay pending before the lead is cold.",
	},
};

/**
 * The org's stage settings (docs/warm.md, §3), a group of the Org page: the six numbers a lead's
 * stage is decided by, each a row with its field, what it means and its default; for everyone to
 * read and an admin to change. While a change differs from what is saved, a preview counts the
 * leads each stage would hold; Save applies it to every lead at once, optimistic (saved.ts).
 *
 *   Stages
 *   A lead's stage is its owner's: …
 *   ╭──────────────────────────────────────────────────────────────╮
 *   │ Window                                         [ 30 ] days    │
 *   │ How far back their signals and your comments count. Default … │
 *   │ …                                                             │
 *   │ Preview                                                       │
 *   │ ◔ Warming                                        255 → 239    │
 *   │ ◑ Warm                                            25 → 41     │
 *   │                                           (Discard) (Save)    │
 *   ╰──────────────────────────────────────────────────────────────╯
 */
export function StageSettings({ isAdmin }: { isAdmin: boolean }) {
	const [stageRule, reload] = useCommand(api.readStageRule, "", { topics: STAGE_RULE_TOPICS });
	return (
		<Group
			title="Stages"
			help="A lead's stage is its owner's: what you did on their posts, and what they did back. These numbers decide when a lead is warm, and when it goes cold; saving decides every lead's stage again at once."
		>
			<StageRuleBody stageRule={stageRule} reload={reload} isAdmin={isAdmin} />
		</Group>
	);
}

/** The settings once loaded; their rows' shape while loading; a line when they failed to. */
function StageRuleBody({
	stageRule,
	reload,
	isAdmin,
}: {
	stageRule: Loaded<StageRule>;
	/** Reads the settings again, settling once it has: what a save holds out for. */
	reload: () => Promise<void>;
	isAdmin: boolean;
}) {
	if (stageRule.state === "loading") return <StageRuleSkeleton />;
	if (stageRule.state === "failed") return <Unavailable what="the stage settings" />;
	return <StageRuleEditor savedRule={stageRule.data} reload={reload} isAdmin={isAdmin} />;
}

/**
 * The settings as they show, saved optimistically: a rule saved shows at once, held until the
 * settings read again; a refusal toasts, and the reload puts back what is saved. The form is
 * keyed by the rule shown, so its fields start over from it once saved (or saved elsewhere).
 */
function StageRuleEditor({
	savedRule,
	reload,
	isAdmin,
}: {
	savedRule: StageRule;
	reload: () => Promise<void>;
	isAdmin: boolean;
}) {
	const [shownRule, saveRule] = useSaved({ saved: savedRule, save: api.setStageRule, reload });
	return (
		<StageRuleForm
			key={JSON.stringify(shownRule)}
			shownRule={shownRule}
			saveRule={saveRule}
			isAdmin={isAdmin}
		/>
	);
}

/** The six fields as typed, the preview of what they change, and Save. */
function StageRuleForm({
	shownRule,
	saveRule,
	isAdmin,
}: {
	shownRule: StageRule;
	saveRule: (stageRule: StageRule) => void;
	isAdmin: boolean;
}) {
	const [draft, setDraft] = useState(() => draftRule(shownRule));
	const draftedRule = parseDraft(draft);

	/** Saves the rule typed, once every field holds a number within its bounds. */
	function submitRule(event: FormEvent) {
		event.preventDefault();
		if (draftedRule === null) return;
		saveRule(draftedRule);
	}

	return (
		<form className="flex flex-col divide-y divide-divider" onSubmit={submitRule}>
			{RULE_SETTINGS.map((setting) => (
				<SettingRow
					key={setting}
					setting={setting}
					typed={draft[setting]}
					isAdmin={isAdmin}
					onType={(typed) => setDraft({ ...draft, [setting]: typed })}
				/>
			))}
			<RulePreview draftedRule={draftedRule} shownRule={shownRule} />
			<FormActions
				isAdmin={isAdmin}
				canSave={draftedRule !== null && !isSameRule(draftedRule, shownRule)}
				isDrafted={!isDeepEqual(draft, draftRule(shownRule))}
				discard={() => setDraft(draftRule(shownRule))}
			/>
		</form>
	);
}

/** One setting's row: its name, what it means and its default, then its field or its value. */
function SettingRow({
	setting,
	typed,
	isAdmin,
	onType,
}: {
	setting: RuleSetting;
	/** Its field's text as typed. */
	typed: string;
	isAdmin: boolean;
	/** Keeps the field's new text. */
	onType: (typed: string) => void;
}) {
	const defaultValue = writeSettingValue(setting, readSetting(DEFAULT_STAGE_RULE, setting));
	return (
		<Row
			label={TEXTS_BY_SETTING[setting].label}
			help={`${TEXTS_BY_SETTING[setting].help} Default: ${defaultValue}.`}
		>
			<SettingControl setting={setting} typed={typed} isAdmin={isAdmin} onType={onType} />
		</Row>
	);
}

/**
 * An admin's field for the setting, "days" after it for a day setting, marked invalid while it
 * holds no number within the setting's bounds; a member's value, as text.
 *
 *   [ 30 ] days        [ 2 ]        30 days
 */
function SettingControl({
	setting,
	typed,
	isAdmin,
	onType,
}: {
	setting: RuleSetting;
	typed: string;
	isAdmin: boolean;
	onType: (typed: string) => void;
}) {
	const bounds = findSettingBounds(setting);
	if (!isAdmin) return <p className="text-body-md text-ink tabular-nums">{typed}</p>;
	return (
		<>
			<input
				aria-label={TEXTS_BY_SETTING[setting].label}
				aria-invalid={parseSetting(setting, typed) === null}
				type="number"
				inputMode="numeric"
				min={bounds.min}
				max={bounds.max}
				value={typed}
				onChange={(event) => onType(event.target.value)}
				className={`${INPUT} w-20 text-end tabular-nums aria-invalid:border-danger`}
			/>
			<DayUnit setting={setting} />
		</>
	);
}

/** "days" after a day setting's field; nothing after a count's. */
function DayUnit({ setting }: { setting: RuleSetting }) {
	if (!isDaySetting(setting)) return null;
	return <span className="w-8 text-body-sm text-mute">days</span>;
}

/** The preview, while the fields hold a rule other than the one saved; nothing else. */
function RulePreview({
	draftedRule,
	shownRule,
}: {
	/** The rule typed; null while a field holds no number within its bounds. */
	draftedRule: StageRule | null;
	shownRule: StageRule;
}) {
	if (draftedRule === null || isSameRule(draftedRule, shownRule)) return null;
	return (
		<Block label="Preview" help="How many of the org's leads each stage would hold, as of now.">
			<PreviewMoves draftedRule={draftedRule} />
		</Block>
	);
}

/**
 * The stages the rule typed would move, counted once typing pauses: their shape the first time,
 * then the last count, with a spinner while it counts again.
 */
function PreviewMoves({ draftedRule }: { draftedRule: StageRule }) {
	const stagePreview = usePreview(draftedRule);
	if (stagePreview.preview === null) {
		return (
			<div className="flex flex-col gap-2">
				<span className="sr-only">Counting the leads</span>
				<Skeleton className="h-5 w-full" />
				<Skeleton className="h-5 w-full" />
			</div>
		);
	}
	return (
		<div className="flex flex-col gap-2">
			<PreviewSpinner isPreviewing={stagePreview.isPreviewing} />
			<StageMoves stageMoves={listStageMoves(stagePreview.preview)} />
		</div>
	);
}

/**
 * Counts the leads each stage would hold under `draftedRule`, once it has stayed the same for
 * `PREVIEW_DELAY_MS`, so typing "45" asks once, not for "4" then "45". Keeps the last count
 * shown while the next is asked; an answer for a rule since changed is dropped. A failure toasts.
 */
function usePreview(draftedRule: StageRule): {
	/** The last count; null before the first. */
	preview: StagePreview | null;
	/** Whether the count shown is not yet the rule typed's. */
	isPreviewing: boolean;
} {
	const ruleKey = JSON.stringify(draftedRule);
	const latestRule = useLatest(draftedRule);
	const latestRuleKey = useLatest(ruleKey);
	const [answer, setAnswer] = useState<{ ruleKey: string; preview: StagePreview } | null>(null);

	useEffect(() => {
		const previewTimer = setTimeout(async () => {
			const previewResult = await safe(api.previewStageRule(latestRule.current));
			if (latestRuleKey.current !== ruleKey) return;
			const error = previewResult.error();
			if (error) return toast(error.message);
			setAnswer({ ruleKey, preview: previewResult.unwrap() });
		}, PREVIEW_DELAY_MS);
		return () => clearTimeout(previewTimer);
	}, [ruleKey, latestRule, latestRuleKey]);

	if (answer === null) return { preview: null, isPreviewing: true };
	return { preview: answer.preview, isPreviewing: answer.ruleKey !== ruleKey };
}

/** The spinner over the moves while they are counted again; nothing once they are current. */
function PreviewSpinner({ isPreviewing }: { isPreviewing: boolean }) {
	if (!isPreviewing) return null;
	return (
		<div className="flex items-center gap-2 text-body-sm text-mute">
			<Spinner label="Counting the leads again" />
			Counting again
		</div>
	);
}

/** Each stage the rule would move, one a line; a line saying none would. */
function StageMoves({ stageMoves }: { stageMoves: StageMove[] }) {
	if (stageMoves.length === 0) {
		return <p className="text-body-sm text-mute">No lead would change stage.</p>;
	}
	return (
		<ul className="flex flex-col gap-1.5">
			{stageMoves.map((stageMove) => (
				<StageMoveLine key={stageMove.stage} stageMove={stageMove} />
			))}
		</ul>
	);
}

/** One stage moved: its icon and name, then its count now, an arrow, and its count after. */
function StageMoveLine({ stageMove }: { stageMove: StageMove }) {
	return (
		<li className="flex items-center gap-2 text-body-md">
			<StageIcon stage={stageMove.stage} />
			<span className="text-ink">{STAGE_NAMES[stageMove.stage]}</span>
			<span className="ms-auto text-mute tabular-nums">{stageMove.saved}</span>
			<ArrowRight aria-label="would become" className="size-3.5 text-mute" />
			<span className="w-10 text-ink tabular-nums">{stageMove.proposed}</span>
		</li>
	);
}

/**
 * Discard and Save for an admin, Save on once the fields hold a rule other than the one saved; a
 * line saying who can change these for a member.
 */
function FormActions({
	isAdmin,
	canSave,
	isDrafted,
	discard,
}: {
	isAdmin: boolean;
	/** Whether the fields hold a valid rule other than the one saved. */
	canSave: boolean;
	/** Whether any field differs from the rule saved, valid or not. */
	isDrafted: boolean;
	/** Puts every field back to the rule saved. */
	discard: () => void;
}) {
	if (!isAdmin) {
		return (
			<p className="py-3.5 text-body-sm text-mute">Only an admin of the org can change these.</p>
		);
	}
	return (
		<div className="flex items-center justify-end gap-2 py-3.5">
			<Button variant="ghost" disabled={!isDrafted} onClick={discard}>
				Discard
			</Button>
			<Button variant="primary" type="submit" disabled={!canSave}>
				Save
			</Button>
		</div>
	);
}

/** In the shape of what comes: three of the settings' rows. */
function StageRuleSkeleton() {
	return (
		<div className="flex flex-col divide-y divide-divider">
			<span className="sr-only">Loading the stage settings</span>
			<Row label="Window">
				<Skeleton className="h-8 w-20" />
			</Row>
			<Row label="Signals to be warm">
				<Skeleton className="h-8 w-20" />
			</Row>
			<Row label="Comments before one signal">
				<Skeleton className="h-8 w-20" />
			</Row>
		</div>
	);
}

import { Avatar, ago, Notice, Skeleton, StageMark } from "@xsocial/ui";
import { Eye } from "lucide-react";

import type { LeadViews, ProfileView } from "@/desktop";
import { type Seen, tally, useViewed, whenViewed } from "@/panel/viewed";
import { BESIDE_THE_PANEL, Open } from "@/panel/views/review/card";
import { Outdated, Unreachable } from "@/panel/views/standing";

// The panel beside LinkedIn's "Who's viewed your profile" page: the leads among the viewers it
// lists, in its order, each with every view of the user's profile Xsocial has recorded. It
// follows the page as LinkedIn adds viewers (viewed.ts).
export function Viewers({ tabId }: { tabId: number }) {
	const { seen, retry } = useViewed(tabId);
	return <Body seen={seen} retry={retry} />;
}

function Body({ seen, retry }: { seen: Seen; retry: () => void }) {
	if (seen.state === "loading") return <Loading />;
	if (seen.state === "failed") return <Unreachable error={seen.error} retry={retry} />;
	if (seen.state === "outdated") return <Outdated advice={seen.advice} retry={retry} />;
	if (seen.leads.length === 0) return <Empty viewers={seen.viewers} />;
	return <Leads viewers={seen.viewers} leads={seen.leads} />;
}

function Leads({ viewers, leads }: { viewers: number; leads: LeadViews[] }) {
	return (
		<div className="flex flex-col gap-3">
			<p className="px-1 text-body-sm text-mute">{tally(viewers, leads.length)}</p>
			<ul className="flex flex-col gap-4">
				{leads.map((viewed) => (
					<Lead key={viewed.lead.id} viewed={viewed} />
				))}
			</ul>
		</div>
	);
}

// One lead who viewed the user's profile, read top to bottom, their stage's icon (docs/warm.md,
// @xsocial/ui's `StageMark`) before their picture, as Linear puts a status before its title:
//
//   ◑ (avatar) Ziad Khattab                                  [→]
//              EBU Solutions Architect & Business Analyst @ e&
//   ─ VIEWED YOUR PROFILE
//   👁 about yesterday
//   👁 about 3 weeks ago
//
// The icon opens their profile in the tab beside the panel.
function Lead({ viewed }: { viewed: LeadViews }) {
	const leadName = viewed.lead.name ?? viewed.lead.linkedinUrl;
	return (
		<li className="flex flex-col gap-3 rounded-md border border-hairline bg-canvas-elevated p-4">
			<div className="flex items-start gap-2">
				<div className="flex min-w-0 flex-1 items-center gap-3">
					<StageMark stage={viewed.lead.stage} />
					<Avatar label={leadName} url={viewed.lead.pictureUrl} size="md" />
					<div className="min-w-0 flex-1">
						<p className="truncate text-label-sm text-ink">
							<bdi>{leadName}</bdi>
						</p>
						<Headline headline={viewed.views.at(0)?.headline ?? viewed.lead.headline} />
					</div>
				</div>
				<Open url={viewed.lead.linkedinUrl} label="Go to their profile" hint={BESIDE_THE_PANEL} />
			</div>
			<Views views={viewed.views} />
		</li>
	);
}

// What the lead does, as the page showed it with their latest view, else as Xsocial knows it.
function Headline({ headline }: { headline: string | null | undefined }) {
	if (!headline) return null;
	return (
		<p dir="auto" className="line-clamp-2 text-body-sm text-mute">
			{headline}
		</p>
	);
}

function Views({ views }: { views: ProfileView[] }) {
	if (views.length === 0) return null;
	return (
		<section className="flex flex-col gap-2 border-hairline border-t pt-3">
			<h3 className="font-mono text-eyebrow text-mute uppercase">Viewed your profile</h3>
			<ul className="flex flex-col gap-1">
				{views.map((view) => (
					<ViewItem key={view.id} view={view} />
				))}
			</ul>
		</section>
	);
}

function ViewItem({ view }: { view: ProfileView }) {
	const nowMs = Date.now();
	return (
		<li className="flex items-center gap-2 text-body-sm text-ink">
			<Eye className="size-4 shrink-0 text-mute" aria-hidden="true" />
			{whenViewed(view, (viewedAtMs) => ago(viewedAtMs, nowMs))}
		</li>
	);
}

// None of the page's viewers is a lead yet: the panel keeps reading the page, so one shows here
// once LinkedIn lists them.
function Empty({ viewers }: { viewers: number }) {
	return (
		<Notice tone="info" title="None of your leads here yet">
			{writeEmptyReason(viewers)}
		</Notice>
	);
}

// Writes why there is no lead to show:
//
//   0 → "When your leads view your profile, they show here as LinkedIn lists them."
//   9 → "9 viewers on this page · not one of your leads"
function writeEmptyReason(viewers: number): string {
	if (viewers === 0)
		return "When your leads view your profile, they show here as LinkedIn lists them.";
	return tally(viewers, 0);
}

// Two leads' shape while the page is read and the app answers: the lead, then their views.
function Loading() {
	return (
		<div className="flex flex-col gap-4">
			<span className="sr-only">Reading who viewed your profile</span>
			<LeadSkeleton />
			<LeadSkeleton />
		</div>
	);
}

function LeadSkeleton() {
	return (
		<div className="flex flex-col gap-3 rounded-md border border-hairline bg-canvas-elevated p-4">
			<div className="flex items-center gap-3">
				<Skeleton className="size-9 rounded-full" />
				<Skeleton className="h-4 w-32" />
				<Skeleton className="ms-auto size-8 rounded-full" />
			</div>
			<Skeleton className="h-4 w-40" />
		</div>
	);
}

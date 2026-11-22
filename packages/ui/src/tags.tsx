/** The most tags a row shows before "+2". */
const SHOWN_TAGS = 2;

/**
 * Tags on a list's row, as Linear's hairline pills with their dot: the first two, then how many
 * more; nothing for none. The row names them (a lead's or a company's tags, by their names), so
 * a tag removed meanwhile is simply not given.
 *
 *   ["Customer", "Hiring", "Partner", "Churned"] → 4 − 2 = 2 more: (• Customer) (• Hiring) +2
 */
export function TagPills({ names }: { names: readonly string[] }) {
	if (names.length === 0) return null;
	return (
		<span className="flex shrink-0 items-center gap-1">
			{names.slice(0, SHOWN_TAGS).map((name) => (
				<TagPill key={name} name={name} />
			))}
			<MoreTags count={names.length - SHOWN_TAGS} />
		</span>
	);
}

/** One tag, a hairline pill with its dot: "(• Customer)", a long name cut short with "…". */
function TagPill({ name }: { name: string }) {
	return (
		<span className="flex h-6 max-w-32 items-center gap-1.5 rounded-full border border-hairline px-2 text-body-sm text-body">
			<span aria-hidden="true" className="size-2 shrink-0 rounded-full bg-mute" />
			<span dir="auto" className="truncate">
				{name}
			</span>
		</span>
	);
}

/** How many tags the row leaves out, "+2"; nothing when it shows them all. */
function MoreTags({ count }: { count: number }) {
	if (count <= 0) return null;
	return <span className="text-body-sm text-mute">+{count}</span>;
}

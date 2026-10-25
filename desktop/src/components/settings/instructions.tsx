import { Group, Row } from "@/components/settings/card";

// Where the user's instructions went: into their strategy (docs/strategy.md, §5), with who they
// are, their voice and their words, on top of the org's. Edited there, in Content › Strategy
// under their name; the agent and Claude Desktop change them in its draft there too
// (set_member_strategy_item).
//
//   Writing for you
//   ┌──────────────────────────────────────────────────────────────┐
//   │ Your instructions                         Content › Strategy │
//   │ They live in your strategy now, beside who you are, …         │
//   └──────────────────────────────────────────────────────────────┘
export function Instructions() {
	return (
		<Group title="Writing for you">
			<Row
				label="Your instructions"
				help="They live in your strategy now, beside who you are, your voice and your words, on top of the org's: pick yourself under Members, then Anything else."
			>
				<span className="text-body-sm text-ink">Content › Strategy</span>
			</Row>
		</Group>
	);
}

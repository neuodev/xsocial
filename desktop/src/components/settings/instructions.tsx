import { Card } from "@/components/settings/card";

// Where the user's instructions went: into their strategy (docs/strategy.md, §5), with who they
// are, their voice and their words, on top of the org's. Edited there, in Content › Strategy
// under their name; the agent and Claude Desktop change them there too (update_member_strategy).
export function Instructions() {
	return (
		<Card
			title="Your instructions"
			help="They live in your strategy now, beside who you are, your voice and your words, on top of the org's."
		>
			<p className="text-body-md text-body">
				Open <span className="text-ink">Content › Strategy</span> and pick yourself under Members:
				they are under <span className="text-ink">Anything else</span>.
			</p>
		</Card>
	);
}

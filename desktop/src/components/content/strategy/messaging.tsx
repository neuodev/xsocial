import type { Messaging, Proof } from "@xsocial/common";
import {
	Add,
	Field,
	Item,
	NoneYet,
	RequiredText,
	Rows,
	Section,
	Text,
} from "@/components/content/strategy/fields";
import { removed, replaced } from "@/components/content/strategy/form";

type Message = Messaging["messages"][number];

// What the org says (docs/strategy.md, §4.2, the messaging house): its value proposition, and up
// to 5 key messages, each with its proof points, which are the only facts about the org a writer
// may state.
//
//   Messages
//   Value proposition   Payroll done right, without a payroll team.
//   ┌ Compliance is built in.                                                 × ┐
//   │ ┌ 1,200 companies run payroll on Ledgerly · billing · 2026-10         × ┐ │
//   │ + Add a proof point                                                       │
//   └────────────────────────────────────────────────────────────────────────────┘
export function MessagingCard({
	messaging,
	onChange,
}: {
	messaging: Messaging;
	onChange: (messaging: Messaging) => void;
}) {
	const { messages } = messaging;
	return (
		<Section
			title="Messages"
			help="What you say, and the proof that lets you say it: its facts are the only ones about you a writer states."
		>
			<Field name="Value proposition">
				<Text
					value={messaging.valueProposition}
					onChange={(valueProposition) => onChange({ ...messaging, valueProposition })}
					label="The value proposition"
					placeholder="Payroll done right, without a payroll team."
				/>
			</Field>
			<Field name="Key messages">
				<NoneYet items={messages} />
				<Rows
					items={messages}
					row={(message, at) => (
						<MessageItem
							message={message}
							onChange={(changed) =>
								onChange({ ...messaging, messages: replaced(messages, at, changed) })
							}
							onRemove={() => onChange({ ...messaging, messages: removed(messages, at) })}
						/>
					)}
				/>
				<Add
					label="Add a message"
					room={messages.length < 5}
					onAdd={() => onChange({ ...messaging, messages: [...messages, { text: "", proof: [] }] })}
				/>
			</Field>
		</Section>
	);
}

function MessageItem({
	message,
	onChange,
	onRemove,
}: {
	message: Message;
	onChange: (message: Message) => void;
	onRemove: () => void;
}) {
	const { proof } = message;
	return (
		<Item label={`the message ${message.text}`} onRemove={onRemove}>
			<RequiredText
				value={message.text}
				onChange={(text) => onChange({ ...message, text })}
				label="The message"
				placeholder="Compliance is built in."
			/>
			<Field name="Proof">
				<Rows
					items={proof}
					row={(each, at) => (
						<ProofItem
							proof={each}
							onChange={(changed) => onChange({ ...message, proof: replaced(proof, at, changed) })}
							onRemove={() => onChange({ ...message, proof: removed(proof, at) })}
						/>
					)}
				/>
				<Add
					label="Add a proof point"
					room={proof.length < 5}
					onAdd={() =>
						onChange({
							...message,
							proof: [...proof, { claim: "", evidence: null, source: null, asOf: null }],
						})
					}
				/>
			</Field>
		</Item>
	);
}

function ProofItem({
	proof,
	onChange,
	onRemove,
}: {
	proof: Proof;
	onChange: (proof: Proof) => void;
	onRemove: () => void;
}) {
	return (
		<Item label="this proof point" onRemove={onRemove}>
			<RequiredText
				value={proof.claim}
				onChange={(claim) => onChange({ ...proof, claim })}
				label="The claim"
				placeholder="1,200 companies run payroll on Ledgerly"
			/>
			<div className="grid grid-cols-[1fr_1fr_7rem] gap-2">
				<Text
					value={proof.evidence}
					onChange={(evidence) => onChange({ ...proof, evidence })}
					label="What shows it"
					placeholder="billing, October 2026"
				/>
				<Text
					value={proof.source}
					onChange={(source) => onChange({ ...proof, source })}
					label="Where it is shown"
					placeholder="https://…"
				/>
				<Text
					value={proof.asOf}
					onChange={(asOf) => onChange({ ...proof, asOf })}
					label="The month it was true in"
					placeholder="2026-10"
				/>
			</div>
		</Item>
	);
}

import { Dialog, IconButton, Skeleton } from "@xsocial/ui";
import { Braces } from "lucide-react";
import { useState } from "react";

import { api } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { useAdvanced } from "@/hooks/advanced";
import { useCommand } from "@/hooks/command";

// A proposal's transcript, behind a small button at the end of the line above it: what the AI
// engine was given and did while writing it, as JSON, in a dialog. Only with the advanced
// setting on (Settings, then Advanced); nothing otherwise.
export function Transcript({ proposalId }: { proposalId: string }) {
	const advanced = useAdvanced();
	const [open, setOpen] = useState(false);
	if (!advanced) return null;
	return (
		<div className="flex justify-end">
			<IconButton
				label="Transcript"
				hint="What the AI engine was given and did while writing this, as JSON."
				icon={<Braces aria-hidden="true" />}
				onClick={() => setOpen(true)}
			/>
			<Dialog
				open={open}
				onOpenChange={setOpen}
				title="Transcript"
				description="The system prompt, the question, the schema of the answer, the tools and folders it could read, and every message of each attempt, tool calls and their results included."
			>
				<Body proposalId={proposalId} />
			</Dialog>
		</div>
	);
}

// The transcript itself, read when the dialog opens: indented JSON, as stored.
function Body({ proposalId }: { proposalId: string }) {
	const [transcript] = useCommand(() => api.proposalTranscript(proposalId), proposalId);
	if (transcript.state === "loading") return <BodySkeleton />;
	if (transcript.state === "failed") return <Unavailable what="the transcript" />;
	if (transcript.data === null) {
		return (
			<p className="text-body-md text-mute">
				No transcript yet: it is kept once the proposal is written, and was not for proposals
				written before.
			</p>
		);
	}
	return (
		<pre className="whitespace-pre-wrap break-words rounded-sm bg-hairline-soft p-3 font-mono text-body-sm text-body">
			{JSON.stringify(transcript.data, null, 2)}
		</pre>
	);
}

function BodySkeleton() {
	return (
		<div className="flex flex-col gap-2">
			<Skeleton className="h-4 w-1/3" label="Loading the transcript" />
			<Skeleton className="h-4 w-2/3" />
			<Skeleton className="h-4 w-1/2" />
		</div>
	);
}

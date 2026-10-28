import type { Said } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import type { Wire } from "@/live/room";
import { takingTurns } from "@/live/turns";

// A socket's wire that records what is said on it, and can say the socket came back.
function recording() {
	const said: Said[] = [];
	const resets = new Set<() => void>();
	const wire: Wire = {
		say: (one) => said.push(one),
		hear: () => () => {},
		reset: (listener) => {
			resets.add(listener);
			return () => resets.delete(listener);
		},
	};
	const reconnect = () => {
		for (const reset of resets) reset();
	};
	return { wire, said, reconnect };
}

const ISSUE = { kind: "issue" as const, id: "i1" };
const REF = { kind: "ref" as const, id: "r1" };

describe("takingTurns", () => {
	it("lets only the room made last speak on the socket", () => {
		const socket = recording();
		const turn = takingTurns(socket.wire);
		const issue = turn();
		issue.wire.say({ type: "open", item: ISSUE });
		const ref = turn();
		ref.wire.say({ type: "open", item: REF });

		issue.wire.say({ type: "update", data: "AQI=" });
		ref.wire.say({ type: "update", data: "AwQ=" });

		expect(socket.said).toEqual([
			{ type: "open", item: ISSUE },
			{ type: "open", item: REF },
			{ type: "update", data: "AwQ=" },
		]);
	});

	it("opens the room under the last again once that one closed", () => {
		const socket = recording();
		const turn = takingTurns(socket.wire);
		const issue = turn();
		issue.wire.reset(() => issue.wire.say({ type: "open", item: ISSUE }));
		const ref = turn();

		ref.wire.say({ type: "close" });
		ref.done();

		expect(socket.said).toEqual([{ type: "close" }, { type: "open", item: ISSUE }]);
	});

	it("keeps the room with the socket as one under it closes, whose close goes nowhere", () => {
		const socket = recording();
		const turn = takingTurns(socket.wire);
		const issue = turn();
		const reopened: string[] = [];
		const ref = turn();
		ref.wire.reset(() => reopened.push("ref"));

		issue.wire.say({ type: "close" });
		issue.done();
		ref.wire.say({ type: "update", data: "AwQ=" });

		expect(socket.said).toEqual([{ type: "update", data: "AwQ=" }]);
		expect(reopened).toEqual([]);
	});

	it("opens every room again as the socket comes back, the last alone heard", () => {
		const socket = recording();
		const turn = takingTurns(socket.wire);
		const issue = turn();
		issue.wire.reset(() => issue.wire.say({ type: "open", item: ISSUE }));
		const ref = turn();
		ref.wire.reset(() => ref.wire.say({ type: "open", item: REF }));

		socket.reconnect();

		expect(socket.said).toEqual([{ type: "open", item: REF }]);
	});
});

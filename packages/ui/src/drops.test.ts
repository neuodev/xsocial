import { describe, expect, it } from "vitest";

import { refuseStray } from "@/drops";

// A drag as the window hears it, taken already by a drop zone under it or not.
function drag(taken: boolean) {
	const dataTransfer: { dropEffect: DataTransfer["dropEffect"] } = { dropEffect: "copy" };
	const event = {
		defaultPrevented: taken,
		dataTransfer,
		preventDefault: () => {
			event.defaultPrevented = true;
		},
	};
	return event;
}

describe("refuseStray", () => {
	it("refuses a drag no drop zone took, so the file never opens in the window", () => {
		const stray = drag(false);
		refuseStray(stray);
		expect(stray.defaultPrevented).toBe(true);
		expect(stray.dataTransfer.dropEffect).toBe("none");
	});

	it("leaves one a drop zone took as it is", () => {
		const taken = drag(true);
		refuseStray(taken);
		expect(taken.dataTransfer.dropEffect).toBe("copy");
	});
});

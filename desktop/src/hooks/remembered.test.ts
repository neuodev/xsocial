import { afterEach, describe, expect, it, vi } from "vitest";
import { z } from "zod";

import { recalled } from "@/hooks/remembered";

// The webview's storage, holding `kept`.
function storage(kept: Record<string, string>) {
	vi.stubGlobal("localStorage", { getItem: (key: string) => kept[key] ?? null });
}

const Section = z.enum(["ideas", "refs", "channels"]);

afterEach(() => vi.unstubAllGlobals());

describe("recalled", () => {
	it("reads back what was kept", () => {
		storage({ section: JSON.stringify("refs") });
		expect(recalled("section", Section, "ideas")).toBe("refs");
	});

	it("opens on the first place when nothing was kept, or what was no longer fits", () => {
		storage({ gone: JSON.stringify("drafts"), broken: "{not json" });
		expect(recalled("section", Section, "ideas")).toBe("ideas");
		expect(recalled("gone", Section, "ideas")).toBe("ideas");
		expect(recalled("broken", Section, "ideas")).toBe("ideas");
	});

	it("opens on the first place when storage can't be read", () => {
		vi.stubGlobal("localStorage", {
			getItem: () => {
				throw new Error("denied");
			},
		});
		expect(recalled("section", Section, "ideas")).toBe("ideas");
	});
});

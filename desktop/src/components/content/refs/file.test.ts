import { describe, expect, it } from "vitest";

import { changeOf } from "@/components/content/refs/file";

describe("changeOf", () => {
	it("changes the one property written, an empty one taken off", () => {
		expect(changeOf("title", "Stripe pricing")).toEqual({ title: "Stripe pricing" });
		expect(changeOf("url", "")).toEqual({ url: "" });
		expect(changeOf("source", "Stripe's blog")).toEqual({ source: "Stripe's blog" });
	});
});

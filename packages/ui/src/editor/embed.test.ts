import { describe, expect, it } from "vitest";

import { assetId, embedAt, embedding, embedStart, onTheWeb, sizeOf } from "@/editor/embed";

describe("embedAt", () => {
	it("reads an embed on a line of its own, with the blank lines after it", () => {
		expect(embedAt("![team.png](asset:01)\n\nNext")).toEqual({
			raw: "![team.png](asset:01)\n\n",
			embedded: { name: "team.png", src: "asset:01" },
		});
		expect(embedAt("![](https://acme.com/a.jpg)")).toEqual({
			raw: "![](https://acme.com/a.jpg)",
			embedded: { name: "", src: "https://acme.com/a.jpg" },
		});
	});

	it("reads a name in any script", () => {
		expect(embedAt("![فريق العمل.png](asset:01)")?.embedded.name).toBe("فريق العمل.png");
	});

	it("leaves an image within a sentence to markdown", () => {
		expect(embedAt("See ![a](asset:01) here")).toBeNull();
		expect(embedAt("![a](asset:01) and more")).toBeNull();
		expect(embedAt("Hi")).toBeNull();
	});
});

describe("embedStart", () => {
	it("finds where an embed's line could start", () => {
		expect(embedStart("![a](asset:01)")).toBe(0);
		expect(embedStart("Hi\n![a](asset:01)")).toBe(3);
		expect(embedStart("Hi")).toBe(-1);
	});
});

describe("embedding", () => {
	it("writes an embed back as it was read", () => {
		const line = embedding({ name: "team.png", src: "asset:01" });
		expect(line).toBe("![team.png](asset:01)");
		expect(embedAt(line)?.embedded).toEqual({ name: "team.png", src: "asset:01" });
	});

	it("drops brackets from the name, which would end it early", () => {
		expect(embedding({ name: "plan [v2].pdf", src: "asset:02" })).toBe("![plan v2.pdf](asset:02)");
	});
});

describe("assetId", () => {
	it("reads an asset's id from its address, and nothing from any other", () => {
		expect(assetId("asset:0192f3a1")).toBe("0192f3a1");
		expect(assetId("https://acme.com/team.png")).toBeNull();
		expect(assetId("asset:")).toBeNull();
	});
});

describe("onTheWeb", () => {
	it("knows a picture on the web", () => {
		expect(onTheWeb("https://acme.com/a.jpg")).toBe(true);
		expect(onTheWeb("HTTP://acme.com/a.jpg")).toBe(true);
		expect(onTheWeb("asset:01")).toBe(false);
		expect(onTheWeb("data:image/png;base64,AAAA")).toBe(false);
	});
});

describe("sizeOf", () => {
	it("says how big a file is", () => {
		expect(sizeOf(512)).toBe("1 KB");
		expect(sizeOf(48213)).toBe("47 KB");
		expect(sizeOf(2516582)).toBe("2.4 MB");
		expect(sizeOf(52428800)).toBe("50 MB");
	});
});

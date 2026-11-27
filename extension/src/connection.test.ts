// @vitest-environment happy-dom
import { readFileSync } from "node:fs";
import path from "node:path";
import { afterEach, describe, expect, it } from "vitest";

import {
	type ConnectionClues,
	decideConnectionState,
	gatherConnectionClues,
	readDegree,
} from "@/connection";

/** The languages the saved pages are in (fixtures/header/en/, ar/). */
type Language = "en" | "ar";

/** Shows the saved page `kind` in `language` as the document. */
function showSavedPage(language: Language, kind: string) {
	const pagePath = path.join(import.meta.dirname, "fixtures", "header", language, `${kind}.html`);
	document.body.innerHTML = readFileSync(pagePath, "utf8");
}

/** Gathers the clues of the saved page `kind` in `language`, the profile at `profilePath` open. */
function readSavedPage(language: Language, kind: string, profilePath: string) {
	showSavedPage(language, kind);
	return gatherConnectionClues(profilePath);
}

/** Decides the connection of the saved page `kind` in `language`; null without clues. */
function decideSavedPage(language: Language, kind: string, profilePath: string) {
	const clues = readSavedPage(language, kind, profilePath);
	if (clues === null) return null;
	return decideConnectionState(clues);
}

afterEach(() => {
	document.body.innerHTML = "";
});

describe.each<Language>(["en", "ar"])("a LinkedIn profile's connection, in %s", (language) => {
	it("reads a 1st-degree connection as connected", () => {
		expect(readSavedPage(language, "first", "/in/hendebrahim/")).toMatchObject({
			canInvite: false,
			isPending: false,
			isOwnProfile: false,
		});
		expect(decideSavedPage(language, "first", "/in/hendebrahim/")).toBe("connected");
	});

	it("reads a 2nd degree whose Follow comes first, Connect further down, as not connected", () => {
		expect(readSavedPage(language, "follow", "/in/a7madkhatab/")).toMatchObject({
			canInvite: true,
			isPending: false,
		});
		expect(decideSavedPage(language, "follow", "/in/a7madkhatab/")).toBe("not-connected");
	});

	it("reads a pending invitation as invited", () => {
		expect(readSavedPage(language, "pending", "/in/huda-ibrahim-7a137b318/")).toMatchObject({
			canInvite: false,
			isPending: true,
		});
		expect(decideSavedPage(language, "pending", "/in/huda-ibrahim-7a137b318/")).toBe("invited");
	});

	it("reads a 3rd degree, its Connect hidden in More, as not connected", () => {
		expect(readSavedPage(language, "third", "/in/rahmaessamsayed/")).toMatchObject({
			canInvite: false,
			isPending: false,
		});
		expect(decideSavedPage(language, "third", "/in/rahmaessamsayed/")).toBe("not-connected");
	});

	it("gives no reading on one's own profile", () => {
		expect(readSavedPage(language, "own", "/in/neuodev/")?.isOwnProfile).toBe(true);
		expect(decideSavedPage(language, "own", "/in/neuodev/")).toBeNull();
	});

	it("gives no clues while the page shows another profile", () => {
		expect(readSavedPage(language, "first", "/in/someone-else/")).toBeNull();
	});
});

describe("the degree beside the name", () => {
	it("is the one LinkedIn shows, in English and in Arabic words", () => {
		expect(readSavedPage("en", "first", "/in/hendebrahim/")?.degree).toBe("· 1st");
		expect(readSavedPage("en", "follow", "/in/a7madkhatab/")?.degree).toBe("· 2nd");
		expect(readSavedPage("ar", "first", "/in/hendebrahim/")?.degree).toBe("· من الدرجة الأولى");
		expect(readSavedPage("ar", "third", "/in/rahmaessamsayed/")?.degree).toBe(
			"• من الدرجة الثالثة",
		);
	});

	it("reads as its number, from Latin or Arabic-Indic digits or Arabic ordinals", () => {
		expect(readDegree("· 1st")).toBe(1);
		expect(readDegree("· 3rd+")).toBe(3);
		expect(readDegree("· ٢")).toBe(2);
		expect(readDegree("• من الدرجة الثانية")).toBe(2);
		expect(readDegree("· first")).toBeNull();
		expect(readDegree(null)).toBeNull();
	});
});

describe("pages that might mislead it", () => {
	it("reads a 2nd degree whose Connect comes first as not connected", () => {
		expect(decideSavedPage("en", "connect", "/in/huda-ibrahim-7a137b318/")).toBe("not-connected");
	});

	it("takes no name linked to the profile for Pending", () => {
		expect(readSavedPage("ar", "namelink", "/in/ihabelsherif/")).toMatchObject({
			isPending: false,
			canInvite: true,
		});
		expect(decideSavedPage("ar", "namelink", "/in/ihabelsherif/")).toBe("not-connected");
	});

	it("gives no clues before the top card shows", () => {
		document.body.innerHTML = "<main><p>Loading…</p></main>";
		expect(gatherConnectionClues("/in/hendebrahim/")).toBeNull();
	});
});

describe("deciding the connection from its clues", () => {
	const noClues: ConnectionClues = {
		isOwnProfile: false,
		degree: null,
		canInvite: false,
		isPending: false,
	};

	it("gives no reading for a layout it does not know", () => {
		expect(decideConnectionState(noClues)).toBeNull();
	});

	it("reads Pending before the degree, which still says 2nd", () => {
		expect(decideConnectionState({ ...noClues, degree: "· 2nd", isPending: true })).toBe("invited");
	});
});

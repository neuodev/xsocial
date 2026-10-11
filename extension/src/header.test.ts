import { describe, expect, it } from "vitest";

import { details, type Header } from "@/header";

// The header of a profile as LinkedIn drew it (read from a saved copy).
const header: Header = {
	title: "Ahmed Ghait | LinkedIn",
	heading: "Ahmed Ghait",
	lines: [
		"I build the durable systems AI runs on — Systems Architect at Aguru AI",
		"El Sheikh Zaid, Al Jizah, Egypt",
		"·",
		"Contact info",
		"4,676 followers",
		"·",
		"500+ connections",
		"Private to you",
	],
};

describe("details", () => {
	it("reads the name, headline and location", () => {
		expect(details(header)).toEqual({
			name: "Ahmed Ghait",
			headline: "I build the durable systems AI runs on — Systems Architect at Aguru AI",
			location: "El Sheikh Zaid, Al Jizah, Egypt",
		});
	});

	it("reads a profile without a location, not taking Contact info for one", () => {
		const lines = ["Recruiter at Acme", "·", "Contact info", "1.2K followers"];
		expect(details({ ...header, lines })).toEqual({
			name: "Ahmed Ghait",
			headline: "Recruiter at Acme",
			location: null,
		});
	});

	it("reads a profile with no line about them", () => {
		const lines = ["500+ connections"];
		expect(details({ ...header, lines })).toEqual({
			name: "Ahmed Ghait",
			headline: null,
			location: null,
		});
	});

	it("waits while the header still shows the profile before", () => {
		expect(details({ ...header, heading: "Someone Else" })).toBeNull();
	});

	it("reads nothing from a title without a name", () => {
		expect(details({ ...header, title: "LinkedIn" })).toBeNull();
	});

	it("matches a title with an unread count", () => {
		expect(details({ ...header, title: "(3) Ahmed Ghait | LinkedIn" })?.name).toBe("Ahmed Ghait");
	});
});

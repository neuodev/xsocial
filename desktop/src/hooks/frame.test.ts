import { describe, expect, it } from "vitest";

import { type Detail, pathOf } from "@/hooks/frame";

// A step named `name` at `at`, its back written down in `pressed` when pressed.
function step(name: string | null, at: number, pressed: string[]): Detail {
	return { name, at, onBack: () => pressed.push(name ?? "new chat") };
}

// The path's names, and what pressing each one does (the back it calls, "none" for none).
function walked(trail: string[], details: Detail[], pressed: string[]) {
	return pathOf(trail, details).map((each) => {
		if (each.onBack === null) return `${each.name}: none`;
		pressed.length = 0;
		each.onBack();
		return `${each.name}: ${pressed.join("")}`;
	});
}

describe("the bar's path", () => {
	it("is the trail alone with nothing open", () => {
		expect(walked(["Leads"], [], [])).toEqual(["Leads: none"]);
	});

	it("names what is open after the trail, which goes back from it", () => {
		const pressed: string[] = [];
		expect(walked(["Leads"], [step("Jane Doe", 1, pressed)], pressed)).toEqual([
			"Leads: Jane Doe",
			"Jane Doe: none",
		]);
	});

	it("names what is open within what is open, in the order they nest", () => {
		const pressed: string[] = [];
		// Taken in another order than they nest: the issue's first, the project's last.
		const details = [
			step("#15 Evaluate", 9, pressed),
			step("Issues", 4, pressed),
			step("Hiring", 3, pressed),
		];
		expect(walked(["Work", "Projects"], details, pressed)).toEqual([
			"Work: Hiring",
			"Projects: Hiring",
			"Hiring: Issues",
			"Issues: #15 Evaluate",
			"#15 Evaluate: none",
		]);
	});

	it("adds nothing for a step with no name, which every step goes back by", () => {
		const pressed: string[] = [];
		expect(walked(["Agent"], [step(null, 2, pressed)], pressed)).toEqual(["Agent: new chat"]);
	});
});

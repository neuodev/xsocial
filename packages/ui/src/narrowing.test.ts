import { describe, expect, it, vi } from "vitest";

import {
	type AnyOf,
	clearFilter,
	findHits,
	isNarrowed,
	type OneOf,
	pickChoice,
	toggleValue,
	writeAppliedLabel,
	writeChipVerb,
} from "@/narrowing";

/** The Status filter, of one choice, at `value`, its picks handed to `onChange`. */
const status = (value: string, onChange = vi.fn()): OneOf => ({
	label: "Status",
	icon: null,
	all: "all",
	value,
	options: [
		{ value: "all", label: "Any status", count: 3 },
		{ value: "active", label: "Active", count: 2 },
		{ value: "quiet", label: "Quiet", count: 1 },
	],
	onChange,
});

/** The Lead tag filter, of several choices, ticking `values`, its ticks handed to `onChange`. */
const leadTag = (values: string[], onChange = vi.fn()): AnyOf => ({
	label: "Lead tag",
	icon: null,
	multiple: true,
	values,
	options: [
		{ value: "champion", label: "Champion", count: null },
		{ value: "buyer", label: "Buyer", count: null },
	],
	onChange,
});

describe("isNarrowed", () => {
	it("narrows by a choice other than all, or by any choice ticked", () => {
		expect(isNarrowed(status("active"))).toBe(true);
		expect(isNarrowed(status("all"))).toBe(false);
		expect(isNarrowed(leadTag(["buyer"]))).toBe(true);
		expect(isNarrowed(leadTag([]))).toBe(false);
	});
});

describe("writeAppliedLabel and writeChipVerb", () => {
	it("names the choice chosen, or those ticked in the options' order", () => {
		expect([writeAppliedLabel(status("active")), writeChipVerb(status("active"))]).toEqual([
			"Active",
			"is",
		]);
		const bothTags = leadTag(["buyer", "champion"]);
		expect([writeAppliedLabel(bothTags), writeChipVerb(bothTags)]).toEqual([
			"Champion, Buyer",
			"is any of",
		]);
		expect([writeAppliedLabel(leadTag(["buyer"])), writeChipVerb(leadTag(["buyer"]))]).toEqual([
			"Buyer",
			"is",
		]);
	});

	it("says how many once more than two are ticked, the filter's name pluralized", () => {
		const threeStages: AnyOf = {
			label: "Stage",
			icon: null,
			multiple: true,
			values: ["warm", "new", "cold"],
			options: [
				{ value: "warm", label: "Warm", count: null },
				{ value: "new", label: "New", count: null },
				{ value: "cold", label: "Cold", count: null },
			],
			onChange: vi.fn(),
		};
		const threeStatuses: AnyOf = { ...threeStages, label: "Status" };

		expect(writeAppliedLabel(threeStages)).toBe("3 stages");
		expect(writeAppliedLabel(threeStatuses)).toBe("3 statuses");
		expect(writeChipVerb(threeStages)).toBe("is any of");
	});

	it("names nothing while the filter narrows nothing", () => {
		expect(writeAppliedLabel(status("all"))).toBe("");
		expect(writeAppliedLabel(leadTag([]))).toBe("");
	});
});

describe("pickChoice", () => {
	it("chooses another choice in place of the one chosen, nothing for the same", () => {
		const onChange = vi.fn();
		pickChoice(status("all", onChange), "active");
		pickChoice(status("active", onChange), "active");

		expect(onChange.mock.calls).toEqual([["active"]]);
	});

	it("ticks a choice not ticked and unticks one that was", () => {
		const onChange = vi.fn();
		pickChoice(leadTag(["champion"], onChange), "buyer");
		pickChoice(leadTag(["champion", "buyer"], onChange), "champion");

		expect(onChange.mock.calls).toEqual([[["champion", "buyer"]], [["buyer"]]]);
	});
});

describe("toggleValue", () => {
	it("adds a value missing and takes out one present", () => {
		expect(toggleValue(["a"], "b")).toEqual(["a", "b"]);
		expect(toggleValue(["a", "b"], "a")).toEqual(["b"]);
	});
});

describe("clearFilter", () => {
	it("puts a filter back to all, or unticks every choice, and leaves one narrowing nothing", () => {
		const onChange = vi.fn();
		clearFilter(status("active", onChange));
		clearFilter(leadTag(["buyer"], onChange));
		clearFilter(status("all", onChange));
		clearFilter(leadTag([], onChange));

		expect(onChange.mock.calls).toEqual([["all"], [[]]]);
	});
});

describe("findHits", () => {
	it("finds every choice holding the words typed, but a filter's all", () => {
		const found = (typed: string) =>
			findHits([status("all"), leadTag([])], typed).map(
				(hit) => `${hit.group.label}: ${hit.option.label}`,
			);

		expect(found("act")).toEqual(["Status: Active"]);
		expect(found("status")).toEqual(["Status: Active", "Status: Quiet"]);
		expect(found("lead tag")).toEqual(["Lead tag: Champion", "Lead tag: Buyer"]);
		expect(found("zzz")).toEqual([]);
	});
});

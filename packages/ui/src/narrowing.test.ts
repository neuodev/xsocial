import { describe, expect, it, vi } from "vitest";

import {
	type AnyOf,
	appliedLabel,
	chipVerb,
	clear,
	hitsOf,
	isNarrowed,
	type OneOf,
	pick,
	toggled,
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

describe("appliedLabel and chipVerb", () => {
	it("names the choice chosen, or those ticked in the options' order", () => {
		expect([appliedLabel(status("active")), chipVerb(status("active"))]).toEqual(["Active", "is"]);
		const both = leadTag(["buyer", "champion"]);
		expect([appliedLabel(both), chipVerb(both)]).toEqual(["Champion, Buyer", "is any of"]);
		expect([appliedLabel(leadTag(["buyer"])), chipVerb(leadTag(["buyer"]))]).toEqual([
			"Buyer",
			"is",
		]);
	});

	it("names nothing while the filter narrows nothing", () => {
		expect(appliedLabel(status("all"))).toBe("");
		expect(appliedLabel(leadTag([]))).toBe("");
	});
});

describe("pick", () => {
	it("chooses another choice in place of the one chosen, nothing for the same", () => {
		const onChange = vi.fn();
		pick(status("all", onChange), "active");
		pick(status("active", onChange), "active");

		expect(onChange.mock.calls).toEqual([["active"]]);
	});

	it("ticks a choice not ticked and unticks one that was", () => {
		const onChange = vi.fn();
		pick(leadTag(["champion"], onChange), "buyer");
		pick(leadTag(["champion", "buyer"], onChange), "champion");

		expect(onChange.mock.calls).toEqual([[["champion", "buyer"]], [["buyer"]]]);
	});
});

describe("toggled", () => {
	it("adds a value missing and takes out one present", () => {
		expect(toggled(["a"], "b")).toEqual(["a", "b"]);
		expect(toggled(["a", "b"], "a")).toEqual(["b"]);
	});
});

describe("clear", () => {
	it("puts a filter back to all, or unticks every choice, and leaves one narrowing nothing", () => {
		const onChange = vi.fn();
		clear(status("active", onChange));
		clear(leadTag(["buyer"], onChange));
		clear(status("all", onChange));
		clear(leadTag([], onChange));

		expect(onChange.mock.calls).toEqual([["all"], [[]]]);
	});
});

describe("hitsOf", () => {
	it("finds every choice holding the words typed, but a filter's all", () => {
		const found = (typed: string) =>
			hitsOf([status("all"), leadTag([])], typed).map(
				(hit) => `${hit.group.label}: ${hit.option.label}`,
			);

		expect(found("act")).toEqual(["Status: Active"]);
		expect(found("status")).toEqual(["Status: Active", "Status: Quiet"]);
		expect(found("lead tag")).toEqual(["Lead tag: Champion", "Lead tag: Buyer"]);
		expect(found("zzz")).toEqual([]);
	});
});

import { describe, expect, it } from "vitest";

import { keyOf } from "@/agent/choices";
import { commandChoices, commandText } from "@/agent/commands";

// The names of the commands offered for what was typed after "/".
function named(query: string): string[] {
	return commandChoices(query).map((choice) => keyOf(choice));
}

describe("commandChoices", () => {
	it("offers every command for a bare slash, and those a start of a name narrows to", () => {
		expect(named("")).toEqual(["command:compact"]);
		expect(named("comp")).toEqual(["command:compact"]);
		expect(named("COMP")).toEqual(["command:compact"]);
		expect(named("zz")).toEqual([]);
	});

	it("offers nothing once a command's whole name is typed, so Enter sends it", () => {
		expect(named("compact")).toEqual([]);
	});

	it("files them under Commands", () => {
		expect(commandChoices("").map((choice) => choice.section)).toEqual(["Commands"]);
	});
});

describe("commandText", () => {
	it("writes the command's name after a slash, and a space", () => {
		const [choice] = commandChoices("");
		if (choice?.kind !== "command") throw new Error("expected a command");
		expect(commandText(choice.command)).toBe("/compact ");
	});
});

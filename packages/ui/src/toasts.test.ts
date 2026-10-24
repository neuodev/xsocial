import { describe, expect, it } from "vitest";

import { parts } from "@/toasts";

describe("parts", () => {
	it("takes what went wrong as the title and the rest as the detail", () => {
		expect(
			parts(
				"could not reach Publora: error sending request for url (https://api.publora.com/api/v1/platform-connections)",
			),
		).toEqual({
			title: "Could not reach Publora",
			detail: "error sending request for url (https://api.publora.com/api/v1/platform-connections)",
		});
	});

	it("puts the address the server could not be reached at in the detail", () => {
		expect(
			parts(
				"Xsocial couldn't reach its server, check your connection: error sending request for url (http://127.0.0.1:8797/v1/orgs/o/publications)",
			),
		).toEqual({
			title: "Xsocial couldn't reach its server, check your connection",
			detail: "error sending request for url (http://127.0.0.1:8797/v1/orgs/o/publications)",
		});
	});

	it("splits at the first colon only", () => {
		expect(parts("the database failed: no such table: leads")).toEqual({
			title: "The database failed",
			detail: "no such table: leads",
		});
	});

	it("keeps a message with no cause whole, as the title", () => {
		expect(parts("no such lead")).toEqual({ title: "No such lead", detail: null });
	});

	it("has no detail when nothing follows the colon", () => {
		expect(parts("could not save: ")).toEqual({ title: "Could not save", detail: null });
	});
});

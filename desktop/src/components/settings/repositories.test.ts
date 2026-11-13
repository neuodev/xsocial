import { RepositoryIdSchema } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import type { Repository } from "@/api";
import {
	changedRepositories,
	fullName,
	isPending,
	pendingRepository,
} from "@/components/settings/repositories";

/** A saved repository, its id its name, without context: acme/app "API". */
function repository(owner: string, name: string, description = "It"): Repository {
	return {
		id: RepositoryIdSchema.parse(name),
		owner,
		name,
		description,
		context: null,
		createdAt: 0,
		updatedAt: 0,
	};
}

/** acme/app, "API". */
const app = repository("acme", "app", "API");

/** acme/www, "It". */
const www = repository("acme", "www");

describe("changedRepositories", () => {
	it("lists a repository added last", () => {
		expect(changedRepositories([app], { kind: "added", repository: www })).toEqual([app, www]);
	});

	it("keeps a repository edited in its place, with what is said of it", () => {
		const edited = changedRepositories([app, www], {
			kind: "edited",
			name: "acme/app",
			description: "App",
			context: "Tags are v1.2.3",
		});
		expect(edited).toEqual([{ ...app, description: "App", context: "Tags are v1.2.3" }, www]);
	});

	it("leaves a repository removed out", () => {
		expect(changedRepositories([app, www], { kind: "removed", name: "acme/app" })).toEqual([www]);
	});
});

describe("pendingRepository", () => {
	it("reads the owner and name from a name or an address", () => {
		for (const typed of ["acme/app", "https://github.com/acme/app/"]) {
			const pending = pendingRepository({ typed, description: "It", context: null, at: 5 });
			expect(fullName(pending)).toBe("acme/app");
			expect(isPending(pending)).toBe(true);
		}
	});
});

// @vitest-environment happy-dom
import { describe, expect, it } from "vitest";

import { searchResults } from "@/search";

// A result as LinkedIn's people search renders it (October 2026), with its hashed classes left
// out: they are never read. Made-up people.
function result({ slug, name, extra = "" }: { slug: string; name: string; extra?: string }) {
	return `
		<div role="listitem">
			<a href="https://www.linkedin.com/in/${slug}/">
				<figure role="img" aria-label="${name}"><img src="https://media.licdn.com/${slug}.jpg"></figure>
			</a>
			<div>
				<p><a href="https://www.linkedin.com/in/${slug}/"></a><a href="https://www.linkedin.com/in/${slug}/">${name}<span role="img"> </span></a><span> • 2nd</span></p>
				${extra}
				<p><span><a href="https://www.linkedin.com/in/someone-else/">Someone Else</a> &amp; 12 other mutual connections</span></p>
				<p><span> · <a href="https://www.linkedin.com/search/results/people/?followerOf=x">3,120 followers</a></span></p>
				<p><a href="/in/${slug}/opportunities/hiring-opportunities/view/">See open roles</a></p>
			</div>
		</div>`;
}

const page = (...results: string[]) =>
	`<html><body><nav><a href="/in/me/">Me</a></nav><main>${results.join("")}</main></body></html>`;

describe("searchResults", () => {
	it("reads each person's profile, name, headline, location and picture", () => {
		const html = page(
			result({
				slug: "Jane-Doe",
				name: "Jane Doe",
				extra: "<p><span>Technical Recruiter at Acme</span></p><p><span>Cairo, Egypt</span></p>",
			}),
		);
		expect(searchResults(html)).toEqual([
			{
				profile: "https://www.linkedin.com/in/jane-doe",
				name: "Jane Doe",
				headline: "Technical Recruiter at Acme",
				location: "Cairo, Egypt",
				picture: "https://media.licdn.com/Jane-Doe.jpg",
			},
		]);
	});

	it("keeps the page's order, lists a person once, and skips results without a profile", () => {
		const html = page(
			result({ slug: "jane", name: "Jane" }),
			'<div role="listitem"><p>LinkedIn Member</p></div>',
			result({ slug: "john", name: "John" }),
			result({ slug: "jane", name: "Jane" }),
		);
		expect(searchResults(html).map((person) => person.profile)).toEqual([
			"https://www.linkedin.com/in/jane",
			"https://www.linkedin.com/in/john",
		]);
	});

	it("leaves out what the result does not show", () => {
		const html = page(
			result({ slug: "jane", name: "Jane", extra: "<p><span>Recruiter</span></p>" }),
			result({ slug: "john", name: "John" }),
		);
		const [jane, john] = searchResults(html);
		expect(jane).toMatchObject({ headline: "Recruiter", location: null });
		expect(john).toMatchObject({ headline: null, location: null });
	});

	it("names a person from their picture's label when the name has no link", () => {
		const html = page(`
			<div role="listitem">
				<a href="/in/jane/"><figure aria-label="Jane Doe"></figure></a>
				<p>Recruiter</p>
			</div>`);
		expect(searchResults(html)).toEqual([
			{
				profile: "https://www.linkedin.com/in/jane",
				name: "Jane Doe",
				headline: null,
				location: null,
				picture: null,
			},
		]);
	});

	it("finds nobody on a page without results", () => {
		expect(searchResults(page("<p>No results found</p>"))).toEqual([]);
	});
});

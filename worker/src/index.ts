// The backend the desktop app talks to. Routes are matched on method and path; anything
// unmatched is a 404, e.g. `GET /health` -> 200 "ok", `POST /health` -> 405, `GET /x` -> 404.
export default {
	async fetch(request: Request): Promise<Response> {
		const { pathname } = new URL(request.url);

		if (pathname === "/health") return health(request);
		return new Response("not found", { status: 404 });
	},
} satisfies ExportedHandler;

// Liveness probe for deploy checks and the desktop app's connectivity indicator.
function health(request: Request): Response {
	if (request.method !== "GET") return new Response("method not allowed", { status: 405 });
	return new Response("ok");
}

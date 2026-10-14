// The two copies of the extension, which Chrome runs side by side: `prod`, the one the installed
// Xsocial app ships, and `dev`, the one `pnpm desktop dev` works with. Each has its own name, its
// own ID (fixed by its manifest `key`), its own icons and its own native messaging host, so a
// dev panel only ever talks to the dev app and a prod panel to the installed one.
//
// The build picks the copy from Vite's mode (vite.config.ts): `vite build` makes prod in dist/,
// `vite build --mode dev` makes dev in dist-dev/. The desktop app's matching values live in
// desktop/src-tauri/src/channel.rs; keep both in step.

export type Channel = {
	// The extension's name in Chrome, and the side panel's tooltip.
	name: string;
	// The native messaging host it connects to, the desktop app's identifier for the same
	// channel: `chrome.runtime.connectNative(host)`.
	host: string;
	// The public key that fixes the extension's ID, so the desktop app can allow exactly it:
	// prod is eiacjjbonifgbhcgljdmgoigkidjgnmc, dev ppeanbfnemnagaifoodbpaolgkpgmbcn (the ID is
	// the first 32 hex digits of the key's SHA-256, written with the letters a–p for 0–f).
	key: string;
	// The folder, under extension/icons, holding its 16, 32, 48 and 128px icons.
	icons: "prod" | "dev";
	// Where the build writes it, relative to extension/.
	outDir: "dist" | "dist-dev";
	// The port on localhost where `pnpm extension dev`, rebuilding it, says each build is done,
	// so it reloads itself in Chrome (reload.ts); null for the copy that never reloads itself.
	reloadPort: number | null;
};

export const CHANNELS = {
	prod: {
		name: "Xsocial",
		host: "net.neuodev.xsocial",
		key: "MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAr8+fKerCzUyB/YVM/jIAg7+frkNdlKikoIVHvWSBXMN/pqGlESHqUT/bvmklpkxIoxzATjvs3Ny8smODWssDT+9LEstQagvMcNGBKuxUtlIlr5pFPQtemDWTKl/RPce7UtXkCLMrf41UguPHdRbPbpl1QpQYa6JiPJREmwSPCxlSBgYLfqGpFEbgFFUxrW9ea1TuUFYcyZEti3H+H14nUg3BkqwG1neuBswOkeEDaVQMTtWMGZ/FUZn2TasTtbda4RhSQSH94DG1Pa/jnkg28MoycaSAXzM96uyRHXWwRUBvE123ZFRsh+H1u3ulhxfIYson8ixQ1mPvLuNT2EoDWQIDAQAB",
		icons: "prod",
		outDir: "dist",
		reloadPort: null,
	},
	dev: {
		name: "Xsocial Dev",
		host: "net.neuodev.xsocial.dev",
		key: "MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEA1KLnuMmpj1gHOImBnGgrsKMJZLTVV/S4ZY3DBPQ21LYu3dZ21RLOy1AUFoAth26maneANIkQaS33YRCP+6kT1BxDPGhbgLc1f6bsdX5t10Oy/8n45jfl66wktCnOQkNf8LSGuCiYMmH7LT59COOwoP+KXjKYAHEQX9KfJbhZQ6f6DO1qDI5Ly4jrzdl3ZgRfo4kfX0qNM44Q9aiy8c6CHhkUPh6ZSo2r1BsCOCzLhYhz3eePrZdP87rV7yTw/DnX9kpD3WD83V3QhAUoudumNhqDS81AbG//uX3pTprBavFihE4I+8gODdm5B7XIRAb25n7iorhgb+bs0ESmbGtn3wIDAQAB",
		icons: "dev",
		outDir: "dist-dev",
		// Beside the desktop window's Vite server (1420, tauri.conf.json).
		reloadPort: 1422,
	},
} satisfies Record<string, Channel>;

// The channel a Vite mode builds. Only `dev` makes the dev copy; every other mode, including
// Vite's default `production` and Vitest's `test`, makes prod. vite.config.ts passes its
// `mode`; the extension's own code passes `import.meta.env.MODE`, which the build fills in
// (this module is also loaded by vite.config.ts, in Node, where that does not exist).
//
//   channelFor("dev")        → CHANNELS.dev
//   channelFor("production") → CHANNELS.prod
//   channelFor("test")       → CHANNELS.prod
export function channelFor(mode: string): Channel {
	if (mode === "dev") return CHANNELS.dev;
	return CHANNELS.prod;
}

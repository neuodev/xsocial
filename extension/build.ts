// Builds the unpacked extension into dist/, the folder Chrome loads ("Load unpacked").
//
// The service worker becomes one self-contained file, so the manifest needs no `"type":
// "module"` and no other file has to ship beside it. public/ (the manifest and icons) is
// copied as is.
//
//   node build.ts           one build
//   node build.ts --watch   rebuild the scripts on every change; then press reload on the
//                           extension's card in chrome://extensions. Edits to public/ need a
//                           fresh run.
import { cp, rm } from "node:fs/promises";
import * as esbuild from "esbuild";

const options = {
	entryPoints: ["src/background.ts"],
	outdir: "dist",
	bundle: true,
	format: "iife",
	target: "chrome120",
	logLevel: "info",
} satisfies esbuild.BuildOptions;

await rm("dist", { recursive: true, force: true });
await cp("public", "dist", { recursive: true });

if (process.argv.includes("--watch")) {
	const context = await esbuild.context(options);
	await context.watch();
} else {
	await esbuild.build(options);
}

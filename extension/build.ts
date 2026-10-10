// Builds the unpacked extension into dist/, the folder Chrome loads ("Load unpacked").
//
// Each script becomes one self-contained IIFE file: Chrome runs content scripts as classic
// scripts, so they cannot import modules, and bundling the service worker the same way keeps
// all three alike. public/ (the manifest and icons) is copied as is.
//
//   node build.ts           one build
//   node build.ts --watch   rebuild the scripts on every change; then press reload on the
//                           extension's card in chrome://extensions. Edits to public/ need a
//                           fresh run.
import { cp, rm } from "node:fs/promises";
import * as esbuild from "esbuild";

const options = {
	entryPoints: ["src/background.ts", "src/content.ts", "src/page.ts"],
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

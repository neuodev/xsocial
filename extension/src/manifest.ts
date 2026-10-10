import { z } from "zod";

import type { Channel } from "@/channel";

// extension/manifest.json holds what both copies of the extension share, its `version` among
// them (the one place it is written). The build completes it for one channel (channel.ts) and
// writes the result as the built extension's manifest.json (vite.config.ts):
//
//   manifest.json                     + CHANNELS.dev             → dist-dev/manifest.json
//   { version: "0.4.0",                 { name: "Xsocial Dev",     { name: "Xsocial Dev",
//     action: { default_icon: … },        key: "MIIB…" }             key: "MIIB…",
//     … }                                                            version: "0.4.0",
//                                                                    action: { default_title: "Xsocial Dev",
//                                                                              default_icon: … },
//                                                                    … }
//
// A strict schema, so a field added to manifest.json is a deliberate change here too, and the
// name, key and title, which belong to a channel, cannot be written there by mistake.
const IconsSchema = z.record(z.string(), z.string());

export const SharedManifestSchema = z.strictObject({
	manifest_version: z.literal(3),
	version: z.string(),
	description: z.string(),
	icons: IconsSchema,
	action: z.strictObject({ default_icon: IconsSchema }),
	side_panel: z.strictObject({ default_path: z.string() }),
	background: z.strictObject({ service_worker: z.string(), type: z.literal("module") }),
	permissions: z.array(z.string()),
	host_permissions: z.array(z.string()),
});
export type SharedManifest = z.infer<typeof SharedManifestSchema>;

// The manifest of one channel's copy: the shared one with the channel's name, key and toolbar
// title (the icons' paths stay; the build puts the channel's pictures behind them).
export function completed(shared: SharedManifest, channel: Channel) {
	return {
		name: channel.name,
		key: channel.key,
		...shared,
		action: { default_title: channel.name, ...shared.action },
	};
}

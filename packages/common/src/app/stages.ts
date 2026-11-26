import { z } from "zod";

/**
 * Where each lead stands in the cycle from the first comment to a customer (docs/warm.md), as the
 * desktop app answers it, to the window and through MCP to the side panel alike. Each mirrors a
 * type in packages/core/src/stages/.
 */

/**
 * The stages, in the cycle's order, the two that leave it (cold, abandoned) last: the order the
 * Leads screen's filter and the preview's counts list them in. Mirrors `Stage`.
 */
export const STAGES = [
	"new",
	"warming",
	"warm",
	"invited",
	"connected",
	"messaged",
	"converted",
	"cold",
	"abandoned",
] as const;
export const StageSchema = z.enum(STAGES);
export type Stage = z.infer<typeof StageSchema>;

import { cx } from "class-variance-authority";
import { MousePointer2 } from "lucide-react";

// The Xsocial agent's mark, a pointer, as Xhire's agent has: on its launcher, its header, the
// window's sidebar, and the buttons that open it. `className` sizes it (20px unless given),
// mirrored in right-to-left text so it points the way the text reads.
//   <AgentIcon />                     → 20px, on the launcher
//   <AgentIcon className="size-4" />  → 16px, on a small button
export function AgentIcon({ className = "size-5" }: { className?: string }) {
	return <MousePointer2 aria-hidden="true" className={cx("rtl:-scale-x-100", className)} />;
}

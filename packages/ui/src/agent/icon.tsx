import { cx } from "class-variance-authority";

// The Xsocial agent's mark, a pointer, as Xhire's and Linear's agents have: on its button, its
// header, the window's sidebar, and the buttons that open it. Drawn here rather than taken from
// lucide, whose pointer comes to a needle tip: its corners are rounded, softest at the tip.
// `className` sizes it (20px unless given); it is mirrored in right-to-left text so it points the
// way the text reads, and takes the current text colour.
//
//   <AgentIcon />                     → 20px, on a large button
//   <AgentIcon className="size-4" />  → 16px, in the sidebar or on a small button
export function AgentIcon({ className = "size-5" }: { className?: string }) {
	return (
		<svg
			xmlns="http://www.w3.org/2000/svg"
			viewBox="0 0 24 24"
			fill="none"
			stroke="currentColor"
			strokeWidth="2"
			strokeLinecap="round"
			strokeLinejoin="round"
			aria-hidden="true"
			className={cx("shrink-0 rtl:-scale-x-100", className)}
		>
			<path d={POINTER} />
		</svg>
	);
}

// The pointer, on lucide's 24-unit grid with its 2-unit stroke, so it sits with the other icons:
// its tip at (4, 4), its wings at (20.5, 10.7) and (10.7, 20.5), mirror images across the
// diagonal, and its notch at (13.2, 13.2). Each corner is cut short along both of its edges and
// rounded through the corner with a curve: 2.2 units at the tip, 1.8 at the wings, 1.2 at the
// notch. E.g. the tip: the edge to it from the lower wing runs (−0.376, −0.927) a unit, so the
// curve starts 2.2 back along it, at (4 + 0.83, 4 + 2.04) = (4.83, 6.04), and ends 2.2 along the
// edge to the upper wing, (0.927, 0.376) a unit, at (6.04, 4.83).
const POINTER =
	"M6.04 4.83 L18.83 10.02 Q20.5 10.7 18.8 11.28 L14.34 12.81 Q13.2 13.2 12.81 14.34 L11.28 18.8 Q10.7 20.5 10.02 18.83 L4.83 6.04 Q4 4 6.04 4.83 Z";

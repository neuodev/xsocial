// The X mark (brand/black/mark.svg) inline, in the current text colour, so it is always the
// brand's ink on the light window. Use this, never a hand-drawn copy. `className` sizes it; keep
// it at 12px or more.
export function Mark({ className }: { className: string }) {
	return (
		<svg
			xmlns="http://www.w3.org/2000/svg"
			viewBox="0 0 82.463 75.284"
			className={className}
			aria-hidden="true"
		>
			<path
				fill="currentColor"
				d="M10.768 0L36.231 37.642L10.768 75.284L0 68L20.536 37.642L0 7.284ZM71.695 0L46.232 37.642L71.695 75.284L82.463 68L61.927 37.642L82.463 7.284Z"
			/>
		</svg>
	);
}

// The mark beside the name, for the header.
export function Logo() {
	return (
		<span className="flex items-center gap-2 text-ink">
			<Mark className="h-4 w-auto" />
			<span className="text-heading-md">Xsocial</span>
		</span>
	);
}

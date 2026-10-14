// Where content could not load: a quiet line in its place. Why it failed was reported by the
// source (a toast in the window, a notice in the panel), so it is not repeated here.
export function Unavailable({ what }: { what: string }) {
	return <p className="py-8 text-center text-body-md text-mute">Could not load {what}.</p>;
}

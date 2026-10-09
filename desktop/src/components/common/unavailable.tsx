// Where content could not load: a quiet line in its place. Why it failed is in the toast that
// useCommand raised, so it is not repeated here.
export function Unavailable({ what }: { what: string }) {
	return <p className="py-8 text-center text-body-md text-mute">Could not load {what}.</p>;
}

// The first letters of a label's first and last words, to stand in for a picture: "Jane Doe" ->
// "JD", "karim-elgazar" -> "KE", "Cher" -> "C", "سارة أحمد" -> "سأ". Words split on spaces and
// hyphens, since an unnamed lead is labelled by their slug.
export function initials(label: string): string {
	const words = label.split(/[\s-]+/).filter((word) => word !== "");
	const ends = words.filter((_, index) => index === 0 || index === words.length - 1);
	// Array.from splits by character, not UTF-16 unit, so a letter outside the BMP stays whole.
	return ends
		.map((word) => Array.from(word).at(0))
		.join("")
		.toUpperCase();
}

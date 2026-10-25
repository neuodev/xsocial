import type { MessageImage } from "@xsocial/common";

// The most images one message carries (src-tauri/src/images.rs, `MAX_SENT`).
export const MAX_IMAGES = 10;

// The longest side an image is sent at, in pixels: what Claude looks at without scaling it down
// itself, so nothing it would see is lost.
const LONGEST = 1568;

// The most bytes an image is sent as, under the app's 700 KB a message image (images.rs,
// `MAX_SENT_BYTES`), with room to spare.
const MAX_BYTES = 650 * 1024;

// The qualities an image is encoded at, best first, until one fits MAX_BYTES; past the last, it
// is scaled down a quarter and tried again.
const QUALITIES = [0.9, 0.8, 0.65, 0.5];

// An image the user attached to a message, ready to send: its type and its bytes in base64, as
// the app takes them, and a `data:` address to show it in the box.
export type Picked = MessageImage & { shown: string };

// The size an image of `width` × `height` is sent at: as it is when its longer side is within
// `longest`, else scaled down to it, in whole pixels, at least 1.
//
// | image        | longest | sent at      |
// | ------------ | ------- | ------------ |
// | 800 × 600    | 1568    | 800 × 600    |
// | 4032 × 3024  | 1568    | 1568 × 1176  |
// | 1000 × 4000  | 1568    | 392 × 1568   |
export function fitted(
	width: number,
	height: number,
	longest = LONGEST,
): { width: number; height: number } {
	const scale = Math.min(1, longest / Math.max(width, height));
	return {
		width: Math.max(1, Math.round(width * scale)),
		height: Math.max(1, Math.round(height * scale)),
	};
}

// Whether a file is an image the box takes: by its type, as the system names it.
//   "image/png" → yes; "image/heic" → yes (drawn by the system); "application/pdf" → no
export function isImage(file: { type: string }): boolean {
	return file.type.startsWith("image/");
}

// `file`, drawn again at the size it is sent at (`fitted`) and encoded as WebP (which keeps a
// PNG's transparency) at the best quality under MAX_BYTES; a photo of 4032 × 3024 and 3 MB goes
// as 1568 × 1176 and about 300 KB. Fails, saying so, for one the system can't draw.
export async function shrink(file: File): Promise<Picked> {
	const bitmap = await createImageBitmap(file).catch(() => {
		throw new Error(`${file.name} can't be read as an image`);
	});
	let size = fitted(bitmap.width, bitmap.height);

	// Each quality in turn, then a quarter smaller, until the bytes fit: a large screenshot fits at
	// 0.9; a dense photo may need 0.65, or a smaller size (1568 → 1176 → 882 → …). One still too
	// big at 64 pixels (none in practice) is refused.
	while (Math.max(size.width, size.height) >= 64) {
		for (const quality of QUALITIES) {
			const blob = await encoded(bitmap, size, quality);
			if (blob.size <= MAX_BYTES) {
				bitmap.close();
				return picked(blob);
			}
		}
		size = fitted(size.width, size.height, Math.floor(Math.max(size.width, size.height) * 0.75));
	}
	bitmap.close();
	throw new Error(`${file.name} can't be made small enough to send`);
}

// `bitmap` drawn at `size`, as WebP at `quality` (0 to 1).
async function encoded(
	bitmap: ImageBitmap,
	size: { width: number; height: number },
	quality: number,
): Promise<Blob> {
	const canvas = new OffscreenCanvas(size.width, size.height);
	const context = canvas.getContext("2d");
	if (context === null) throw new Error("Images can't be drawn here");
	context.drawImage(bitmap, 0, 0, size.width, size.height);
	return canvas.convertToBlob({ type: "image/webp", quality });
}

// A blob as the app takes it: its type and base64 bytes, and the `data:` address that shows it.
async function picked(blob: Blob): Promise<Picked> {
	const shown = await new Promise<string>((resolve, reject) => {
		const reader = new FileReader();
		reader.onload = () => resolve(String(reader.result));
		reader.onerror = () => reject(new Error("The image couldn't be read"));
		reader.readAsDataURL(blob);
	});
	// "data:image/webp;base64,UklGR…" → its bytes, "UklGR…".
	const data = shown.slice(shown.indexOf(",") + 1);
	return { mediaType: blob.type, data, shown };
}

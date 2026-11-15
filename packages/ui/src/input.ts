// DESIGN.md's text input and select (§7 "Inputs & controls"), as the classes every field of the
// window and the panel takes, so they look and move alike; a field adds only what is its own (its
// width, a monospace font, numbers set at its end).
//
// A text input: 32px tall on the raised surface, a 0.5px edge, rounded 8px, 6px by 12px in, 13px
// text, the placeholder in the placeholder grey. Focused, its edge takes the focus colour and a
// 1px accent ring rises round it, both easing in over 150ms (§5's hover speed), never the
// webview's own blurred outline. The ring is always drawn, clear until focus, so it fades in
// rather than popping.
//
//   ┌──────────────────────────────┐        ┏━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
//   │ omar@acme.com                │  focus ┃ omar@acme.com|               ┃
//   └──────────────────────────────┘        ┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛
//
// Its padding is each kind's own, never two at once: Tailwind keeps no order between two classes
// setting the same side, so a search's room for its icon would fight a field's 12px.
const FIELD =
	"rounded-card border-half border-input-edge bg-raised text-ui text-ink outline-1 outline-transparent transition-[border-color,outline-color] duration-150 ease-out placeholder:text-faint focus:border-input-focus focus:outline-accent disabled:cursor-default disabled:opacity-60";

// One line of text: an email, a name, a number.
export const INPUT = `h-8 px-3 py-1.5 ${FIELD}`;

// One line with a mark drawn over its end (32px kept for it): the browser's address field, its
// spinner while a page loads.
export const INPUT_WITH_END_MARK = `h-8 ps-3 pe-8 ${FIELD}`;

// Several lines: a tag's description, a skill's text. As tall as its rows; the user may make it
// taller.
export const TEXTAREA = `px-3 py-1.5 resize-y ${FIELD}`;

// A search, its magnifier drawn over its start (32px kept for it): the Ideas board's, the refs'.
export const SEARCH = `h-8 ps-8 pe-2 ${FIELD}`;

// A select's trigger, Linear's: 30px tall on the select's surface, a 0.5px ring and the low lift
// (`shadow-ring`), never a border, rounded 8px, 10px in, 13px text at the normal weight, its 9px
// chevron at its end; its hover lightens it a step over 150ms. What it opens grows in as menus
// do (styles.css, `.menu-pop`).
//
//   ( Member ⌄ )
export const SELECT =
	"flex h-7.5 cursor-pointer items-center gap-2 rounded-card bg-select ps-2.5 pe-2.5 text-ui text-ink shadow-ring transition-colors duration-150 ease-out enabled:hover:bg-menu-highlight data-popup-open:bg-menu-highlight disabled:cursor-default disabled:text-faint focus-visible:outline-1 focus-visible:outline-accent";

// The select's chevron: 9px, in grey.
export const CHEVRON = "size-2.25 shrink-0 text-mute";

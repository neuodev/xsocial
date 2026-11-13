# DESIGN.md — Linear-style Design System

> **Migration in progress.** This is the design we are heading toward, not yet the one the
> UI uses. Components still in the old design move to this one as work touches them; new UI
> is built in this one from the start.

> Measured live on linear.app (app: Light + Dark theme; marketing site), Oct 2026. **Colors are copied verbatim from computed CSS** — no conversion, no rounding. The app authors colors in `lch()` (Chrome serializes them as `lch(L C H)`, L without `%`); a few are authored as hex/rgb and are kept that way. Canvas charts can only report rendered sRGB, so chart colors are hex. Format: **Light / Dark**.

## 1. Principles

- **Calm & dense.** Grayscale chrome; hue only for meaning (status, priority, labels, one accent).
- **Hairlines, not borders.** 0.5px strokes; elevation = tiny layered shadows (light) or lighter surfaces + white alpha rings (dark).
- **Shapes.** Actions are pills (9999px); rows/inputs 8px; surfaces 10–12px; modal 21px.
- **Small type.** UI 12–13px, reading 15px. Normal weight is **450**.
- **Keyboard-first.** Every action exposes a shortcut (`<kbd>`) and a ⌘K entry.
- **Fast motion.** Hovers 150ms, popovers ~150ms, modals 300ms spring. Nothing bounces.

## 2. Color

Neutrals sit on a single hue with near-zero chroma: **hue 282 in Light, hue 272 in Dark**. Dark is not an inversion: surfaces get lighter as they rise.

### Surfaces
| Token | Light | Dark | Use |
|---|---|---|---|
| app / sidebar | `lch(94.44 0.5 282)` | `lch(2.595 0.4 272)` | html, sidebar |
| bg-primary | `lch(97.94 0.5 282)` | `lch(5.52 0.4 272)` | main panel, headers, label-chip fill |
| bg-secondary | `lch(92.44 0.5 282)` | `lch(7.32 0.85 272)` | sidebar search (D), agent prompt (D) |
| bg-tertiary | `lch(90.94 0.5 282)` | `lch(8.22 1.3 272)` | deeper fills |
| bg-quaternary / row hover | `lch(94.44 0.5 282)` | `lch(9.345 0.85 272)` | list row `::before` on hover |
| raised | `lch(100 0 282)` | `lch(9.232 0.85 272)` | settings cards, modal, composer, inputs, code block |
| control | `lch(99.997 0.5 282)` | `lch(10.149 0.689 272)` | secondary/icon buttons |
| select | `lch(100 0 282)` | `lch(13.861 1.139 272)` | combobox, Cancel button |
| chip (modal) | `lch(100 0 282)` | `lch(17.574 1.589 272)` | property chips |
| popover | `lch(100 0 282)` | `lch(12.72 0.85 272)` | menus, ⌘K, tooltip |
| menu highlight | `lch(95 0 282)` | `lch(20.82 1.3 272)` | active option |
| nav hover / active | `lch(91.64 0.5 282)` / `lch(89.54 0.5 282)` | `lch(8.445 1.3 272)` / `lch(13.845 1.3 272)` | sidebar |
| tab active / inactive | `lch(93.483 0.5 282)` / `lch(99.997 0.5 282)` | `lch(16.706 0.979 272)` / `lch(10.149 0.593 272)` | view tabs |
| ghost hover | `lch(94.854 0.5 282)` | `lch(14.006 0.593 272)` | ghost buttons, inactive tab hover |
| group header | `lch(94.44 0.5 282)` + `linear-gradient(90deg, lch(94.557 0.489 281.999) 0%, lch(94.44 0.5 282) 100%)` | `lch(9.232 0.85 272)` + `linear-gradient(90deg, lch(10.756 0.757 271.994) 0%, lch(9.232 0.85 272) 100%)` | list groups |
| scrim | `lch(0 0 0 / 0.25)`, opacity .95 | `lch(0 0 0 / 0.4)`, opacity .95 | modal overlay |

### Text
| Token | Light | Dark | Use |
|---|---|---|---|
| primary | `lch(9.794 0 282)` | `lch(100 0 272)` | titles, row titles |
| primary (popover/editor) | `lch(10 0 282)` | `lch(100 0 272)` | selected option, headings |
| secondary | `lch(19.588 1.25 282)` | `lch(90.451 1.2 272)` | body, breadcrumb, buttons |
| body (editor/menu) | `lch(20 1 282)` | `lch(90.826 1.425 272)` / menus `lch(91.178 1.425 272)` | rich text, menu items |
| tertiary | `lch(39.176 1.25 282)` | `lch(61.803 1.2 272)` | IDs, dates, meta, icons |
| meta (popover/settings) | `lch(40 1 282)` | `lch(64.714 1.425 272)` / settings `lch(63.304 1.425 272)` | kbd, descriptions |
| sidebar | `lch(37.776 1.25 282)` | `lch(60.621 1.2 272)` | nav items, sections |
| quaternary | `lch(64.64 1.25 282)` | `lch(36.975 1.2 272)` | disabled, line numbers |
| placeholder | `lch(66 1 282)` | `lch(39.452 1.425 272)` (⌘K `lch(41.778 1.425 272)`) | inputs, editors |
| on-accent | `lch(100 5 286.91)` | `lch(100 5 288.421)` | text on accent |
| link | `lch(50 80 288.43)` | `lch(80 80 288.43)` | rich-text links (underline same color) |
| count | `lch(37.776 12 281.999)` | `lch(63.304 7 271.994)` | group counts |

### Borders, rings, dividers
| Token | Light | Dark |
|---|---|---|
| vars primary / secondary / tertiary | `lch(95.24% 0 282 / 1)` / `lch(88.49% 0 282 / 1)` / `lch(84.44% 0 282 / 1)` | `lch(9.84% 1.48 272 / 1)` / `lch(14.16% 1.48 272 / 1)` / `lch(16.32% 1.48 272 / 1)` |
| panel / card edge | `lch(89.84 0 282)` | `lch(13.08 1.48 272)` |
| popover | `lch(91.9 0 282)` | `lch(25.68 1.93 272)`; modal `lch(22.193 1.93 272)`; separator `lch(20.28 1.93 272)` |
| input / focus | `lch(86.5 0 282)` / `lch(78.5% 0 282 / 1)` | `lch(30.833 1.93 272)` / `lch(28.032 6.93 272)` |
| hairline ring (0.5px `box-shadow`) | `lch(0 0 0 / 0.09)` (cards `0.088`, hover `0.15`) | `lch(100 0 0 / 0.137)` (cards `0.083`, chips `0.149`, hover `0.229`) |
| row divider in cards | `0.5px solid lch(0 0 0 / 0.088)` | `0.5px solid lch(100 0 0 / 0.083)` |
| split-pane divider | `lch(84.44 0 282)` | `lch(27.12 1.48 272)` |
| composer / code block / media | `lch(91.9 0 282)` | `lch(16.793 1.93 272)` |

### Accent & semantic
| Meaning | Light | Dark |
|---|---|---|
| accent (primary btn, switch on, send) | `lch(53 52.26 286.91)` | `lch(47.918 59.303 288.421)` |
| focus ring | `1px solid lch(53% 52.26 286.91)` | `1px solid lch(47.918 59.303 288.421)` |
| text selection (editor) | `lch(53 52.26 286.91 / 0.4)` | — |
| `--selection-bg` / `-active` | `color-mix(in srgb, #949597 20%, transparent)` / `color-mix(in srgb, #5e69d1 40%, transparent)` | same |
| danger (button bg, chart target) | `lch(58 73 29)` | `lch(58 73 29)` (btn outline `lch(62.5 73 29)`) |
| warning / In Progress | `lch(80 90 85)` | same |
| urgent priority | `lch(66% 80 48)` | same |
| success / On track | `lch(60 64.37 141.95)` (toast icon `lch(68% 64.37 141.95)`) | `lch(67.2 64.37 141.95)` |
| At risk / Off track | `lch(72% 90 85)` / `lch(50% 73 29)` | same |
| diff add / remove bg | `lch(94.733 9.903 148.136)` / `lch(97.112 3.635 17.957)` | `lch(17.332 7.346 156.658)` / `lch(17.128 8.229 12.377)` |
| switch off | `lch(82.484 0.054 281.837)` | `lch(47.551 0.913 271.998)` |
| workspace avatar / team glyph | `lch(55 60 250)` / `#59a200` | same |
| label defaults (inline style) | `rgb(235, 87, 87)` · `rgb(187, 135, 252)` · `rgb(78, 167, 252)` | same |

**Issue status icons:** Backlog `lch(67.969% 3.577 260.65)` / `#bec2c8` · Todo `lch(67.969% 0 139.088)` / `#e2e2e2` · In Progress `lch(80% 90 85)` · Done `lch(48% 59.31 288.43)` · Canceled & Duplicate `#95a2b3`. Priority bars `lch(39.176% 1.25 282 / 1)` / `lch(61.803% 1.2 272 / 1)`.
**Project status tiles** (34px, r6, icon 16): Light bg at `/ 0.25`, Dark at `/ 0.15` of — Backlog `lch(71.56 62.082 61.651)`, Planned `lch(86.326 1.608 272.005)`, In Progress `lch(82.948 65.469 85.071)`, Completed `lch(47.918 59.303 288.421)`, Canceled `lch(59.204 5.478 264.737)`.

### Code syntax (Linear Light / Linear Dark)
keyword `lch(54.9 61.5 336.4)` / `lch(75.5 46.4 334.6)` · identifier `lch(52.5 41.7 281.1)` / `lch(69.1 48.3 280.7)` · property `lch(51.4 66.5 59.6)` / `lch(81.6 37.9 64.9)` · string `lch(59.8 65.8 74.4)` / `lch(90.4 36 81.9)` · number `lch(52.4 30.6 196.7)` / `lch(82.2 29.3 197.6)` · type `lch(58.1 39 241.1)` / `lch(78.7 34.3 234.6)` · control `lch(47 68 308.2)` / `lch(71.5 52.1 306.8)`.

## 3. Typography

```css
--font-regular: Rubik, -apple-system, system-ui, "Segoe UI", Roboto, …; /* Latin and Arabic alike */
--font-monospace: "Geist Mono", Rubik, "SFMono Regular", Consolas, "Liberation Mono", Menlo, Courier, monospace;
/* <em> stack starts with "Linear Upright Emoji" so emoji never slant */
-webkit-font-smoothing: antialiased; text-rendering: optimizeLegibility;
--font-weight-light: 300; --font-weight-normal: 450; --font-weight-medium: 500; --font-weight-semibold: 600; --font-weight-bold: 700;
```
| Size | Use |
|---|---|
| 36 / 24 / 20 | title1 · page title (500, ls −0.16px) / issue title (600) · title3 |
| 22 / 19 / 17 | editor H1 (600, lh 29.6, ls −0.07) · H2 (600, lh 28, ls .05) · H3 (600, lh 24, ls .1) |
| 18 | modal title field (600) |
| 15 | editor body 450, lh 1.6 (detail) / 1.5 (modal), ls −0.1px · section heads 500–600 · agent messages |
| 13 | **default UI**: nav, row titles, menus, inputs (500 labels / 450 text) |
| 12 | buttons 500 · meta/dates 450 · group labels 500 |
| 11 / 10 | kbd, shortcut digits · "then" between keys |
Numbers in players/timers use `font-variant-numeric: tabular-nums`.

## 4. Spacing · Size · Radius · Elevation

- **Spacing** 4px grid: 2, 4, 6, 8, 12, 16, 24, 56 (settings side padding).
- **Heights:** 24 (chip, sm btn) · **28 (btn, nav row, tab)** · 30 (select) · 32 (lg btn, input, menu item) · 36 (list row, group header, menu search) · 40 (⌘K input) · 44 (header) · 46 (⌘K item).
- **Radius:** 3–4 kbd · 4 mention chip, toolbar btn · 6 media, tiles, slash highlight · 7 inline edit · 8 rows, inputs, selects, tooltips, cards · 10 settings card, prompt box, slash menu · 12 panel, menus, ⌘K, toast · 21 modal · 9999 buttons, chips, tabs · 50% avatars, date cells.

```css
/* Light */
--shadow-low:   lch(0 0 0 / 0.02) 0 3px 6px -2px, lch(0 0 0 / 0.04) 0 1px 1px 0;
--shadow-ring:  lch(0 0 0 / 0.09) 0 0 0 0.5px, var(--shadow-low);          /* on ::after of white controls */
--shadow-menu:  lch(0 0 0 / 0.02) 0 6px 18px 0, lch(0 0 0 / 0.04) 0 3px 9px 0, lch(0 0 0 / 0.04) 0 1px 1px 0;
--shadow-modal: lch(0 0 0 / 0.08) 0 9px 48px 0, lch(0 0 0 / 0.1) 0 6px 24px 0, lch(0 0 0 / 0.04) 0 1px 1px 0;
/* Dark */
--shadow-low:   lch(0 0 0 / 0.3) 0 0.5px 1px 1px;
--shadow-ring:  lch(100 0 0 / 0.137) 0 0 0 0.5px, var(--shadow-low);
--shadow-menu:  lch(0 0 0 / 0.125) 0 3px 8px 0, lch(0 0 0 / 0.125) 0 2px 5px 0, lch(0 0 0 / 0.125) 0 1px 1px 0;
--shadow-modal: lch(0 0 0 / 0.1) 0 4px 40px 0, lch(0 0 0 / 0.125) 0 3px 20px 0, lch(0 0 0 / 0.125) 0 3px 12px 0,
                lch(0 0 0 / 0.125) 0 2px 8px 0, lch(0 0 0 / 0.125) 0 1px 1px 0;
```

## 5. Motion (measured with `getAnimations()` + frame sampling)

```css
--speed-quickTransition: .1s; --speed-regularTransition: .25s; --speed-slowTransition: .35s;
--speed-highlightFadeIn: 0s; --speed-highlightFadeOut: .15s;
--ease-out-quad: cubic-bezier(.25,.46,.45,.94);  --ease-out-cubic: cubic-bezier(.215,.61,.355,1);
--ease-out-expo: cubic-bezier(.19,1,.22,1);      --ease-in-out-quart: cubic-bezier(.77,0,.175,1);
--spring-300: linear(0, 0.0411, 0.1342, 0.2478, 0.3638, 0.4725, 0.5692, 0.6524, 0.7222, 0.7798, 0.8267,
  0.8644, 0.8944, 0.9181, 0.9367, 0.9513, 0.9626, 0.9714, 0.9782, 0.9834, 0.9874, 0.9904, 0.9927,
  0.9945, 0.9959, 0.9969, 0.9976, 0.9982, 0.9987, 1);
```
| Element | Enter | Exit |
|---|---|---|
| Hover (bg, color, svg fill) | `transition: background-color/color/fill .15s ease` | same |
| Menu, tooltip, ⌘K, slash menu | opacity 0→1 in ~40ms + `scale(.983)→1` over ~150ms, decelerating | instant unmount |
| Menu highlight | jumps (no transition) | — |
| Modal | WAAPI `opacity 0→1` + `scale(.96)→1`, 300ms, `--spring-300` | reverse, 300ms |
| Toast (Sonner, bottom-right) | `translateY(100%)→0` + opacity, `.4s`; stack lifts by gap | `translateY(-100%)`, opacity 0, `.4s`; swipe-out `.2s ease-out` |
| Disclosure caret (▸) | `rotate(0→90deg)` `.15s ease` | reverse |
| Status-text swap (agent) | crossfade, opacity `150ms ease-out` | — |
| New chat block | opacity 0→1, 150ms spring `linear()` | — |
| Video controls | opacity `.25s var(--ease-out-quad)`; button bg `.1s` | auto-hide while playing |
Other defined keyframes (reuse): `fadeIn`; drop-in `translateY(-10px)→0` (ease-out-quad); pop `scale(.7|0)→1`; focus-in `blur(5px)→0`; pulse opacity `1→.45→1`; `logoBackgroundPulse` (scale .8→1, opacity 0→1→0). Sonner disables transitions under reduced-motion.

## 6. Layout

```
┌──────────┬───────────────────────────────────────────┐ html = app color
│ Sidebar  │ ┌ Main panel (inset 8px) ───────────────┐ │ bg-primary, 0.5px panel edge,
│ 192px    │ │ Header 44px · breadcrumb · actions    │ │ radius 12, --shadow-low
│ (no bg)  │ │ Toolbar: view tabs ······· icon btns  │ │
│          │ │ Content                               │ │
│ (?)      │ └───────────────────────────────────────┘ │
└──────────┴────────────────────── Agent  ⟲  (status bar ~36px)
```
- **Sidebar** 192px, padding 12: workspace switcher (20px avatar, r8) + search + compose → Inbox / My issues / Agent → *Workspace ▾* → *Your teams ▾* (children indented 16) → *Try ▾*; `?` bottom-left.
- **Header** 44px, 0.5px bottom rule; breadcrumb 13/500 with `›`.
- **Issue detail:** content ~550px + properties rail ~304px (Properties / Labels / Project).
- **Inbox:** 400px list │ detail with centered empty state. **Settings:** own sidebar, centered 640px column, 64px top.
- **Agent home:** panel gradient bg-primary→app, hero mark, 712px prompt, 3 example cards (gap 8).

## 7. Components

### Buttons (sizes shared; colors L / D)
| Variant | Spec |
|---|---|
| Primary | bg accent, text on-accent, h28 px10 12/500 (lg h32 px12 13/500), r9999, `--shadow-low` |
| Secondary | bg control, text secondary, `--shadow-ring` on `::after` |
| Ghost | transparent, text tertiary; hover bg ghost-hover + text secondary |
| Destructive | bg `lch(58 73 29)`, text on-accent, r9999, h32; focus outline `1px solid lch(53 73 29)` / `lch(62.5 73 29)` |
| Icon | 28×28 (24 sm), pad 0 2, r9999, 16px icon; floating = control bg + ring |
| Split pair | two 28px halves `9999 0 0 9999` / `0 9999 9999 0` |
| Send | 24×24, r12, accent bg, ↑; while streaming → stop (■) on neutral |
| Kbd inside primary | border `0.5px solid color(srgb 0.998413 0.997316 1.03682 / 0.4)`, "then" 10px |

### Inputs & controls
- **Text input** h32, raised bg, 0.5px input border, r8, pad 6/12, 13px; focus = focus-border + focus ring. **Inline edit error:** bg tinted, `0.5px solid lch(58% 73 29)`, r7.
- **Sidebar search** h28, r8, bg `lch(99.997 0.5 282)` / `lch(7.32 0.85 272)`, 0.5px `lch(89.84 0 282)` / `lch(18.48 1.48 272)`, `--shadow-low`, pl 32; placeholder sidebar color.
- **Select** h30, r8, select bg + ring, pad 1/28/1/10, 13/400, 9px chevron.
- **Switch** 30×20 everywhere, dialogs too, r72; on accent, off switch-off, knob 14px on-accent.
- **Segmented control** (dates, chart tabs) h28 pills: active `lch(95.543 0 282)`, inactive white + ring, 12/500.
- **Date picker** 304px popover (r8, popover bg/border, `--shadow-menu`): natural-language input ("Try: May 2027, Q4…", h32 r8) · Day/Month/Quarter/Half-year/Year segments · 7-col grid of 26px circles 13/400; weekend `lch(40 1 282)`, other month `lch(66 1 282)`, today bg `lch(90.55 0 282)` + 1px `lch(66 1 282)`, 500.
- **Checkbox** 14px, r3, 1px `lch(66 1 282)` / `lch(39.452 1.425 272)`; row checkboxes appear on hover.

### Chips, badges, kbd, avatars
- **Label chip** h24 r9999, bg bg-primary, 0.5px `lch(84.44 0 282)` / `lch(16.32 1.48 272)`, pad 0 8, 9px dot + 12/450 tertiary, gap 6. Rail variant: h25, 1px `lch(88.49 0 282)` / `lch(14.16 1.48 272)`, 13/500 secondary.
- **Property chip** (modal) h24, chip bg + ring, pad 0 8 0 6, 14px icon + 12px meta text.
- **Mention chip** (issue): bg `lch(94.5 0 282)`, 0.5px `lch(91.9 0 282)`, r4, pad 1.5/4.5/1.5/3, status icon + ID tertiary + title. User mention: plain 15/500.
- **Badge** ("Agent", "Deleted"): 0.5px `lch(86.5 0 282)`, r6, pad 2 6, 11–12/500 meta.
- **Kbd** 11px, pad 2, 0.5px popover border, r4, meta color (⌘K variant pad 4, r3).
- **Avatar** user circle 32/18/16; workspace r8 square @20px, initials 11px white on `lch(55 60 250)`.

### Navigation, lists, tables
- **Sidebar item** h28 r8 pad 0 9 0 8, 16px icon + 13/500 sidebar text; hover/active per surfaces table.
- **Issue row** 36px grid: `[☐] [priority 16] [ID 13/450 tertiary, ls −.26] [status 14] [title 13/500 primary] … [labels] [assignee 18] [date 12/450 tertiary]`; hover `::before` row-hover r8.
- **Group header** h36 r8 (gradient above), status icon + 13/500 name + count; `+` right.
- **Settings table** header = ghost sort buttons h24 12/450; rows 44.
- **Activity** 12px; actor 12/500, meta 12/450 tertiary, `·` separators; heading 15/600.

### Menus, ⌘K, slash, tooltip
- **Menu** popover bg, 0.5px popover border, r12, `--shadow-menu`; search row h36 (placeholder meta) + kbd; items h32 pad 0 18 0 14, 14px icon + 13/450 + ✓ + digit shortcut 11/500 meta; highlight menu-highlight r8 inset 6px.
- **⌘K** 720w, top-anchored, r12, `--shadow-modal`; input h40 + "Ask Linear [Tab]"; groups 12/500 meta; items h46 15px; highlight on `::before` inset 2px r8. **Contextual:** opened on an issue it shows that issue as a crumb and lists its actions first.
- **Slash menu** 227w, r10, popover bg/border, `--shadow-menu`; cell 34 (pad 0 14), row h28, 16px icon `lch(40 1 282)` + 13/450 `lch(10 0 282)` + glyph shortcut (⌘⌥1); separate sliding highlight `lch(95 0 282)` r6 inset 4px.
- **Tooltip** h28 r8, popover bg/border, `--shadow-low`; 12px label + kbd.
- **Toast** 384w, raised bg, 0.5px, r12; 16px status icon, title 13/500, body 13/450 meta, action link 13/400 `lch(45 70 286.91)`, ×.

### Overlays & cards
- **Modal** 750w, ~126px from top, raised bg, 0.5px popover border (D `lch(22.193 1.93 272)`), r21, `--shadow-modal`. Header: team chip `› New issue` + (Save as draft) + expand + ×. Footer: attach · "Create more" switch · primary.
- **Confirm dialog** 480w, r12, `--shadow-modal`; title 15/600, body 15/450 meta; Cancel (secondary) + destructive (e.g. closing a non-empty draft → "Discard this issue?").
- **Settings card** raised bg, r10, `--shadow-ring`; rows pad 16, min-h 60, divider; title 13/500 + desc 12/450 meta; control right. Group bar h36 r6 `lch(94.5 0 282)` / `lch(11.033 1.3 272)`.
- **Example card** transparent, 0.5px panel edge, r8, pad 16/16/12, 14px icon, 13/500 + 12/450.

## 8. Rich-text editor (ProseMirror)

| Block | Spec (colors L / D) |
|---|---|
| Root | 15/450, lh 22.5 (modal) / 24 (detail), ls −0.1, body text; pad 6/0/12 |
| Headings | H1 22/600 mb16 · H2 19/600 mt32 mb16 · H3 17/600 mt24 mb6; primary color |
| Bold / italic | 600 · italic with `"Linear Upright Emoji"` first in stack |
| Inline code | Geist Mono 14.06px, pad .5/3.52, r2.81; bg `lch(20 50 286.91 / 0.05)` / `rgba(255, 255, 255, 0.075)`; inset ring `lch(86.5 0 282)` / `lch(30.833 1.93 272)` |
| Lists | UL pl24, `counter(editor-ul, disc)` · OL `counter(editor-ol) ". "` · checklist pl24 + 14px box |
| Blockquote | pl16, 4px bar r2 `lch(86.5 0 282)` / `lch(20.032 1.93 272)` |
| Divider | 1px, m 22 0, `lch(86.5 0 282)` / `lch(20.032 1.93 272)` |
| Code block | r6, 0.5px `lch(91.9 0 282)` / `lch(16.793 1.93 272)`, bg raised; 12px mono line numbers lh20 in 50px gutter; syntax colors §2 |
| Placeholder | `::before` placeholder color ("Add description…") |

- **Markdown shortcuts:** `#`/`##`/`###`, `-`, `1.`, `[]`, `>`, `---`, ```` ``` ````, `` `code` ``, `**b**`, `_i_` (`~~` does not convert).
- **Slash menu (13):** Heading 1–3 (⌘⌥1–3) · Bulleted/Numbered list/Checklist (⌘⇧8/9/7) · Insert media… · Attach files… (⌘⇧U) · Code block (⌘⇧\) · Diagram · LaTeX math block · Collapsible section (⌘⇧6) · Blockquote (⌥⇧.).
- **Selection toolbar** 461×35, raised bg, 0.5px `lch(86.5 0 282)`, r8, `--shadow-low`, pad 4: `Aa▾` · B I S U · link · quote · collapsible · code · code block · list▾ │ make sub-issue · ask Agent. Buttons 26×26 r4, icon `lch(40 1 282)`; active bg `lch(94.5 0 282)`.
- **`@` mention menu** (350w): groups *Users* (Agent badge) / *Issues* (status icon + ID + title); **`:` emoji picker** 170w list with `:shortcode:` labels; highlights `lch(95 0 282)` r6.
- **Drafts:** content shows "Save as draft"; closing non-empty asks "Discard this issue?".

## 9. Video player

Frame: 0.5px `lch(91.9 0 282)` / `lch(16.793 1.93 272)`, r6, `--shadow-low`; `<video preload="metadata">`, `object-fit: contain`, bg raised.
- **Control bar** 36px pill, inset 12px from sides/bottom, pad 4, gap 2. Glass drawn on pseudo-elements: `::before` `rgba(0, 0, 0, 0.55)` + `backdrop-filter: blur(30px) saturate(1.8)`; `::after` `rgba(255, 255, 255, 0.14)`; both r9999.
- **Order:** Play/Pause (k) · Mute (m) · `00:00` · seek · `03:59` · speed `<select>` (0.25×–2×, 12/500, `>`/`<`) · Download · PiP (p) · Full window (f).
- **Buttons** 28×28 r9999, 16px icons `rgba(255, 255, 255, 0.75)`; hover bg `rgba(255, 255, 255, 0.08)`.
- **Time** 12/500 tabular-nums, `rgba(255, 255, 255, 0.55)`.
- **Seek** 4px track r9999: base `rgba(255, 255, 255, 0.16)`, buffered `0.25`, played `0.75`; playhead 2×12 `lch(100 5 286.91)`; hover ghost-head 2×20 `0.55`, fades in.
- **Volume** vertical popover 32×80 r6 (same glass), 4×56 track, 8px white knob; shows on Mute hover.
- **Behavior:** paused → controls always visible; playing → fade out (`.25s ease-out-quad`) when pointer leaves, back on hover.

## 10. Charts (project Progress)

Canvas, 3 stacked layers (grid / series / hover); colors are rendered hex.
- **Series:** Scope `#a0a0a2` (eased S-curve, ~1.5px), Started `#f0bf00`, Completed `#5e6ad2`, each with a vertical alpha fill (≈.26→.1, .09→.02, .28→.08). Today = vertical line + dots; completed shows a 4px bar at today.
- **Grid layer:** today/axis lines `#d8d8d8`; target date = full-height line `#f34e52`.
- **Legend:** 12/500 meta + square swatch, big numbers beneath. Axis labels 12/450 meta (start · today · target).
- **Hover:** dashed vertical crosshair + chip (bg raised, 0.5px `lch(86.5 0 282)`, r4, `--shadow-modal`), e.g. "Today │ 1".
- **Below the chart:** segmented Assignees / Labels; rows end with a progress ring (16px SVG, r7, stroke 2, track `lch(90.55% 0 282 / 1)`, accent arc) + "42% of 3".
- **Project health:** On track / At risk / Off track pills (h24) with a 16px icon filled `/ 0.25`.

## 11. Linear Agent (chat)

- **User message:** right-aligned, bg `lch(96.5 0 282)` / `lch(13.861 1.043 272)`, r8, pad 8/12, 15/450; issue mentions render as chips.
- **Agent turn:** status line 13/500 meta, then a collapsible "Worked for N seconds ▸" listing steps ("Searched projects "…"", "Created issue"); result line 12/450.
- **Result cards:** issue card r6, 0.5px popover border, ID 12/500 meta, title 12/500, props row; deleted entities get a "Deleted" badge.
- **Footer & composer:** feedback row of 24px ghost icons (👍 👎 copy). Timestamp header 12/500 placeholder color. Reply box raised (D `lch(11.033 1.3 272)`), r10, `--shadow-low`, "Skills ▾" + attach + send/stop. Chat title is auto-generated.
- **Loading states:** "Thinking…" → tool gerunds ("Searching projects…", "Creating issue…", "Deleting issue…") → "Working…" → "Worked for Ns". Labels crossfade at 150ms.
- **Text shimmer:** the span is `color: transparent`. Its background is an inline SVG (180×72: four 18×36 bars, `rotate(-30)`, `feGaussianBlur` 6, fills `#5e6ad2`, `#5e6ad2`, `#a0a0a2`, `#a0a0a2` @.5), clipped to the text. A `::after` copy sweeps `translateX(0→100%)`: keyframes 0%/100% at 0, 75–99.999% at 100%; `2.4s linear infinite`.
- **Skeletons:** bars (10–12px high, widths vary) whose `::after` sweeps `translateX(-100%→100%)` `3s linear infinite`.
- **Tool approval:** create/delete actions ran directly in this workspace; no approve/deny UI appeared. Coding sessions, where approvals would apply, aren't enabled on this plan.

## 12. Icons

16px default (14 in menus/status), solid, `currentColor`, rounded geometry.
```html
<!-- Status 14×14: ring 1.5 + pie that grows with progress (In Progress shown) -->
<svg viewBox="0 0 14 14"><rect x="1" y="1" width="12" height="12" rx="6" fill="none" stroke="lch(80% 90 85)" stroke-width="1.5"/>
  <path fill="lch(80% 90 85)" d="M3.5,3.5 L3.5,0 A3.5,3.5 0 0,1 3.5,7z" transform="translate(3.5,3.5)"/></svg>
<!-- Backlog: dashed ring · Done: filled circle + check cut-out · Canceled: × cut-out · Duplicate: slash -->
<!-- Priority 16×16: bars at x 1.5/6.5/11.5, heights 6/9/12, rx 1; Medium/Low dim bars with fill-opacity .4 -->
<svg viewBox="0 0 16 16" fill="currentColor"><rect x="1.5" y="8" width="3" height="6" rx="1"/>
  <rect x="6.5" y="5" width="3" height="9" rx="1"/><rect x="11.5" y="2" width="3" height="12" rx="1" fill-opacity="0.4"/></svg>
<!-- No priority: three 3×1.5 dashes (y 7.25, rx .5, opacity .9) · Urgent: lch(66% 80 48) rounded square with "!" -->
```

## 13. Illustrations & empty states

**In-app line art:** 1.5px strokes, two neutrals only. Outline is tertiary (`lch(39.176% 1.25 282 / 1)` / `lch(61.803% 1.2 272 / 1)`), detail is secondary (`lch(19.588% 1.25 282 / 1)` / `lch(90.451% 1.2 272 / 1)`). Occluding fill is bg-primary (`lch(97.94% 0.5 282)` / `lch(5.52% 0.4 272)`). Size 80–100px.
- **Library:** Inbox tray (78×80) · Projects isometric cubes (91×95) · project-issues "status coins" (80×74; adds stroke 2.5 knock-outs and a quaternary outline `lch(64.64% 1.25 282 / 1)`).
- **Page empty state** (left-aligned block, max-w 340): art → title 15/600 secondary → body 13/450 tertiary, lh 18.2 → primary (with kbd chord) + secondary button, gap 8.
- **Pane empty state:** 98px art + 13/500 tertiary caption.
- **Agent hero (static):** 336px Linear mark (circle cut by 4 diagonal bands).
  - Outlines: 0.5px `lch(89.84% 0 282 / 1)` (D `lch(13.08 1.48 272)`) with `vector-effect: non-scaling-stroke`, fill `lch(92.44% 0.5 282 / 0.3)`.
  - Depth: a second copy has a gradient stroke (`lch(89.84% 0 282 / 1)` → `lch(64.64% 1.25 282 / 1)`), `feGaussianBlur` 2 at opacity .2, masked to the lower half.
  - Fade: the container mask `linear-gradient(rgb(0, 0, 0), rgba(0, 0, 0, 0) 60%)` dissolves it into the page.

**Marketing site** (dark only; tokens authored as **hex**):
- **Backgrounds:** `#08090a` (level-0) · `#0f1011` · `#141516` · `#191a1b` · `#1c1c1f` · `#232326` · `#28282c`.
- **Text:** `#f7f8f8` / `#d0d6e0` / `#8a8f98` / `#62666d`.
- **Borders and accents:** borders `#23252a` and `#34343a`, line `#37393a`; brand `#5e6ad2`; accent `#7170ff` (hover `#828fff`).

Four illustration families, each with its own recipe:
- **Isometric wireframes:** 2:1 dimetric (26.57° edges plus verticals), with every block corner rounded. Strokes are 0.5px: `#d0d6e0` for front edges, `#3e3e44`/`#2e2e32` for hidden ones. Solids are filled with the page bg `#08090a` so they occlude what's behind. Connectors are dashed `1px 3px`. Depth comes from drop shadows tinted the page bg color (blur 6–16), never from colored glow. Each figure is captioned "FIG 0.1" in Geist Mono 12px uppercase `#8a8f98`; figures sit in columns split by hairlines, with no card.
- **Live UI mockups:** frame r12, 0.5px `rgba(255,255,255,.12)`, bg `#0f1011`. Edges fade into `#08090a` over 24–50% instead of having a border. Spotlight masks use `radial-gradient(200px …)`.
- **Data art:** 0.5px lines and 3.5px dots; hue only in `#5e6ad2`, `#00b8cc`, `#f34e52`, `#ff7236`, `#f0bf00`.
- **Blog covers:** monochrome generative line work (helix, dither, fans of lines). Photography is B&W.
- **Motion:**
  - Hero words reveal one by one from blurred and transparent to sharp.
  - Dot-matrix glyphs breathe: opacity .3↔1 over 2.8s.
  - `pillarHeroPulse` ring: 1.75s, `cubic-bezier(.66,0,0,1)`.
  - Agent badge shimmer: same SVG-bars recipe as §11.
- **Type:** H1 64/64, weight 510, ls −0.022em. `/method` uses Tiempos Headline as a serif.

## 14. Rules of thumb

- 13/500 for labels, 12/500 for buttons, 450 for running text.
- Raised elements get `--shadow-ring` (0.5px alpha ring), never a solid 1px gray border.
- One accent. Status, priority and labels carry all other hue. Line art and illustrations stay grayscale.
- Hover changes background, not text weight. Highlights move instantly; surfaces animate in ≤300ms.
- Popovers r12, modal r21, inline actions are pills.
- Dark mode: lighten surfaces per level on hue 272, swap black rings for `lch(100 0 0 / 0.08–0.23)`, and reserve pure `lch(100 0 272)` for primary text.
- Every command needs a visible shortcut and a ⌘K entry. Loading states show a verb ("Searching…") with a shimmer, never a spinner.

# Brand

The X mark, shared with xhire (`../xhire/brand`): two chevrons meeting in the middle, each a
13-unit stroke bent at 112°, rounded to match the UI: its ends by 0.3 of the stroke, its bend by
1.6 outside and 0.6 inside.

Each folder holds one colour: `black` (#171717, for light backgrounds) and `white` (#ffffff,
for dark ones).

- `mark.svg`: the mark alone, xhire's file as it is.
- `horizontal.svg`: "Xsocial", the logo, as xhire's "Xhire" is drawn: xhire's capital X (the
  mark, its chevrons nearly touching), then "social" in Rubik at weight 480, tracked -0.73
  units, outlined, its ascenders (the l) 100 units tall, set 2 units further from the X than
  xhire's h, as a round s needs less room than a stem.
- `avatar.png`: the mark on a 1024px square tile, safe for a circle crop; xhire's file as it is.

## Icons, one per channel

The installed app and the one under development run side by side (AGENTS.md, Channels), so
each has its own icon, telling them apart in the Dock, the taskbar and Chrome's toolbar:

- **prod** (`icon.svg`, `extension.svg`), the app installed from xsocial.ahmedghait.com and its
  extension: the white mark on a plain ink tile.
- **dev** (`dev/icon.svg`, `dev/extension.svg`), the app `pnpm dev` runs and its
  extension: a blueprint, in the manner of Zed's icon. A royal blue tile ruled with a fine white
  grid, with a faint grain, and the mark as a pane of frosted glass: translucent white with a
  bright rim, so the grid shows through, and a soft shadow.

`icon.svg` is the desktop app's icon: the tile has rounded corners and a transparent margin, on
Apple's 824-in-1024 grid, so it sits in the Dock like the other apps (macOS frames a full-bleed
square icon in grey).

`extension.svg` is the Chrome extension's icon: the same tile and mark, but the tile fills the
whole canvas and the mark is 62.5% of its height, its longer side (as `icon.svg`'s). Chrome's toolbar shows icons at 16px with no
frame of its own, so `icon.svg`'s Dock margin would make the mark look small beside other
extensions'. The dev one rules a coarser grid than the app's and fills the glass more, so the
mark stays crisp at 16px. Regenerate their sizes after a change:

```sh
for size in 16 32 48 128; do
  rsvg-convert -w $size -h $size brand/extension.svg -o extension/icons/prod/$size.png
  rsvg-convert -w $size -h $size brand/dev/extension.svg -o extension/icons/dev/$size.png
done
```

## Where the desktop app uses it

- **App icon** (Dock, taskbar, installers): `icon.svg` for prod, `dev/icon.svg` for dev.
  Operating systems show one app icon whatever the theme, and both tiles read on light and dark
  Docks and taskbars alike. Regenerate every size after a change, then delete the `android/` and
  `ios/` folders it also writes:

  ```sh
  pnpm desktop tauri -- icon ../brand/icon.svg
  pnpm desktop tauri -- icon ../brand/dev/icon.svg --output src-tauri/icons/dev
  ```
- **Menu-bar and tray icon**: `desktop/src-tauri/icons/tray/{black,white}.png`, the mark on a
  transparent 64px square, rendered from `mark.svg`:

  ```sh
  rsvg-convert -w 56 -h 58 --page-width 64 --page-height 64 --left 4 --top 3 \
    brand/black/mark.svg -o desktop/src-tauri/icons/tray/black.png
  ```

  macOS gets the black one as a template image and recolours it for light and dark menu bars;
  Windows gets white on a dark taskbar and black on a light one (`desktop/src-tauri/src/lib.rs`).
  Both channels share it; the dev app's menu says "Xsocial Dev".
- **In the window**: `horizontal.svg` in the text colour, as tall as heading-md's letters
  (`Logo` in `packages/ui/src/logo.tsx`, shared with the extension's panel).
- **Behind the agent's box** on a new chat: `ghost.svg`, the mark's own edge as a hairline
  fading out downward (`GhostMark`, same file), drawn in the panel's hairline grey in either theme.

## Rules

- Keep clear space around the logo of at least half the mark's height.
- Do not use the mark below 12px.
- Never mirror, rotate or recolour the mark. Keep the gap between its chevrons, except in
  `horizontal.svg`, where they nearly touch to read as a capital X.

# xsocial

A desktop app built with Tauri, backed by a Cloudflare Worker.

| Workspace | What it is |
| --- | --- |
| `desktop` | Tauri 2 app: React + Vite frontend (`src/`), Rust shell (`src-tauri/`). |
| `worker` | Cloudflare Worker, our backend. |
| `packages/common` | TypeScript utilities shared by the workspaces. |

## Development

Requirements: Node 24 (`.nvmrc`), pnpm 11, and a Rust toolchain
([Tauri prerequisites](https://tauri.app/start/prerequisites/)).

```sh
pnpm install
pnpm dev          # every workspace's dev task, through turbo
pnpm typecheck    # tsc, plus cargo check for the desktop shell
pnpm test
pnpm lint         # Biome; `pnpm format` to fix

# One workspace: pnpm <workspace> <script> [-- args]. Dependencies are rebuilt first.
pnpm desktop dev      # open the app with hot reload
pnpm desktop bundle   # build the installers
pnpm worker dev       # serve the backend locally
pnpm worker deploy
```

## Releasing the desktop app

Publish a release on GitHub with the version as its tag, e.g. `v1.2.0`. The tag is the app's
version: `.github/workflows/release.yml` builds the installers with it (the `version` in
`desktop/src-tauri/tauri.conf.json` only names development builds), attaches them to the
release, and uploads them to the `xsocial` R2 bucket, served at
`https://xsocial.ahmedghait.com`: under `desktop/<version>/`, and under fixed names, the links
we give users:

- macOS: <https://xsocial.ahmedghait.com/desktop/latest/Xsocial.dmg>
- Windows: <https://xsocial.ahmedghait.com/desktop/latest/Xsocial-setup.exe>
- Ubuntu: <https://xsocial.ahmedghait.com/desktop/latest/Xsocial.deb>

The upload reads the GitHub environment `production`: its variable `CLOUDFLARE_ACCOUNT_ID` and
its secret `CLOUDFLARE_API_TOKEN` (a token with "Workers R2 Storage: Edit").

The installers are a universal macOS DMG (Apple Silicon and Intel), a Windows setup `.exe`
(installs for the current user, no administrator rights) and an Ubuntu `.deb` for x86-64, built
on Ubuntu 22.04 so it installs there and on every later release. "Run workflow" in the Actions
tab builds them as artifacts, without publishing them.
Locally, `pnpm desktop bundle -- --target universal-apple-darwin` builds the DMG (after
`rustup target add x86_64-apple-darwin`); the Windows installer can only be built on Windows,
and the `.deb` on Linux, with `pnpm desktop bundle -- --bundles deb` after installing the
libraries the release workflow installs.

### Installing

The installers are not code signed: our users are few and allow the app once by hand.

- **macOS**: open the DMG and drag Xsocial to Applications. The first launch is blocked
  ("Apple could not verify…"); click Done, then System Settings → Privacy & Security →
  "Open Anyway" next to Xsocial, and confirm. Later launches open normally.
- **Windows**: run the setup `.exe`. SmartScreen shows "Windows protected your PC"; click
  More info → Run anyway.
- **Ubuntu**: `sudo apt install ./Xsocial.deb` from the folder it was downloaded to; apt also
  installs the libraries it needs (WebKitGTK, GTK, the tray's app indicator). Xsocial then
  appears among the applications. On GNOME, the tray icon needs the AppIndicator extension,
  which Ubuntu ships turned on.

Working agreements (commits, code style, dependencies) are in [AGENTS.md](AGENTS.md); the
design system is in [DESIGN.md](DESIGN.md).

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

`.github/workflows/release.yml` builds a universal macOS DMG (Apple Silicon and Intel) and a
Windows setup `.exe` (installs for the current user, no administrator rights), and attaches
them to a draft GitHub release. Bump `version` in `desktop/src-tauri/tauri.conf.json`, then
tag the commit with it:

```sh
git tag desktop-v0.1.0
git push origin desktop-v0.1.0
```

"Run workflow" in the Actions tab builds the same installers as artifacts, without a release.
Locally, `pnpm desktop bundle -- --target universal-apple-darwin` builds the DMG (after
`rustup target add x86_64-apple-darwin`); the Windows installer can only be built on Windows.

Until the app is code signed, users see a warning on first launch:

- **macOS**: set the repository secrets `APPLE_CERTIFICATE` (a base64 "Developer ID
  Application" .p12), `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`,
  `APPLE_PASSWORD` (an app-specific password) and `APPLE_TEAM_ID`, and the workflow signs and
  notarizes the app. Without them it is ad-hoc signed, and users must open it once from
  System Settings → Privacy & Security → "Open Anyway".
- **Windows**: SmartScreen shows "Windows protected your PC" (More info → Run anyway) until
  the installer is signed, e.g. with Azure Trusted Signing through `bundle.windows.signCommand`.

Working agreements (commits, code style, dependencies) are in [AGENTS.md](AGENTS.md); the
design system is in [DESIGN.md](DESIGN.md).

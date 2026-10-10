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

The app's version is written once, as the `version` in `desktop/package.json`
(`tauri.conf.json` reads it from there), and every build shows it in Settings. To release:

1. Bump that `version`, e.g. to `1.2.0`, in a PR, and merge it.
2. Publish a release on GitHub tagged with it, `v1.2.0`.

`.github/workflows/release.yml` refuses a release whose tag is not that version, so the repo and
its releases cannot drift apart. It builds the installers, attaches them to the release, and
uploads them to the `xsocial` R2 bucket, served at
`https://xsocial.ahmedghait.com`: under `desktop/<version>/`, and under fixed names, the links
we give users:

- macOS: <https://xsocial.ahmedghait.com/desktop/latest/Xsocial.dmg>
- Windows: <https://xsocial.ahmedghait.com/desktop/latest/Xsocial-setup.exe>

The upload reads the GitHub environment `production`: its variable `CLOUDFLARE_ACCOUNT_ID` and
its secret `CLOUDFLARE_API_TOKEN` (a token with "Workers R2 Storage: Edit").

The installers are a universal macOS DMG (Apple Silicon and Intel) and a Windows setup `.exe`
(installs for the current user, no administrator rights). "Run workflow" in the Actions tab
builds them as artifacts, without publishing them.
Locally, `pnpm desktop bundle -- --target universal-apple-darwin` builds the DMG (after
`rustup target add x86_64-apple-darwin`); the Windows installer can only be built on Windows.

### Installing

The installers are not code signed: our users are few and allow the app once by hand.

- **macOS**: open the DMG and drag Xsocial to Applications. The first launch is blocked
  ("Apple could not verify…"); click Done, then System Settings → Privacy & Security →
  "Open Anyway" next to Xsocial, and confirm. Later launches open normally.
- **Windows**: run the setup `.exe`. SmartScreen shows "Windows protected your PC"; click
  More info → Run anyway.

Working agreements (commits, code style, dependencies) are in [AGENTS.md](AGENTS.md); the
design system is in [DESIGN.md](DESIGN.md).

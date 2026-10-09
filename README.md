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

Working agreements (commits, code style, dependencies) are in [AGENTS.md](AGENTS.md); the
design system is in [DESIGN.md](DESIGN.md).

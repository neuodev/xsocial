# xsocial

A desktop app built with Tauri, backed by a Cloudflare Worker.

| Workspace | What it is |
| --- | --- |
| `desktop` | Tauri 2 app: React + Vite frontend (`src/`), Rust shell (`src-tauri/`). |
| `worker` | Cloudflare Worker, our backend. |
| `packages/common` | TypeScript utilities shared by the workspaces. |

## Development

Requirements: Node 24 (`.nvmrc`), pnpm 11, and rustup
([Tauri prerequisites](https://tauri.app/start/prerequisites/)), which installs the Rust version
pinned in `desktop/src-tauri/rust-toolchain.toml` on the first `cargo` run.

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

1. Bump that `version`, e.g. to `1.2.0`, and the same `version` in `desktop/src-tauri/Cargo.toml`
   (`cargo test` fails while they differ), in a PR, and merge it.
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

### Updates

The installed app updates itself (`desktop/src-tauri/src/updates.rs`, Tauri's updater plugin):
it reads <https://xsocial.ahmedghait.com/desktop/latest/update.json> at launch and every hour,
downloads a newer release at once, and installs it at the first quiet moment, restarting into it:
no run collecting, no chat being answered, no comment being sent, and the window not in use.
Until then the window's top bar offers "Update to <version>" to restart into it now. The update
keeps the user's data, which lives outside the app. The dev build never updates itself.

Each release signs its update files, and the app installs only files signed with the key whose
public half is `plugins.updater.pubkey` in `tauri.conf.json`. The workflow signs with the
private half, the repository secret `TAURI_SIGNING_PRIVATE_KEY` (and
`TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, empty for a key without a password); with no key, the
release fails. Keep a copy of the private key somewhere safe, such as a password manager:
lost, the installed apps can never be updated again, only reinstalled from the DMG or setup
`.exe`; leaked, anyone could sign an update they would install. To set it up once, from the
key file `pnpm desktop tauri -- signer generate -w ~/.tauri/xsocial-updater.key` writes:

```sh
gh secret set TAURI_SIGNING_PRIVATE_KEY < ~/.tauri/xsocial-updater.key
```

Each signature also records the version it was made for, and the app refuses an update whose
signature names another version than `update.json` does (`requireSignedVersion`), so a forged
manifest cannot pass an old release off as a new one.

`update.json` lists, per platform, the update file and its signature: the universal
`Xsocial_<version>_universal.app.tar.gz` for both kinds of Mac, and the setup `.exe` for
Windows, which the app runs in its passive mode (a progress bar, no questions).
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

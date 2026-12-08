# xsocial

A desktop app built with Tauri, backed by our API, a Cloudflare Worker.

| Workspace | What it is |
| --- | --- |
| `desktop` | Tauri 2 app: React + Vite frontend (`src/`), Rust shell (`src-tauri/`). |
| `api` | Our backend, in Rust (`workers-rs`), run as a Cloudflare Worker. |
| `packages/core` | Rust shared by the desktop app and the API: the enums, in time the pure rules. |
| `packages/common` | TypeScript utilities shared by the workspaces. |

## Development

Requirements: Node 24 (`.nvmrc`), pnpm 11, and rustup
([Tauri prerequisites](https://tauri.app/start/prerequisites/)), which installs the Rust version
pinned in `rust-toolchain.toml` on the first `cargo` run. The Rust crates are one Cargo
workspace (the root `Cargo.toml`), built into the root `target/`.

```sh
pnpm install
pnpm dev          # the app with hot reload, the extension's dev copy and the API, at once,
                  # @xsocial/ui and @xsocial/common rebuilt as they change
pnpm typecheck    # tsc, plus cargo check for the desktop shell and the API
pnpm test
pnpm lint         # Biome; `pnpm format` to fix

# One workspace: pnpm <workspace> <script> [-- args]. Dependencies are rebuilt first.
pnpm desktop bundle   # build the installers
pnpm api dev          # serve the backend locally
pnpm api deploy

# Every Rust crate at once, from the root.
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Releasing

The app's version is written once, as the `version` in `desktop/package.json`
(`tauri.conf.json` reads it from there), and every build shows it in Settings. To release:

1. Bump that `version`, e.g. to `1.2.0`, and the same `version` in `desktop/src-tauri/Cargo.toml`
   (`cargo test` fails while they differ), in a PR, and merge it.
2. On a Mac, `git switch main && git pull`, then run `./scripts/release.sh`. It builds macOS,
   Windows and Linux one after another, each with every core; `--parallel` builds them at once,
   sharing half the Mac's cores.

Stopped part-way (a build failed, the network dropped), run it again: it goes on from where it
was, skipping what it finished (it asks; `--resume` or `--fresh` decide without asking).

The script releases from `main` as pushed, and refuses uncommitted changes, another commit, or a
version already released, so the repo and its releases cannot drift apart. It builds the
installers on your Mac (GitHub's macOS and Windows runners cost far more), migrates and deploys
the API to <https://api.xsocial.ahmedghait.com> (once every installer is built, before any is
published), tags the GitHub release `v1.2.0` with its notes (no files), and uploads the
installers to the `xsocial-assets` R2 bucket, served at `https://xsocial.ahmedghait.com`: under
`desktop/<version>/`, and under fixed names, the links we give users:

- macOS: <https://xsocial.ahmedghait.com/desktop/latest/Xsocial.dmg>
- Windows: <https://xsocial.ahmedghait.com/desktop/latest/Xsocial-setup.exe>
- Linux: <https://xsocial.ahmedghait.com/desktop/latest/Xsocial.deb>

The installers are a universal macOS DMG (Apple Silicon and Intel), a Windows setup `.exe`
(installs for the current user, no administrator rights), cross-compiled from macOS, and an x64
Linux `.deb`, built in Docker (`scripts/linux/build.sh`, which also runs alone to try the Linux
build). Once, install what the script needs, sign in to GitHub and Cloudflare (the
upload and the deploy use your wrangler login), and set the API's secret:

```sh
brew install nsis llvm lld
brew install --cask docker   # then open Docker Desktop: the Linux build needs it running
cargo install --locked cargo-xwin
gh auth login
pnpm --dir api exec wrangler login
pnpm --dir api exec wrangler secret put SECRETS_KEY
```

### Updates

The installed app updates itself (`desktop/src-tauri/src/updates.rs`, Tauri's updater plugin):
it reads <https://xsocial.ahmedghait.com/desktop/latest/update.json> at launch and every hour,
downloads a newer release at once, and installs it at the first quiet moment, restarting into it:
no run collecting, no chat being answered, no comment being sent, and the window not in use.
Until then the window's top bar offers "Update to <version>" to restart into it now. The update
keeps the user's data, which lives outside the app. The dev build never updates itself.

Each release signs its update files, and the app installs only files signed with the key whose
public half is `plugins.updater.pubkey` in `tauri.conf.json`. The script signs with the
private half, the key file `~/.tauri/xsocial-updater.key` (or `TAURI_SIGNING_PRIVATE_KEY`),
which has no password; with no key, the release
fails. Keep a copy of the private key somewhere safe, such as a password manager:
lost, the installed apps can never be updated again, only reinstalled from the DMG or setup
`.exe`; leaked, anyone could sign an update they would install. To release from another Mac,
copy the key file there; `pnpm desktop tauri -- signer generate -w ~/.tauri/xsocial-updater.key`
made it, once, and a new key would lock out every installed app.

Each signature also records the version it was made for, and the app refuses an update whose
signature names another version than `update.json` does (`requireSignedVersion`), so a forged
manifest cannot pass an old release off as a new one.

`update.json` lists, per platform, the update file and its signature: the universal
`Xsocial_<version>_universal.app.tar.gz` for both kinds of Mac, the setup `.exe` for
Windows, which the app runs in its passive mode (a progress bar, no questions), and the `.deb`
for Linux (under `linux-x86_64-deb`, signed by the release script), which the app installs with
`pkexec dpkg -i`, asking for the user's password.
To build the installers without releasing them, `pnpm desktop bundle -- --target
universal-apple-darwin` builds the DMG (after `rustup target add x86_64-apple-darwin`).

### Installing

The installers are not code signed: our users are few and allow the app once by hand.

- **macOS**: open the DMG and drag Xsocial to Applications. The first launch is blocked
  ("Apple could not verify…"); click Done, then System Settings → Privacy & Security →
  "Open Anyway" next to Xsocial, and confirm. Later launches open normally.
- **Windows**: run the setup `.exe`. SmartScreen shows "Windows protected your PC"; click
  More info → Run anyway.
- **Linux**: install the `.deb` (`sudo apt install ./Xsocial.deb`). The session is kept in the
  desktop's keyring (GNOME Keyring or KWallet), which must be running.

Working agreements (commits, code style, dependencies) are in [AGENTS.md](AGENTS.md); the
design system is in [DESIGN.md](DESIGN.md).

![](https://ahmedghait.com/api/visit/xsocial)

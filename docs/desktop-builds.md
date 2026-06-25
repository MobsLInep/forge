# Desktop builds & releases (Tauri 2)

The desktop app (`apps/desktop`) is a thin Tauri 2 shell around the **same**
`apps/web` build — it never forks the UI. The native niceties (system tray,
notifications, deep links, auto-update) are wired in
`apps/desktop/src-tauri/src/lib.rs` and feature-detected at runtime by
`apps/web/src/lib/desktop.ts`, so the web build is unaffected.

This doc covers building installers per OS, the native features, and code
signing — including **honest costs** — without blocking unsigned local builds.

## What gets built

| OS | Bundle targets | Notes |
| --- | --- | --- |
| Windows | `.msi` (WiX) + `.exe` (NSIS) | per-machine install |
| macOS | `.app` + `.dmg` | universal (Apple Silicon + Intel) in CI |
| Linux | `.AppImage` + `.deb` | deb depends on `libwebkit2gtk-4.1-0`, `libgtk-3-0` |

Tauri only builds targets valid for the **host** OS, so you produce Windows
artifacts on Windows, macOS on macOS, and Linux on Linux. The cross-OS matrix
lives in CI (see *Releasing* below).

## Native features

- **System tray** — show/hide the window, "Check for Updates…", quit.
- **Native notifications** — the frontend raises OS toasts via the notification
  plugin's global JS API (`notifyDesktop` in `desktop.ts`): when an issue is
  assigned to you, and when a new comment @mentions you. No-ops in the browser.
- **Deep links** — `forge://issue/<wid>/<pid>/<iid>` focuses the app and opens
  that issue. Registered as the `forge://` scheme; a second launch is funneled
  into the running instance (single-instance) and its URL forwarded to the SPA.
  Test once installed (or in `tauri dev`):
  ```sh
  xdg-open "forge://issue/<wid>/<pid>/<iid>"     # Linux
  open "forge://issue/<wid>/<pid>/<iid>"         # macOS
  start "forge://issue/<wid>/<pid>/<iid>"        # Windows
  ```
- **Auto-update** — on launch (and from the tray) the app checks the updater
  endpoint in `tauri.conf.json` and, if a newer signed release exists, offers to
  install it. Entirely best-effort: with no endpoint/key configured it silently
  does nothing, so unsigned local builds are unaffected.

## Local build (unsigned)

Unsigned builds need **no certificates and no secrets** — this always works.

### Prerequisites

- Node ≥ 20 (the repo uses 22 via corepack), pnpm, Rust stable.
- OS bundling libraries:

  **Linux (Debian/Ubuntu):**
  ```sh
  sudo apt-get install -y \
    libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
    librsvg2-dev patchelf file build-essential libssl-dev
  ```
  `libwebkit2gtk-4.1-dev` is the webview Tauri renders into and is **required to
  compile** — without it `cargo`/`tauri build` fails at link time. (Note: a
  sandbox without these libs and without `sudo` cannot build the Linux desktop
  app; install them on a normal dev box or use CI.)

  **macOS:** Xcode Command Line Tools (`xcode-select --install`).

  **Windows:** the Microsoft C++ Build Tools and the WebView2 runtime (present on
  Windows 11; the bootstrapper bundles it otherwise).

### Build

```sh
pnpm install
pnpm desktop:build      # → apps/desktop/src-tauri/target/release/bundle/<target>/...
# or run the unpackaged app during development:
pnpm desktop:dev
```

Icons for every platform (`.ico`, `.icns`, PNG set) live in
`apps/desktop/src-tauri/icons/` and are regenerated from a source PNG with
`pnpm --filter @forge/desktop tauri icon <path-to-1024.png>`.

> **Linux AppImage + FUSE.** The AppImage step runs `linuxdeploy`, which is
> itself an AppImage and needs FUSE to mount. On a host without FUSE (many
> containers/sandboxes) it fails with `failed to run linuxdeploy`; the `.deb`
> still builds fine. Work around it by extracting instead of mounting:
> ```sh
> APPIMAGE_EXTRACT_AND_RUN=1 pnpm desktop:build
> ```
> The release workflow sets this env var for the same reason.

## Code signing (honest costs)

Signing is **only needed for distribution** — to avoid OS "unknown developer"
warnings and to enable auto-update. Local/unsigned builds skip all of this. CI
signs automatically **when the secrets are present** and falls back to unsigned
when they aren't.

### Tauri updater signing (free)

The auto-updater verifies a minisign signature over each release. Generate a
keypair once (no cost):

```sh
pnpm --filter @forge/desktop tauri signer generate -w forge-updater.key
```

- Put the **public** key in `tauri.conf.json` → `plugins.updater.pubkey`
  (currently a placeholder).
- Add the **private** key + its password as repo secrets
  `TAURI_SIGNING_PRIVATE_KEY` / `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
- Point `plugins.updater.endpoints` at where you publish `latest.json` (the
  default template is the GitHub Releases `latest` asset).

`createUpdaterArtifacts` is left **false** in the committed config so unsigned
local builds never need a key; the release workflow flips it on automatically
only when `TAURI_SIGNING_PRIVATE_KEY` is set.

### Windows Authenticode (paid)

- Requires a code-signing certificate from a CA. Costs roughly **$100–$400/yr**
  (OV); an **EV** certificate (~**$250–$700/yr**, hardware token or cloud HSM)
  clears SmartScreen reputation immediately rather than over time.
- Wire it via Tauri's `bundle.windows.certificateThumbprint` /
  `signCommand`, or sign the produced `.msi`/`.exe` with `signtool`/`osslsigncode`
  in CI. Unsigned Windows installers still run, but show a SmartScreen warning.

### macOS signing + notarization (paid)

- Requires the **Apple Developer Program: $99/yr**. With it you get a
  "Developer ID Application" certificate for signing and can notarize.
- The release workflow already reads the standard env vars — set these secrets to
  enable it:
  `APPLE_CERTIFICATE` (base64 .p12), `APPLE_CERTIFICATE_PASSWORD`,
  `APPLE_SIGNING_IDENTITY`, and for notarization `APPLE_ID`, `APPLE_PASSWORD`
  (an app-specific password), `APPLE_TEAM_ID`.
- Without notarization, Gatekeeper blocks the app on other Macs (users must
  right-click → Open). Notarized + stapled `.dmg`s open cleanly.

### Linux (no signing required)

AppImage and `.deb` need no certificate. You can optionally GPG-sign the `.deb`
for an apt repo, but it isn't required to install.

## Releasing

`.github/workflows/release.yml` runs on a `v*` tag (or manual dispatch) and:

1. builds the app on `macos-latest`, `ubuntu-22.04`, and `windows-latest`;
2. installs the Linux bundling deps listed above;
3. enables updater artifacts when the signing key secret is set;
4. signs + notarizes when the relevant secrets are set (otherwise unsigned);
5. uploads all installers (and `latest.json` + signatures when signing) to a
   GitHub Release for the tag.

```sh
# cut a release
git tag v0.6.0
git push origin v0.6.0
```

With **no signing secrets configured**, the workflow still succeeds and attaches
unsigned installers for all three OSes — so a fork can ship out of the box and
add signing later by setting the secrets above.

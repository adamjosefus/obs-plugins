# obs-plugins

OBS Studio plugins written in Rust, for macOS and Windows.

- **Fast Blur**: GPU blur for any source or scene.
- **Sound Desk**: equalizer and compressor with a graphical panel, like on a digital mixing desk.

## Install

- [**Download for Windows**](https://github.com/adamjosefus/obs-plugins/releases/latest/download/obs-plugins-windows-setup.exe) (10+, x64)
- [**Download for macOS**](https://github.com/adamjosefus/obs-plugins/releases/latest/download/obs-plugins-macos.pkg) (12+, Apple Silicon and Intel)

You need OBS 30 or newer.

The wizard finds the right folder and has both plugins selected. It is not signed yet, so the system warns you
the first time.

**Windows**

1. Run the downloaded file.
2. If you see "Windows protected your PC", click **More info**, then **Run anyway**.
3. Click through the wizard and start OBS.

**macOS**

1. Open the downloaded file.
2. If macOS refuses, close the message, open **System Settings → Privacy & Security**, scroll down and click
   **Open Anyway**.
3. Click through the wizard and start OBS.

To remove the plugins, use Installed apps on Windows. On macOS delete `fast-blur.plugin` and `sound-desk.plugin`
from `~/Library/Application Support/obs-studio/plugins`.

### Without the wizard

**macOS**: download [obs-plugins-macos.tar.gz](https://github.com/adamjosefus/obs-plugins/releases/latest/download/obs-plugins-macos.tar.gz). The build is not notarized, so clear the quarantine flag:

```sh
mkdir -p ~/Library/Application\ Support/obs-studio/plugins
cd ~/Library/Application\ Support/obs-studio/plugins
# Safari may have unpacked it to .tar already
tar -xf ~/Downloads/obs-plugins-macos.tar*
xattr -dr com.apple.quarantine fast-blur.plugin sound-desk.plugin
```

**Windows**: download [obs-plugins-windows.zip](https://github.com/adamjosefus/obs-plugins/releases/latest/download/obs-plugins-windows.zip). Extract the folders `fast-blur` and `sound-desk` to `C:\ProgramData\obs-studio\plugins\`, so that you get
for example `C:\ProgramData\obs-studio\plugins\sound-desk\bin\64bit\sound-desk.dll`.

## Fast Blur

A video filter that blurs any source or scene on the GPU.

| Setting | Options |
| --- | --- |
| Algorithm | Dual Kawase (fastest), Gaussian (smoothest), Box |
| Radius | 0–300 px, same strength for every algorithm |
| Direction | Both, horizontal, vertical |
| Edges | Repeat edge pixels (solid border), or blur the edges so the background shows through |
| Quality | Fast, Balanced, High (Gaussian and Box only) |

Blurred edges reach outside the source, and OBS cuts them off when it draws the source through a picture
of its exact size. So keep Fast Blur last in the filter list, and for that source in the scene:

- do not crop it with Alt-drag,
- leave Scale Filtering on Disable and Blending Mode on Normal,
- do not mix SDR sources with an HDR canvas or the other way round.

A scene nested in another scene and the preview in the filter window always cut them off.

In OBS: right-click a source → Filters → Effect Filters → **+** → Fast Blur.

## Sound Desk

Put the panel into OBS once: **Docks → Custom Browser Docks**, name `Sound Desk`, URL `http://127.0.0.1:47830`.
Then pick a sound source in the panel and add an equalizer or a compressor to it.

- **Equalizer**: drag the points. L and H cut lows and highs, 1 to 3 are bands. Double-click a band to reset
  its gain.
- **Compressor**: drag T (threshold), R (ratio) and K (knee).

In Czech the points are H, V and P, S, H.

Both are ordinary OBS filters: they are saved with the scene collection and also have plain sliders in the
Filters window. The panel reacts only to this computer. A second copy of OBS uses the next port, 47831.

## Development

```sh
(cd plugins/sound-desk/panel && bun install && bun run build)
cargo test                       # no OBS needed
cargo run -p sound-desk-server --example demo -- plugins/sound-desk/panel/dist/index.html
cargo build --release
```

| Path | What |
| --- | --- |
| `crates/obs-sys` | Bindings to `libobs`, no SDK needed |
| `plugins/fast-blur/plan` | Settings → list of GPU passes, pure functions |
| `plugins/fast-blur/src` | The OBS filter and its shader |
| `plugins/sound-desk/dsp` | Equalizer, compressor and spectrum, pure math |
| `plugins/sound-desk/server` | Local web server for the panel, knows nothing about OBS |
| `plugins/sound-desk/panel` | The panel: React, Effect, Bun |
| `plugins/sound-desk/src` | The OBS filters |
| `crates/render-test` | Runs both plugins in a real OBS and measures the result |
| `scripts/package.ts` | Packs the binary for macOS or Windows |
| `scripts/installer.ts` | Builds the setup wizard for macOS or Windows |

To release, set `version` in `Cargo.toml`, run `cargo check` to update `Cargo.lock`, merge, and push a tag with
the same number, such as `v0.1.0`. CI tests the build and publishes it. Every other build is in
[Actions](../../actions) for 90 days.

CI runs the blur test on OpenGL, Direct3D 11 and Metal.

---

<sub>These plugins are a free hobby project, provided as is and without any warranty. You install and use them at your own risk.
Copyright © 2026 Adam Josefus, licensed under [GPL-2.0-or-later](LICENSE).</sub>

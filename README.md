# obs-plugins

OBS Studio plugins written in Rust, for macOS and Windows.

## Fast Blur

A video filter that blurs any source or scene on the GPU.

| Setting | Options |
| --- | --- |
| Algorithm | Dual Kawase (fastest), Gaussian (smoothest), Box |
| Radius | 0–300 px, same strength for every algorithm |
| Direction | Both, horizontal, vertical |
| Edges | Repeat edge pixels (solid border), or blur the edges so the background shows through |
| Quality | Fast, Balanced, High (Gaussian and Box only) |

### Install

Download the build from the latest run in [Actions](../../actions), then restart OBS.

**macOS** (12+, Apple Silicon and Intel). The build is not notarized, so clear the quarantine flag:

```sh
mkdir -p ~/Library/Application\ Support/obs-studio/plugins
cd ~/Library/Application\ Support/obs-studio/plugins
unzip -o ~/Downloads/fast-blur-macos.zip && tar -xzf fast-blur-macos.tar.gz && rm fast-blur-macos.tar.gz
xattr -dr com.apple.quarantine fast-blur.plugin
```

**Windows** (x64). Extract the `fast-blur` folder to `C:\ProgramData\obs-studio\plugins\`, so that you get
`C:\ProgramData\obs-studio\plugins\fast-blur\bin\64bit\fast-blur.dll`.

Blurred edges reach outside the source. Keep Fast Blur last in the filter list, and do not crop the
source with Alt-drag, or the soft edge gets cut off. The filter window preview cuts it off too.

In OBS: right-click a source → Filters → Effect Filters → **+** → Fast Blur.

## Development

```sh
cargo test                       # pass planning, no OBS needed
cargo build --release -p fast-blur
```

| Path | What |
| --- | --- |
| `crates/obs-sys` | Bindings to `libobs`, no SDK needed |
| `plugins/fast-blur/plan` | Settings → list of GPU passes, pure functions |
| `plugins/fast-blur/src` | The OBS filter and its shader |
| `crates/render-test` | Renders through a real OBS and measures the blur |
| `scripts/package.ts` | Packs the binary for macOS or Windows |

CI runs the render test on OpenGL, Direct3D 11 and Metal.

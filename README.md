# otd-rotation-sync

This is a macOS daemon that automatically syncs OpenTabletDriver's display area, tablet area, and rotation whenever your display rotates or rearranges.

It fixes the macOS OpenTabletDriver bug where rotating a pen display leaves the cursor misaligned (wrong bounds, inverted rotation angle, and unswapped portrait width/height) until you manually reconfigure or restart OTD.

## Design

I built this in Rust and made it event-driven so it uses minimal system resources and runs smoothly on older machines too—a rotation sync tool shouldn't eat up CPU or RAM all the time. It has zero external crates, compiles to a ~395 KB binary, uses under 5 MB of RAM, and does zero polling. It just hooks macOS `CGDisplayRegisterReconfigurationCallback` and stays asleep until your display actually changes.

## How It Works

1. Registers a CoreGraphics `CGDisplayRegisterReconfigurationCallback` handler and sleeps in the CoreFoundation run loop.
2. On a display change (debounced 350 ms by default so macOS finishes updating bounds and rotation), resolves the target display by `--display` or `--vendor`/`--model`.
3. Reads the display bounds and rotation, computes the display center relative to the combined display origin, converts the angle for OpenTabletDriver (`otd_rot = (360 - mac_rot + base_rotation) % 360`), and swaps tablet width/height at 90°/270°.
4. Applies the update via `OpenTabletDriver.Console`:
   - `setdisplayarea <tablet> <w> <h> <cx> <cy>`
   - `settabletarea <tablet> <tw> <th> <tcx> <tcy> <rot>`
   - `savedefaultsettings`
5. Skips redundant updates when the computed state matches the last successful sync.

## Requirements

- macOS (Apple Silicon or Intel)
- [OpenTabletDriver](https://opentabletdriver.net/) installed with `OpenTabletDriver.Daemon` running

## Install

### Homebrew Tap

```sh
brew install mackenzietsai/tap/otd-rotation-sync
```

### crates.io

```sh
cargo install otd-rotation-sync
```

### Prebuilt Release Binary

Download the tarball for your Mac from the [Releases](https://github.com/mackenzietsai/otd-rotation-sync/releases) page (`aarch64-apple-darwin` for Apple Silicon, `x86_64-apple-darwin` for Intel):

```sh
shasum -a 256 -c otd-rotation-sync-v0.1.0-aarch64-apple-darwin.tar.gz.sha256
tar -xzf otd-rotation-sync-v0.1.0-aarch64-apple-darwin.tar.gz
sudo install -m 755 otd-rotation-sync /usr/local/bin/otd-rotation-sync
```

## Usage

```sh
# List active macOS displays (IDs, vendor/model hex, bounds, rotation)
otd-rotation-sync --list-displays

# Preview computed values and OTD commands without applying changes
otd-rotation-sync --dry-run

# Sync once and exit (exit code 0 on success)
otd-rotation-sync --once

# Run as a background daemon (syncs on startup, then on every display change)
otd-rotation-sync
```

### Options

| Flag | Description | Default |
|---|---|---|
| `--once` | Sync once and exit | daemon mode |
| `--dry-run` | Print computed values and OTD commands without applying | off |
| `--list-displays` | List active displays and exit | — |
| `--display <id\|index>` | Target display by CoreGraphics ID or `--list-displays` index | match `--vendor`/`--model` |
| `--vendor <u32>` | Display vendor ID filter (decimal or `0x` hex) | `0x2034` |
| `--model <u32>` | Display model ID filter (decimal or `0x` hex) | `0x2380` |
| `--tablet <name>` | OpenTabletDriver tablet name | `Huion Kamvas Pro 24 (4K)` |
| `--otd-console <path>` | Path to `OpenTabletDriver.Console` | `$OTD_CONSOLE`, `/Applications/OpenTabletDriver.app`, or `PATH` |
| `--debounce-ms <ms>` | Delay after display change before syncing | `350` |
| `--base-width <mm>` | Tablet active width in landscape (mm) | `526.85` |
| `--base-height <mm>` | Tablet active height in landscape (mm) | `296.35` |
| `--base-rotation <deg>` | Extra rotation offset added to OTD angle | `0` |
| `--log-file <path>` | Log file path | `~/Library/Logs/otd-rotation-sync.log` |
| `--no-log` | Disable file logging (stdout still prints) | off |

### Examples

```sh
otd-rotation-sync --display 2 --once
otd-rotation-sync --vendor 0x2034 --model 0x2380 --dry-run
otd-rotation-sync --tablet "Wacom Intuos Pro" --base-width 311 --base-height 216 --debounce-ms 500
```

## License

MIT. See [LICENSE](LICENSE).

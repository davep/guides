# Guides

![Guides](https://raw.githubusercontent.com/davep/guides/refs/heads/main/.images/Guides.webp)

A cross-platform desktop GUI reader for Norton Guide (`.ng`) database files, written in Rust using `egui`/`eframe` and `norton-guide`.

## Features

- Open `.ng` files from the file dialog, drag-and-drop, the Guide Directory sidebar, or the command line.
- Tabbed interface with split panes and detached native windows.
- Guide menus, Short and Long entry viewing, See Also links, parent/previous/next entry stepping, and per-tab back/forward history.
- Classic DOS view with editable 16-colour DOS palette and text role mappings, plus configurable Modern light and dark entry colour schemes.
- Bundled DejaVu Sans Mono font with CP437 support, selection of installed system monospace fonts, and optional native platform UI font.
- In-entry find and background global search across the active guide or the full Guide Directory, supporting plain text and regular expressions, case sensitivity, and Short/Long entry filtering.
- Persistent Guide Directory (including recursive folder scanning) and bookmarks.
- Copy selected line or full entry text to the clipboard, save entry text or raw source to a file, and view guide credits and header metadata.
- Persistent configuration and session restore (open tabs, split layout, detached windows, sidebar state, bookmarks, and directory).
- Keyboard-driven navigation (`vi`/`less`-style keys) and native macOS menu bar integration.

## Installation

Prebuilt releases for macOS (Universal: Apple Silicon and Intel) and Linux (`x86_64` and `aarch64`) are published on the [GitHub Releases](https://github.com/davep/guides/releases) page, along with `SHA256SUMS.txt` and GitHub build provenance attestations.

### macOS

#### Homebrew

```sh
brew install --cask davep/tap/guides
```

This installs `/Applications/Guides.app` and clears the macOS quarantine attribute during installation.

#### Direct Download (`.dmg`)

1. Download `Guides-<version>-macos-universal.dmg` from [GitHub Releases](https://github.com/davep/guides/releases).
2. Open the disk image and drag `Guides.app` into `/Applications`.
3. Release builds are ad-hoc signed rather than Apple-notarized, so macOS Gatekeeper will block the first launch of a browser-downloaded copy. Clear the quarantine attribute once:

   ```sh
   xattr -dr com.apple.quarantine /Applications/Guides.app
   ```

   Alternatively, open it once via **System Settings -> Privacy & Security -> Open Anyway**.

### Linux

#### Debian, Ubuntu, Linux Mint, Pop!_OS (`.deb`)

Download the `.deb` matching your architecture (`amd64` or `arm64`) and install:

```sh
sudo apt install ./guides_<version>_amd64.deb
```

This installs `/usr/bin/guides`, the `.desktop` launcher entry, AppStream metadata, and the `hicolor` icon sizes.

#### Fedora, RHEL, openSUSE (`.rpm`)

Download the `.rpm` matching your architecture (`x86_64` or `aarch64`) and install:

```sh
sudo dnf install ./guides-<version>-1.x86_64.rpm
```

#### AppImage

Download the `.AppImage` matching your architecture (`x86_64` or `aarch64`) and run it directly:

```sh
chmod +x Guides-<version>-linux-x86_64.AppImage
./Guides-<version>-linux-x86_64.AppImage
```

#### Tarball (`.tar.gz`)

Download and extract `guides-<version>-linux-<arch>.tar.gz`, copy `guides` onto your `PATH` (for example `~/.local/bin/guides`), and run `./install-desktop.sh` from the extracted directory to install the `.desktop` entry and icons into `~/.local/share` (or pass `/usr/local/share` for a system-wide install).

### Cargo (`cargo install`)

Requires a Rust toolchain supporting Edition 2024 (Rust 1.95 or later). On Linux, also install `libfontconfig1-dev` and `pkg-config`.

From crates.io (once published):

```sh
cargo install guides
```

Or directly from Git:

```sh
cargo install --git https://github.com/davep/guides
```

Note that `cargo install` places a standalone `guides` executable in `~/.cargo/bin/`. It embeds the fonts and runtime icon, and on macOS it runs without Gatekeeper quarantine, but it does not create `/Applications/Guides.app` on macOS or install `.desktop`/icon files on Linux.

### Verifying Release Downloads

Verify SHA-256 checksums against `SHA256SUMS.txt` from the release page, or verify GitHub build provenance with the GitHub CLI:

```sh
gh attestation verify <downloaded-file> --repo davep/guides
```

## Building and Packaging from Source

Requires a Rust toolchain supporting Edition 2024 (Rust 1.95 or later). On Linux, install `libfontconfig1-dev`, `libxkbcommon-dev`, and `pkg-config`.

Build and run:

```sh
cargo run -- [path/to/file.ng ...]
```

Build a release binary:

```sh
cargo build --release
```

Run tests:

```sh
cargo test
```

### Platform Packaging

- **macOS:** Run `./packaging/macos/bundle.sh` to build an ad-hoc signed `target/bundle/Guides.app` for the host architecture. Pass `--universal` to build a universal (`arm64` + `x86_64`) bundle, and `--dmg` to also create `target/bundle/Guides-<version>-macos-<arch>.dmg`.
- **Linux:**
  - `./packaging/linux/install-desktop.sh [SHARE_DIR]` installs `org.davep.guides.desktop`, `org.davep.guides.metainfo.xml`, and `hicolor` icons (defaults to `~/.local/share`).
  - `cargo deb` builds a `.deb` package and `cargo generate-rpm` builds an `.rpm` package using the metadata in `Cargo.toml`.
  - `./packaging/linux/build-appimage.sh [APPIMAGETOOL_BIN]` builds an AppImage from `target/release/guides`.
  - `./packaging/linux/build-tarball.sh` builds a release `.tar.gz` archive from `target/release/guides`.
- **Windows:** `build.rs` automatically embeds `assets/icons/guides.ico` into `guides.exe` when building on Windows.

If you replace `assets/icons/icon-1024.png`, run `./scripts/generate-icons.sh` (requires ImageMagick and Python 3) to regenerate the derived PNG, `.ico`, `.icns`, and `hicolor` icon files.

## Keyboard Shortcuts

### Entry Navigation

| Shortcut | Action |
| --- | --- |
| `j` / `k` or `Down` / `Up` | Move down / up one line |
| `h` / `l` or `Left` / `Right` | Scroll horizontally left / right |
| `0` | Scroll horizontally to column 0 |
| `Space` / `f` / `PgDn` | Page down |
| `b` / `PgUp` | Page up |
| `d` / `Ctrl+D`, `u` / `Ctrl+U` | Half-page down / up |
| `g` / `Home`, `G` / `End` | Top / bottom of entry |
| `Enter` | Follow link on selected Short-entry line |
| `m` / `F10` | Open guide menus (`h`/`l` switch menu, `j`/`k`/`1`-`9`/`Enter` select) |
| `a` | Open See Also list (`j`/`k`/`1`-`9`/`Enter` select) |
| `Esc` / `Backspace` / `q` | Close popup or find bar, or go up to parent entry |
| `H` / `L` or `Alt+Left` / `Alt+Right` | History back / forward |
| `[` / `p` / `Ctrl+Left`, `]` / `Ctrl+Right` | Previous / next entry in guide |
| `Cmd/Ctrl+Home` | First entry in guide |

### Search and Application

| Shortcut | Action |
| --- | --- |
| `/` or `Cmd/Ctrl+F` | Find in current entry |
| `n` / `N` or `F3` / `Shift+F3` | Next / previous match in entry |
| `Cmd/Ctrl+Shift+F` | Global search (current guide or directory) |
| `Cmd/Ctrl+O` | Open guide |
| `Cmd/Ctrl+W` | Close tab or window |
| `Cmd/Ctrl+Alt+W` | Close other tabs |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous tab in pane |
| `Cmd/Ctrl+D` | Bookmark current entry |
| `Cmd/Ctrl+B` | Toggle Directory / Bookmarks sidebar |
| `y` / `Y` | Copy selected line / entire entry text |
| `i` | Show guide credits |
| `?` | Toggle About / shortcuts window |
| `Cmd/Ctrl+=` / `-` / `0` | Zoom guide font size in / out / reset |

## Configuration and Data

Preferences (`config.json`) and data (`directory.json`, `bookmarks.json`, `session.json`) are stored in standard OS-specific directories for `org.davep.guides`:

- **Linux:** `$XDG_CONFIG_HOME/guides` and `$XDG_DATA_HOME/guides` (defaults under `~/.config` and `~/.local/share`)
- **macOS:** `~/Library/Application Support/org.davep.guides`
- **Windows:** `%APPDATA%\davep\guides\config` and `%APPDATA%\davep\guides\data`

## License

Licensed under the GNU General Public License v3.0 or later. See [LICENSE](LICENSE) for details.

The bundled DejaVu Sans Mono fonts in `assets/fonts/` are distributed under their own license; see [assets/fonts/LICENSE-DejaVu.txt](assets/fonts/LICENSE-DejaVu.txt).

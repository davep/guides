# Guides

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

## Building and Running

Requires a Rust toolchain supporting Edition 2024 (Rust 1.95 or later).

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

## Platform Packaging

- **macOS:** Run `./packaging/macos/bundle.sh` to build and assemble `target/bundle/Guides.app` with `Info.plist` and `Guides.icns`.
- **Linux:** Run `./packaging/linux/install-desktop.sh` to install `org.davep.guides.desktop` and the hicolor icon sizes into `~/.local/share` (pass a target share directory such as `/usr/local/share` for a system install).
- **Windows:** `build.rs` automatically embeds `assets/icons/guides.ico` into `guides.exe` when building on Windows.

If you replace `assets/icons/icon-1024.png`, run `./scripts/generate-icons.sh` (requires ImageMagick and Python 3) to regenerate the derived PNG, `.ico`, `.icns`, and hicolor icon files.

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

[//]: # (README.md ends here)

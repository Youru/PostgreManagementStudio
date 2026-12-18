# PostgreManagementStudio

A desktop client for PostgreSQL, for Windows and Linux, built with Tauri 2 (Rust) and Vue 3.
Its interface is in French.

## Features

- **Connections**: saved connection profiles; passwords are kept in the system keyring
  (Windows Credential Manager, GNOME Keyring or KWallet), never in plain files. SSL modes.
- **Every database of a server**: one connection can browse all the databases its user may open.
- **Structure tree**: schemas, tables, views and columns, with keys, filtered as you type.
- **SQL editor** (Monaco) with autocompletion that knows the tables, columns and aliases of
  the database, and points at the error the server reports.
- **Query tabs**, each with its own PostgreSQL session; long queries can be cancelled.
- **Results grid** that stays fast with thousands of rows.
- **Editable tables**: open a table, filter and sort it on the server, edit cells, add and
  delete rows, then save every change in one transaction (tables with a primary key).
- **History** of the queries run, per connection, searchable.
- **Export** of tables and query results to CSV, JSON or SQL `INSERT` statements.
- **Import** of CSV or JSON rows into a table, and SQL scripts.

## Download

Installers are attached to each [release](https://github.com/Youru/PostgreManagementStudio/releases):

| System | File |
| --- | --- |
| Windows 10 and 11 | `PostgreManagementStudio_<version>_x64-setup.exe` (installer) |
| Windows, without installing | `PostgreManagementStudio_<version>_x64-portable.zip`: unzip and run `PostgreManagementStudio.exe` |
| Debian, Ubuntu | `.deb` package |
| Other Linux distributions | `.AppImage`: make it executable, then run it |

Windows needs WebView2, included in Windows 10 and 11. On Linux, saving passwords needs a
running keyring (GNOME Keyring or KWallet).

### Uninstalling

- Windows installer: *Settings › Apps › PostgreManagementStudio › Uninstall*.
- Portable version and AppImage: delete the file.
- Debian package: `sudo apt remove postgre-management-studio`.

The saved connections and history stay in the application data folder
(`%APPDATA%\dev.postgreviewer.app` on Windows, `~/.config/dev.postgreviewer.app` and
`~/.local/share/dev.postgreviewer.app` on Linux); delete it to remove them too. Saved
passwords are removed from the keyring when their connection is deleted in the application.

## Building from source

Requirements: Git, Node.js 22, Rust (through [rustup](https://rustup.rs)) and, on Windows,
Visual Studio Build Tools with *Desktop development with C++*. On Debian or Ubuntu:

```bash
sudo apt install build-essential curl libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev libdbus-1-dev pkg-config
```

Then:

```bash
npm ci
npm run tauri build   # installers in target/release/bundle
npm run tauri dev     # development, with hot reload
```

Checks, also run by the CI on each push (the Rust tests need Docker, to start PostgreSQL):

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace
npm run typecheck
npm test
```

Releases are built by GitHub Actions (`.github/workflows/release.yml`) from a `v*` tag
matching the version in `src-tauri/tauri.conf.json`.

## Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by
[SignPath Foundation](https://signpath.org).

Signing is being set up: the current releases are not signed yet.

- Only binaries built by GitHub Actions from the source code of this repository are signed.
- Every release is approved by hand before it is signed.

Team roles:

- Committers and reviewers: [Youru](https://github.com/Youru)
- Approvers: [Youru](https://github.com/Youru)

## Privacy

This program will not transfer any information to other networked systems unless
specifically requested by the user or the person installing or operating it.

It connects only to the PostgreSQL servers the user configures. Connection settings, query
history and saved passwords stay on the user's computer.

## License

[MIT](LICENSE)

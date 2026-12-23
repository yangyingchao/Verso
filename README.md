# Verso Redesign

An independent interface redesign of [Verso](https://github.com/ShaderCompilation/Verso),
the Rust e-reader for jailbroken Kindles. This fork started from Verso 0.4.0
(`141e247a`). The original project provides the reading engine integration,
device support and the foundation of the application.

**Development preview.** The desktop simulator is the easiest way to try the
changes. Physical testing on the Paperwhite 5 is ongoing. Upstream downloads,
device compatibility claims and installation instructions apply to
[original Verso](https://verso-reader.app/).

## What to try

- **Home and Library.** Browse books by folder, inspect series and reading
  progress, then try **Settings → Library & Home → Library grid**. Compare
  larger covers with a denser shelf in both orientations.
- **Reading.** Open the reader menu, move between chapters and jump back.
  Compare fonts with the same sample text. In Page layout, try the margin
  guides in portrait and landscape.
- **Top Drawer and Settings.** Change orientation, try a nested setting and
  compare Back with Close. Available controls depend on the device.

## Run the desktop simulator

Use a Rust toolchain supporting edition 2024 and a native C/C++ toolchain.
From the checkout root, fetch the required submodules and build the app.

```sh
git submodule update --init --depth 1
git -C third_party/FBInk submodule update --init --depth 1 font8x8 i2c-tools
git -C third_party/mupdf submodule update --init --depth 1 thirdparty/jbig2dec thirdparty/openjpeg
cargo build --locked -p verso
```

To start with disposable data and one sample book on macOS or Linux, run

```sh
demo="$(mktemp -d)"
demo="$(cd "$demo" && pwd -P)"
mkdir "$demo/books"
cp crates/verso/tests/fixtures/reader.epub "$demo/books/"
VERSO_DATA="$demo/data" VERSO_BOOKS="$demo/books" target/debug/verso --device pw5
```

For a headless run, append `--screenshot "$demo/start.png" --settle` to the
last command. The `VERSO_BOOKS` override fixes the list of folders for this
run. Omit it when testing the folder picker. See [Contributing](CONTRIBUTING.md)
for device presets, fixture checks and build requirements.

## Where the files go

Redesign keeps its own settings, positions and annotations under
`/mnt/us/verso-redesign/data/` on Kindle. The default Kindle Library uses
`/mnt/us/documents` until you choose folders. Existing selections are preserved.

**Library actions change real files.** Selecting `documents` also includes
books under `documents/epub`. A move or deletion there affects every reader
using those files. For an isolated trial, select only a folder containing
copies. Removing a watched folder in Settings leaves its contents on disk.

File Transfer can upload to writable Library folders. Use **Books** to
delete indexed books. **Files** protects managed books and their associated
records. Close other readers before changing shared books. Keep backups of
books and reading data.

## Device status and feedback

Network updates are disabled and progress sync starts off. The Kindle launcher
checks the exact executable before starting it. A local build needs separate
review and admission. This branch has no automated installation path.

For a reproducible report, include the commit, device or simulator preset,
orientation, steps, expected result and actual result. Review screenshots and
[diagnostics](docs/diagnostics.md) for personal information before sharing.
Keep raw logs, device identifiers, private keys and library data private.

## For reviewers

| Area | Start here |
| --- | --- |
| Shared controls and screen composition | [UI](crates/verso/src/ui) and [screens](crates/verso/src/screens) |
| Book discovery and changes to files | [Library](crates/verso/src/library) and [File Transfer](crates/verso/src/transfer) |
| State and device boundaries | [Storage](crates/verso/src/store), [fork identity](crates/verso-update/src/identity.rs) and [launcher](dist/launcher) |
| Architecture and hardware | [Architecture](docs/architecture.md) and [Kindle notes](docs/kindle-notes.md) |

## License

Verso is licensed under the **GNU Affero General Public License v3.0 or later**
(`AGPL-3.0-or-later`). See [LICENSE](LICENSE).

Third-party libraries, fonts, icons and word-form datasets keep their own
licenses; see [NOTICE.md](NOTICE.md).

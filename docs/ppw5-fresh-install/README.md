# PPW5 — fresh Redesign build and USB installation

**Completed at the owner's explicit request.** New ARM executable built, exact
identity admitted in the trusted bootstrap, fresh offline payload verified and
installed on the mounted Kindle, then safely ejected. No push/public release, SSH access or app launch.
The next manual launch starts Onboarding with clean Redesign state.

## Installed identity

- Application source: `a6d088381eb83cfaea21a1ea948a9e4b7b40cf59`.
- Bootstrap/admission source: `2c9ccf25294f5178b118db4a0e6396c4184c3959`. This adds only
  the new literal executable hash; all prior reviewed identities and pin/copy/hash,
  fd9/namespace locking and recovery behavior remain.
- ARM release SHA256: `b7ebc214d936de8f3092bb82bf681bad302435ca749ee9dc263810b5ef13b48f` (26,114,484 bytes).
- Assembled Kindle launcher SHA256: `dda9175e69e27043f4cfb357442b5e73a4ef559d08f3463ec9301fdaee10f8ae`.
- Offline ZIP: `/Users/thienel/Documents/Kindle Builds/ppw5-a6d08838/Verso-Redesign-PPW5-fresh-a6d08838.zip`.
- ZIP SHA256: `3eacc33076109c096816937c48438a802a280a644b1d59c393f66b747bb938cd`.

The obsolete admitted application/payload was not reused as the new app. All 98
previously installed component files were independently checked against their
installed component identities before staging. Unchanged helpers/resources/entry
assets are reused from that verified snapshot; app, launcher, scriptlet and
installed component hashes are new. The payload has 98 owned component files plus
its fresh local `dev=true` installed manifest, with no old runtime data.

## Scoped Web Books correction

The final-host blocker is fixed for configured writable folders under Kindle
`documents`, including `documents/epub-redesign`. A Books-only predicate now admits
canonical document paths while rejecting stock/fork app names, system, hidden,
sidecar, traversal, alias and symlink paths. Library enrollment, actual directory
write/search permissions, source identity, BookWrite and active namespace checks
remain mandatory at their original boundaries. Global `writable`, Files and native
management policy remain unchanged. Shared document Delete preserves other readers'
sidecars, and Books upload does not sweep unrelated shared partial files.

Changed code: `crates/verso-update/src/identity.rs`,
`crates/verso/src/platform/storage/admission.rs`, `crates/verso/src/library/files.rs`
and `crates/verso/src/transfer/books.rs`. No Reader engine, persistent format,
B1–B4 visual layout or actual margin/default changes.

## Cover

![New reproducible Kindle Library cover](redesign-cover.png)

The existing Literata generator adds a clear **Redesign** subtitle below Verso.
`--redesign` is opt-in, preserving the original generator output otherwise. The
Kindle scriptlet's embedded icon and only Redesign's derived
`documents/Verso Redesign.sh.sdr/icon.png` were updated. The old cache is backed up.
Kobo and original Verso assets on the device are untouched.

## Checks

- **27 focused tests pass:** 5 identity/policy tests, 22 Books HTTP/permissions,
  namespace/source-authority and ownership tests. Real disposable upload/delete,
  configured documents/Added roots, permission refusal, collision/uncertainty,
  shared input protection and D7 guards retain their behavior.
- Strict desktop Clippy/typecheck for `verso` and `verso-update` all targets,
  desktop build, formatting, Python syntax and shell syntax pass.
- ARM Cortex-A9 static musl release build passes; **9 inherited ARM warnings**
  remain. ELF32/ARM hard-float/static/unwind/CPU-attribute guard passes.
- **6 exact pin tests pass**, including changed-byte, symlink, nonexecutable,
  unbound executable and wrong-device refusals. No ARM binary executed on host.
- 166 canonical IDs, 292 immutable feedback records and NETWORK_UPDATES=false
  remain; catalog/ledger hashes and owner files are preserved.

The original cross-build attempt lacked cargo-zigbuild in PATH. The recovered
existing I1 tool environment was reused without install/upgrade. An interrupted
prior linking attempt had no successful completion and was not used. Only the
final completed build from clean application source a6d08838 supplies this payload.
No broad historical suite or screenshot catalog was produced.

## Fresh installation and permissions

Target volume UUID: `97AC1FA0-7556-3F30-B461-C7DC14A034A6`, mounted via USB as FAT/msdos.
A complete Redesign app/data backup plus its KUAL/scriptlet/cover cache exists at:
`/Users/thienel/Documents/Kindle Backups/ppw5-redesign-20261221-231101`.

Before replacing anything, staged clean payload bytes, exact volume identity and
79 preservation hashes were checked. The new app was copied beside the old one,
verified, then swapped; scriptlet staging/rename stayed within documents, and the
installed manifest was published last. Only after the new hashes and all 79
preservation hashes matched was the redundant device-side old copy removed.

Redesign settings, BookState, stats, annotations, navigation, derived cache, update
state and sleep state are fresh. Device `verso-redesign/data` contains **only cre**
resources. `documents/epub`, `documents/epub-redesign`, their books/sidecars, original
Verso and KOReader were preserved. No startup/history state was seeded and the app
was not launched after installation.

Package modes are executable 0755 / files 0644 / directories 0755. All required
executables/scripts have verified read+execute access, and the data directory has
verified read/write/search access. FAT exposes synthetic mounted modes (700 on
this Mac), so numeric `stat` modes there are not a Linux chmod receipt. Actual
post-USB launch and physical e-ink behavior remain manual checks, not claimed here.

[Installation receipt](evidence/installation.json) ·
[ARM/launcher identity](evidence/arm-identity.json) ·
[Offline package manifest](evidence/package.json) ·
[Focused tests](evidence/focused.log) · [Identity tests](evidence/identity.log) ·
[Pin cases](evidence/pin.json) · [Build](evidence/arm-build.log) ·
[Executed installer](evidence/installer-executed.py) · [Commands](commands.txt).

Owned temporary staging files and reproducible debug caches are cleaned only after
archiving; final ARM/desktop/test executables, offline ZIP and old-data backup are
retained. See [cleanup receipt](evidence/storage-cleanup.json).

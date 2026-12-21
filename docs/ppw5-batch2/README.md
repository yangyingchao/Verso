# PPW5 Refinement — Batch 2

> Historical Batch 2 checkpoint. The [owner correction](correction/README.md) supersedes its arrow allocation, upward footer placement and label alignment; other improvements and evidence remain.

**Host implementation complete; owner review and physical PPW5 verification pending.**
Baseline: native `c657a80def1b240205619fc885fbb40b56ab4a7f`. Batch 1 host behavior and B1.1 diagnostics remain accepted. Startup performance remains unverified; this work makes no startup improvement claim.

![Before and after, portrait and landscape](comparison.png)

The sheet compares actual native simulator frames, with matching disposable fixtures at 1236 × 1648 and 1648 × 1236. Originals and machine-readable states are in [evidence](evidence/). These are new **host** renders, not new physical PPW5 measurements. Original owner evidence remains in `Archive.zip` (IMG_2591–IMG_2618); the review specifically inspected the selection and picker hosts visible in IMG_2599–IMG_2617. No original photo was replaced.

## Shared causes and corrections

| Cause | Correction and affected hosts |
| --- | --- |
| Compact and Rail explicitly omitted their previous/next targets. Some full-width lists selected that presentation despite having room. | Universal Pagination now supplies arrows in both variants. The rail stacks Previous / counter / Next in 46 × 132 logical px. Portrait Home/Library reserves a 136 px footer allocation and moves the existing 70 px tabs left, keeping them independent of numeric width. Notes and Library & Home reserve complete arrow allocations. Settings, folder browser, Contents, Statistics, Downloads and action-sheet Standard hosts retain their existing arrows and boundary owner. |
| Final Settings action groups were pushed to the bottom regardless of content; some collection footers stayed at the screen bottom after a short page. | Final editorial actions follow their guidance. Shared Settings pagination, Interface Font, Library & Home and adaptive book/folder action sheets place footers next to complete content, preserving capacity and full targets. |
| Settings picker selection used pale fill; Interface Font and Reader bar-content selection used a pale row and/or leading mark. | A shared selection-polarity helper supplies black / white for enabled selected rows and a distinct disabled foreground. Settings pickers, Interface Font, Reader bar content and dropdowns adopt it. Existing segmented controls and selector lists already had dominant black selection and retain that behavior. |
| Settings selection removed the picker then returned its page action **before requesting redraw**. | The host now requests redraw before invoking the selected-value action. The gesture detector already emits Tap on lift: no timer or global input policy needed changing. Sheet and menu ownership continue to consume the complete outside contact. |
| Settings picker height included every option, and failed fit left old shell geometry with overflowing rows. Floating reference menus overwrote their safe opening geometry. Generic long menus compressed row heights. | Settings pickers bound complete 44 px rows (80 px image previews), paging with the existing shared Pager. Floating dropdowns reanchor/reflow within the body above the 44 px footer; generic menus add columns rather than compressing targets. Selection/cancel and explicit Apply/Save owners remain unchanged. |
| The shared folder SVG used a 1-unit stroke while the related icon system uses 2. | Change only that SVG's stroke width to 2; retain its approved path and bounds. All existing folder-icon hosts inherit the correction. |

Arrows use the existing approved 36 × 44 logical px targets and canonical pagination glyphs. The numeric counter keeps its existing minimum width, intrinsic measurement and exact-number wrapping. Known/unknown boundaries and disabled behavior continue through Collection; no synthetic page counts or second pagination implementation were added. Legacy Pager callers keep their incumbent navigation semantics.

The **empty-folder shelf** in landscape now shows three folders per page instead of five, reserving the remaining three full rows for its narrow arrow rail. This is a deliberate pagination allocation change, not discovery behavior. Portrait still shows three. Main book-page capacity, membership, sorting, discovery and grouping are unchanged: the comparison fixture remains **8 books/page, 5 pages in both orientations**, before and after. Existing Home carousel capacity checks also pass unchanged.

## Changed paths

- `ui/widgets/pager/universal.rs`, `popup_menu.rs`, `popup_menu/book.rs`, `ui/theme.rs`: shared pagination, positioning, polarity and compact footers.
- `screens/settings/{shell,screen,pagination,layout,interface,library_management}.rs`: picker sizing/ownership/redraw, selected appearance and measured content flow.
- `screens/books/{browsing,home,library_search,screen}.rs`: reserve shared arrow targets in existing docks/search; expose geometry in desktop capture state.
- `screens/reader/page_layout.rs`, `screens/reader/annotations/{composition,tests}.rs`: selected row appearance and existing Notes footer allocation.
- `assets/icons/folder.svg`, focused tests in the above owners and `screens/books/tests/home.rs`.
- [Focused simulator runner](../../scripts/verify-ppw5-batch2.py) and this review evidence.

Rust paths above are relative to `crates/verso/src/`. No launcher, admission, executable preparation, BookState, persistence, native input detector, Settings information architecture or device installation code changed. Design Explorer, 166 canonical IDs and 292 feedback records were not modified. `NETWORK_UPDATES=false` remains in `verso-update/src/identity.rs`. The owner's pre-existing `.gitnexusignore` stays outside this commit; existing design-repository owner work and Batch 1/B1.1 reports remain untouched.

## Verification

- **93 focused native tests passed; 0 failed, 0 ignored.** [Final output](evidence/focused-final.log).
- New regressions cover selection -> immediate redraw/close; Down -> intervening redraw -> outside Tap without underlying toggle activation; the next independent tap; opening Text shaping followed by a later tick without stale dismissal; a 20-option paginated picker in both orientations; floating dropdown edges/footer; and 24-option menus retaining target height.
- Existing focused checks cover Collection boundaries, exact numeric labels, disabled/unknown states, sheet contact ownership, segmented/selector states, Settings layout, Notes layout and explicit Save, folder browser, Home/Library fit, carousel capacity, pane isolation and search geometry.
- **21 baseline + 21 final simulator journeys**, plus **12 final arrow/dismissal journeys**, pass. The latter check previous-disabled, next, next-previous, next-disabled at the last page, independent empty-shelf navigation and outside dismissal over another Library control, in both orientations.
- Actual rendered frames were inspected at full resolution and in the comparison sheet. Native snapshots show 124 × 151 px arrow targets on PPW5, corresponding to 36 × 44 logical px. The landscape six-option browse menu ends at the footer boundary with all rows inside its panel.
- `cargo clippy --locked -p verso --all-targets -- -D warnings`: pass, including Rust type checking. [Output](evidence/clippy-final.log).
- `cargo build --locked -p verso`: pass. [Output](evidence/build-final.log).
- `cargo fmt --all --check` and `git diff --check`: pass.
- No full workspace suite or Kindle build/deployment was run.

The exact test filters are recorded in [commands](evidence/commands.txt). Rebuild the baseline checkpoint separately and pass its binary to `--phase before --binary …`; run `--phase after` with the candidate, then `--phase after --arrows-only`. All scenarios use disposable data/storage roots, never the owner's books or application state.

The baseline was rebuilt from exact `c657a80d` source, with candidate edits restored afterwards. Receipt JSONs record each binary SHA-256 and all capture states. The candidate was built from the final production source before the local commit, so its version stamp names the parent checkpoint; it is not an admitted Kindle payload. No trusted launcher bytes or sealed Kindle payload were changed or silently reused for this build.

## Remaining physical checks

On the actual PPW5, verify perceived dismissal latency and fast sequential taps with real input, full outside-contact consumption over toggles/book tiles, long-choice reachability, landscape/portrait fit and native touch comfort. Check black selected rows and disabled arrows through real partial refreshes for contrast/ghosting. Host evidence does not establish e-ink or firmware timing. B1/B1.1 physical checks and the separate startup measurement remain pending.

No automatic installation, packaging, release, push or PR. No Batch 3 work. Stop for owner review.

## Requested storage cleanup

Removed stale native codegen object entries, the reproducible incremental compiler cache and this session's temporary photo/capture/source-backup files after retaining review evidence. Free space rose from approximately 5.4 GiB at the initial check to approximately 41.6 GiB after cleanup. Source, owner edits, original photos/archive, books, settings, sealed payloads and final debug/test executables were preserved. [Cleanup receipt](evidence/storage-cleanup.json).

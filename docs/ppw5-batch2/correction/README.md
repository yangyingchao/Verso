# Batch 2 owner correction — pagination, layout and alignment

Host correction complete; **pending owner review**. Base: native `54d349b11726a19eba1cd76a6b8fd27a63a58cdb`. This record supersedes only the previous Batch 2 arrow allocation, upward footer placement and label alignment decisions. Historical evidence is retained.

![Corrected portrait and landscape hosts](review.png)

## Corrected behavior

- Restore the approved passive Compact/Rail dock presentations and the pre-Batch-2 Home/Library dock, tab and search-footer allocations. Home, main Library and Empty Folder have **no collapsed previous/next arrows**, with pagination at the bottom of their existing host allocation. The portrait Empty Folder shelf retains its own subsection footer; it does not share the main Library footer.
- Restore **five Empty Folders per landscape page**, three in portrait. Main book capacity/membership/counts are unchanged. Existing swipes, exact numeric labels, counter expansion and its incumbent controls remain unchanged.
- Standard folder-browser and Settings pagination keeps arrows. Notes explicitly retains its existing Batch 2 arrow presentation; restoring passive defaults does not globally remove arrows from other hosts.
- Remove the upward-placement helper/calls. Settings pagination and Library & Home stay at the viewport bottom; paginated action sheets keep their footer at the panel bottom. Redistribute spare body height across complete rows/list spacing. Settings diagrams, notes and explicit action buttons retain their intrinsic sizes; headings and action hierarchy are retained. Page capacity is measured from the same minima before distribution.
- Restore **12 logical px left padding** inside Interface font rows, including the selected row, explanation and More fonts/Get fonts. Existing shared selector lists and dropdown rows already retain their own insets and are unchanged.
- Restore **centered text-only Settings option labels**, including Page numbers and Text shaping. Black selected fill/white text remains; structured image-preview composition is unchanged.

Immediate selection close/redraw, complete outside-contact ownership, no stale close of a newer picker, dropdown bounds/target fixes and the 2-unit folder-icon stroke are retained. Input detection, persistence, discovery, Settings information architecture and launcher owners are unchanged. No new pagination system or generalized layout framework.

## Exact changed paths

[Complete commit-path manifest](changed-paths.txt), including tests and evidence. Production changes:

```text
crates/verso/src/screens/books/browsing.rs
crates/verso/src/screens/books/home.rs
crates/verso/src/screens/books/library_search.rs
crates/verso/src/screens/reader/annotations/view.rs
crates/verso/src/screens/settings/interface.rs
crates/verso/src/screens/settings/layout.rs
crates/verso/src/screens/settings/library_management.rs
crates/verso/src/screens/settings/pagination.rs
crates/verso/src/screens/settings/screen.rs
crates/verso/src/screens/settings/shell.rs
crates/verso/src/ui/widgets/pager/universal.rs
crates/verso/src/ui/widgets/popup_menu/book.rs
```

The existing focused runner `scripts/verify-ppw5-batch2.py` now uses `--pagination-only` and verifies passive docks/swipes alongside Settings arrows. Earlier `--arrows-only` commands are historical to `54d349b1`.

## Focused verification

- **50 component/affected-host tests pass, 0 fail, 0 ignored**: [final log](evidence/final.log). Includes Home with three actual carousel pages in both orientations; Home/Library/Empty Folder passive dock geometry; landscape capacity 5; Settings bottom arrows and distributed last-page rows; black selected-font padding/white text pixels; centered picker text pixels, minimum targets and all 20 options across pages; immediate close, outside-tap ownership and no stale dismissal; folder-browser arrows; dropdown fit and preserved Notes presentation.
- **1 additional explicit-Save regression passes**: [log](evidence/save-test.log). Total **51 native tests**, no workspace sweep.
- **21 representative native simulator journeys + 12 pagination/last-page journeys pass**: [receipts](evidence/receipts.json), [pagination receipts](evidence/pagination-receipts.json). Both orientations cover no Library arrows/bottom dock, 5/3 empty-shelf capacity, swipe boundaries and pane isolation, menu outside dismissal, selected-option close, and Settings arrows reaching the last page at the bottom. Eight representative raw native PNGs accompany the review sheet; full-size Font and Settings frames were visually inspected.
- Strict Rust typecheck/Clippy: `cargo clippy --locked -p verso --all-targets -- -D warnings` — [pass](evidence/clippy.log).
- `cargo build --locked -p verso` — [pass](evidence/build.log).
- `cargo fmt --all --check` and `git diff --check` — pass.

[Exact verification commands](evidence/commands.txt). Captures use disposable state and storage only. [Source identity](evidence/source-identity.json) records the final Rust/runner hashes and parent checkpoint; the simulator binary was built before committing, so its version stamp names that parent. It is not a reviewed/admitted Kindle payload.

166 canonical IDs, 292 immutable feedback records, NETWORK_UPDATES=false, owner work and the other Batch 2 fixes are preserved. No automatic installation, packaging, push, PR or release. No Batch 3. Physical PPW5/touch/e-ink and the separate startup measurements remain pending. Stop for owner review.

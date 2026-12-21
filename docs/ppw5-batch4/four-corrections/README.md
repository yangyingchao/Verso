# B4 — four owner corrections

**Implemented on host; pending owner review.** Baseline native
`83ba5ef23a524507325cc10e2cb0caa9f42fdeee`. The owner rejected four visual
interpretations in that checkpoint and retained the other B4 work. This follow-up
does not accept B4 or start final integration.

## Corrections

| Requirement | Implemented behavior |
| --- | --- |
| Library popup | Restore the unobtrusive ellipsis trigger. Draw a black 1.5 px outer boundary after all rows of the open Library quick-action popup. Only the existing Library icon presentation opts in; other menus retain their appearance. Padding, positioning, icons, 44 px rows and dismissal owners are unchanged. |
| Landscape Drawer | Restore the full-height right panel: logical x192, width288, height360. Three equal choice regions fill the available region with uniform 8 px gaps. Uniformly scale the existing Aa illustrations to each region. Existing sensor policy space is reserved; no-sensor choices use the full remaining body. Portrait child pixels are identical before/after. Existing three relative rotation actions remain unchanged. |
| Static margin guide | Replace numeric page/text scaling with a fixed location illustration. Restore horizontal opposing Side arrows, with matching vertical Top/Bottom markers. All three are visible; selection strengthens the corresponding marker. Numeric margin changes never move the illustrated page, text, bars or markers. Actual Reader geometry, values and saving are untouched. The small portrait guide uses its original 116×92 allocation; it is intentionally a location guide rather than a millimeter ruler. |
| Settings Orientation | Keep four absolute actions and two equal columns/rows. Every frame uses the actual current viewport shape; only its reading content changes by `(target − shown) mod 4`. The shown direction comes from Store's actual orientation, including flipped/sensor directions. Fill the usable page with equal cells, bounded 8 px insets/gaps, large proportionate illustrations and upright labels. Black selection contrast is retained. |

Settings expansion is scoped to the existing Orientation custom row. Its guidance,
sensor controls and bottom pagination remain reserved. Existing pagination may put
sensor policies on the next page in landscape, preserving usable art and targets.
Other Settings retain B3 content-driven spacing. Absolute selection and Auto-rotate
adapters are unchanged, including locking the currently shown orientation.

The margin guide retains current bar/progress visibility and truthful bar labels
in fixed slots. Real Reader page counts may change with real numeric margins;
that text is not a fabricated constant. The reading-line illustration stays static.
Embedded/child layout previews and Onboarding retain their existing drawing path.

![Library and Drawer before/after](menu-drawer-comparison.png)
![Static margin guide before/after](margin-guide-comparison.png)
![Viewport-relative Settings art before/after](settings-art-comparison.png)

## Focused verification

- **71 native tests passed**, zero failures/ignored. Coverage includes popup scope and geometry, Library actions, retained Home/Transfer behavior, static guide pixel equality and marker separation, twelve Drawer mappings, complete/equal landscape choice regions with/without sensor, sixteen Settings art mappings and 32 existing absolute-action/policy cases, retained B2/B3 selection/pagination/insets and folder-browser arrows.
- Strict package/all-targets Clippy (`-D warnings`, including Rust type checking), desktop debug build, formatting, Python syntax and diff checks passed. No broad workspace suite or Kindle build.
- **20 before + 20 after native journeys**, isolated disposable data, full native 1236×1648 portrait / 1648×1236 landscape at 300 dpi. Settings also captured both upside-down directions. Frozen binaries remained identical during each capture phase; baseline hash matches the preceding source-identity receipt. Saved settings match between phases for every case.
- Inspected actual full-resolution native frames and all three comparison sheets: trigger/popup boundary, large evenly placed landscape previews, all four Settings art directions/labels, and top/bottom/side/combined guides. No marker overlaps reading lines, bar labels or progress. Complete 44 px targets and fixed footer rules remain covered by focused tests.
- Pixel comparison confirms page/text/marker/bar/progress rectangles stay equal across all five numeric cases in each orientation, and reading-line pixels are identical. A native unit test additionally proves the entire guide is pixel-identical across values when supplied identical BarData. Portrait Drawer child pixels are unchanged.

[Full-resolution frame index](frames.md) · [Exact commands](commands.txt) ·
[Focused test log](evidence/focused.log) · [Clippy](evidence/clippy.log) ·
[Build](evidence/build.log) · [Pixel/geometry checks](evidence/visual-checks.json) ·
[Source, binary and exact changed-path manifest](evidence/source-identity.json).

Headless `--size` denotes the physical portrait panel. Both capture phases use
1236×1648 and let native saved/shown orientation turn the canvas; forcing a
landscape panel and also selecting landscape would double-turn the test. The
initial incorrectly sized harness attempt was rejected and is not retained as
evidence. All retained before/after frames use the corrected identical harness.
Screenshots are native grayscale PNGs; sheets only arrange and downsample them.
These are host results, not physical PPW5 or e-ink evidence.

## Changed paths

- `crates/verso/src/screens/books/browsing.rs`
- `crates/verso/src/screens/books/screen.rs`
- `crates/verso/src/screens/books/tests/batch4.rs`
- `crates/verso/src/screens/reader/page_layout.rs`
- `crates/verso/src/screens/reader/page_layout/preview.rs`
- `crates/verso/src/screens/reader/page_layout/tests.rs`
- `crates/verso/src/screens/reader/screen.rs`
- `crates/verso/src/screens/settings/display.rs`
- `crates/verso/src/screens/settings/layout.rs`
- `crates/verso/src/screens/top_drawer/draw.rs`
- `crates/verso/src/screens/top_drawer/layout.rs`
- `crates/verso/src/screens/top_drawer/tests/placing.rs`
- `crates/verso/src/screens/top_drawer/tests/tiles.rs`
- `crates/verso/src/ui/widgets/popup_menu.rs`
- `scripts/compare-ppw5-b4-four.py`
- `scripts/verify-ppw5-b4-four.py`

Documentation changes are this report/evidence subtree and status links in
`docs/ppw5-batch4/README.md` and `docs/ppw5-batch4/final-visual/README.md`.
The source-identity manifest enumerates every committed path.

## Preservation and remaining review

166 canonical IDs, 292 immutable feedback records and NETWORK_UPDATES=false are
verified in [preservation.json](evidence/preservation.json). Design catalog and
ledger hashes are unchanged; owner files and `.gitnexusignore` are preserved.
Home recommendation/empty-state implementation, Transfer confirmation/lifecycle,
Reader margin model/persistence, launcher/startup, and the existing interaction
owners remain unchanged from the baseline. Historical B4 evidence is retained.

[Storage cleanup receipt](evidence/storage-cleanup.json) records removal of only
this run's disposable data/frozen copies and reproducible debug cache/object files
after evidence archival. The desktop and focused-test binaries are retained and
hash-checked. Owner books, settings, archive and sealed payloads are untouched.

Physical PPW5 verification and historical startup measurement remain pending.
No Kindle package/admission/install, final integration, push, PR, release or
deployment. **Stop for owner review.**

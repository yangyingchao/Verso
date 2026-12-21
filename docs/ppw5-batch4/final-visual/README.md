# B4 — final visual correction

> **Historical checkpoint:** the owner rejected the popup/trigger border, compact landscape Orientation panel, proportional margin illustration and target-shaped Settings art at `83ba5ef23a524507325cc10e2cb0caa9f42fdeee`. The [current four-correction follow-up](../four-corrections/README.md) supersedes those interpretations prospectively and remains pending owner review. Other B4 changes are retained; this receipt is unchanged below.

**Pending owner review.** The owner retains B4's functional implementation at
`716d874d231dfe84b6e94d2b5c7ef48316f2aee2` but did not accept these six visual
requirements. This is a narrow follow-up; it does not accept B4 or authorize
final integration. Earlier receipts remain historical.

![Home, Library, Transfer and Drawer before/after](chrome-comparison.png)

| Requirement | Correction |
| --- | --- |
| Home first use | Replace the fixed high placement with one 80 px intrinsic message/button group, centered in the usable body. The body excludes the 45 px header, portrait bottom dock and landscape right dock. The message slot is 24 px, related gap 12 px, button target 44 px. Other Home states and recommendation selection are unchanged. |
| Library menu trigger | Add a black 1.5 px outline around the existing optically centered ellipsis, inset within its unchanged 44 px target. Only the Library's existing trigger drawing opts in, including its Search host; shared IconButton and unrelated icons are unchanged. |
| Transfer confirmation | Replace the Transfer-only fixed 62 mm height with measured message height, existing title row, 8 px top padding, 12 px message/action gap, two complete 44 px targets and 16 px bottom padding. Measure the actual host font before presenting the panel. A stable measured layout preserves the incumbent Sheet/contact state across redraws. Cancel/outside/close and explicit Start transfer retain their original owners. |
| Margins | Keep the existing effective `PageLayout::geometry` projection, including bar/progress reservations. Fit the small portrait margin diagram to the physical page ratio inside its unchanged allocation, instead of stretching a portrait page into a landscape rectangle. Supply independent Top-only, Bottom-only, Side-only and combined native frames. Reader calculations, defaults, persistence and actual layout are unchanged. |
| Top Drawer | Clock, battery outline/fill/terminal/charging mark and percentage use the strongest black foreground. Unknown battery data remains absent, not a fabricated zero; empty and charging readings remain distinct. Landscape Orientation is now three 65 px rows, each containing the existing 76×57 preview; portrait retains 72×96 previews in one row. The right-anchored child fits its content (261 px without sensor policies / 343 px with them) and has a bounded gap before the existing Auto-rotate policies. No policy/mapping changes. |
| Settings Orientation | Retain two columns/two rows and the four absolute targets. Add page illustrations through the extracted existing Aa raster drawing: portrait/landscape page shape follows the target; upside-down content is reversed. Concise labels stay upright and selected buttons retain black fill with white art/text. Rows are bounded at 96 px portrait / 84 px landscape, including complete labels, and stay above the fixed footer. No duplicate controls or selection adapter. |

The common preview function is drawing only. Drawer still composes relative
quarter-turn content inside stationary viewport-shaped outlines. Settings shows
the four absolute page shapes/directions. Existing native adapters continue to
own selection, locking the current orientation and Auto-rotate policy.

![Independent effective margin values, before/after](margins-comparison.png)

The default is Top 2 / Bottom 2 / Sides 3 mm. The four review configurations are
12/2/3, 2/12/3, 2/2/15 and 12/7/15 mm. Each scope is actually selected in the
native editor, not pasted into a screenshot. The bottom bar and progress strip
remain enabled in every case, so their extra reserved space is visible rather
than mistaken for a margin-calculation change. Values come from disposable
saved settings; passive preview visits preserve those settings.

Bar/progress bands are painted above dimension annotations so the Bottom
indicator cannot run through the page-count label. A pixel regression verifies
those bands are identical with and without the selected margin annotation.

![Four absolute Settings targets, before/after](settings-comparison.png)

## Focused verification

- **63 focused native tests pass, 0 failures, 0 ignored.** Includes the twelve relative Drawer mappings, all 32 Settings origin/target taps across both viewport orientations, manual lock/Auto-rotate Off semantics, illustration pixels, complete labels, fixed footer bounds, known/unknown/empty/charging/full battery rendering, Home group centering, ellipsis border/optical alignment, actual Inter/Literata Transfer fit and contact ownership through redraw. Existing B2/B3 pagination, selected contrast, dismissal, list insets, dropdown, spacing, explicit-save and B4 functional guards remain green. [Focused log](evidence/focused.log).
- **22 before + 22 after full-resolution native host journeys**, explicit PW5 preset at **1236×1648 / 1648×1236, 300 dpi**. Eleven cases per orientation cover every requested host plus the default margin reference. The runner verifies the active margin scope/values, Settings 2×2, passive settings preservation, Home group center, complete action targets and vertical Drawer rows. [Original native frames](frames.md), [before receipts](evidence/before/receipts.json), [after receipts](evidence/after/receipts.json).
- Actual native results were visually inspected, including complete upside-down Settings labels, selected illustration contrast, portrait message/button grouping, compact Transfer gap, the outlined ellipsis, black battery percentage, vertical landscape direction choices and all four independent margin configurations. Sheets only resize/arrange original PNGs; UI content is unmodified.
- Strict Clippy/type checking (`-p verso --all-targets -- -D warnings`), desktop debug build, formatting, Python syntax and diff checks pass. [Commands](evidence/commands.txt), [Clippy](evidence/clippy.log), [build](evidence/build.log), [source/binary/path manifest](evidence/source-identity.json), [preservation](evidence/preservation.json).

The before executable matches the retained B4 binary receipt. Each phase uses a
fixed binary copy and verifies its hash before/after capture. The candidate was
built before this local commit and carries the parent version stamp. These are
host executables, not Kindle payloads or newly admitted launcher identities.

## Changed paths

Under `crates/verso/src/`:

- `screens/books/{browsing,gesture,home,screen,sheets}.rs` and `screens/books/tests/batch4.rs` — scoped grouping, outline, measured confirmation, capture metadata and regressions.
- `screens/reader/page_layout/{preview,tests}.rs` — aspect-preserving inset and independent-axis verification; the margin model is unchanged.
- `screens/settings/display.rs` — the existing absolute 2×2 choices with art, complete labels and retained adapter tests.
- `screens/top_drawer/{draw,layout,state}.rs` and `screens/top_drawer/tests/{placing,tiles}.rs` — black battery/value, vertical relative options, bounded child geometry, capture fields and tests.
- `ui/widgets/{mod,reading_preview}.rs` — extract the approved Aa drawing for the two existing orientation hosts.

Supporting paths: `scripts/{verify,compare}-ppw5-b4-final.py`, the parent B4
report's status link and this `docs/ppw5-batch4/final-visual/` report, sheets and
evidence. [The manifest](evidence/source-identity.json) enumerates every exact
committed path and hashes the changed source and retained evidence.

## Retained boundaries

166 canonical design IDs, 292 immutable feedback records, `NETWORK_UPDATES=false`
and unrelated owner edits remain unchanged. No new recommendation, persistence,
identity, launcher, Transfer service, rotation policy or general UI framework.
No broad workspace suite, Kindle build/package/admission/install, push, PR,
release or automatic final integration.

Physical PPW5 e-ink readability, touch comfort, actual battery readings, physical
rotation and Transfer/radio lifecycle remain pending. The prior startup
performance measurement also remains pending. **Stop for owner review.**

After archiving the review evidence, removed only this follow-up's disposable
fixtures/captures, executable copies and reproducible compiler intermediates.
Recovered approximately **3.6 GiB**, with **39.2 GiB free** at the recorded check.
Final desktop/test binaries were preserved and hash-checked; owner data and
sealed Kindle payloads were excluded. [Cleanup receipt](evidence/storage-cleanup.json).

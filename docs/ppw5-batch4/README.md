# PPW5 Refinement — Batch 4

> **Current owner correction:** four interpretations at `83ba5ef23a524507325cc10e2cb0caa9f42fdeee` were rejected; other B4 work is retained. The [four-correction follow-up](four-corrections/README.md) is implemented on host and pending review. Earlier frames and receipts below remain historical.

**Host implementation complete; pending owner review.** Baseline is the accepted
B3 correction `50427390f5e798f0d0f588968524bfd8e378ab56`.
[B3 host acceptance](../ppw5-batch3/acceptance.md) is recorded separately.
Physical PPW5 verification and the B1/B1.1 startup measurement remain pending.

## Home and Library

![Home and Library before/after, both orientations](home-library-comparison.png)

| Requirement | Disposition |
| --- | --- |
| Three recommendation pages | The bounded Home display cache previously discarded unread candidates as soon as recents existed, and the grid chose recents or unread exclusively. Keep existing recent/pin ordering and featured exclusion, then backfill with eligible unread entries in the existing newest/path order. The unchanged maximum is 12 cards in portrait / 15 in landscape, four/five per page. Deduplication, availability, Finished/DNF/hidden rules and zero state retain their owners. No fabricated cards or history. |
| First-use action | With no real reading history, keep the B1 empty state and expose a 44 px Open Library button through the existing navigation owner. One real historical entry may be retained within the unchanged 17-entry display-cache bound when an unread shelf would otherwise displace all Finished/hidden/DNF history. That entry is not made a recommendation. |
| Library toolbar | Replace only the Library Rescan target beside Quit with the approved Transfer glyph. The tap opens a reused confirmation component; it does not construct a Transfer session. Explicit Start transfer returns the incumbent `Action::OpenTransfer`, preserving App's save/recovery and session-reentry owner. Cancel and outside dismissal remain local. Other Transfer entry points are unchanged. Home's existing Refresh target is unchanged. |
| Library quick menu | Add the approved 16 px icons, uniform leading column and retained text/check insets. Add Show empty folders through the same Store setting/update operation; failed saves retain the confirmed value. Existing preferences, Rescan, diagnostics, path and New folder actions remain conditionally available. Only this menu opts into icon drawing; the B2 positioner, complete 44 px rows and outside-contact ownership are reused. |

The Home cache version is **9 → 10** solely to invalidate an obsolete derived
display cache that lacks unread candidates. It rebuilds through the existing
Library worker. BookState, authoritative Library formats, persistent settings,
discovery ownership and launcher protocols are unchanged. The focused fixture
checks the v9 rebuild and unchanged BookState values.

## Reader and Top Drawer

![Reader and Drawer before/after, both orientations](reader-drawer-comparison.png)

| Requirement | Disposition |
| --- | --- |
| Rotation loading cover | Carry the Reader's already decoded loading cover through the existing in-memory RelayoutState. Reuse it only when both book ID and source path match the checked reopened book and its normal opening path has no cover already. No cache, blocking cover generation, persisted field or new loading/event owner. Existing generation, stale-event, save and reopen paths stay intact. Missing or mismatched art keeps the fallback. |
| Effective margin preview | Both Reader diagrams project the current draft's existing `PageLayout::geometry` into the preview, including physical mm margins, enabled bar bands and progress strip. Default/min/custom/max configurations and side increments are checked against that model in both orientations. Bar typography scales into its projected band; progress/chapter marks remain represented. Apply/Cancel, saved values, Reader rendering/defaults and the B3 embedded Your page illustration are unchanged. This remains a schematic reflowable-page diagram, not a live engine/publisher-CSS preview. |
| Drawer hierarchy | Clock uses the strongest approved black. Remove the redundant Orientation guidance and move its related preview/policy content upward by the removed line's 32 px allocation. Portrait child height shrinks accordingly; landscape retains its approved right-edge anchoring. No stretched rows or rotation-policy changes. |

![Accepted Settings versus contextual Drawer Orientation](orientation-language.png)

The accepted Settings 2×2 is a four-absolute-target selector, including locking
the current orientation. The contextual Drawer keeps the approved three
alternative Aa reading directions: stationary viewport-proportioned outlines,
72×96 portrait / 76×57 landscape previews, same serif/black-and-white language
and existing twelve relative mappings. The controls serve different contexts;
duplicating the current target in the Drawer is unnecessary. Sensor-only
Off / All / Portrait / Landscape policy composition and manual-selection
semantics remain with the existing native adapter. PPW5 hides sensor controls.

![Controlled native loading-cover positive and negative fixtures](loading-controls.png)

Loading evidence is explicitly a **native component fixture**, with a synthetic
decoded checkerboard already owned by Reader and a withheld engine response.
The no-cover image is a negative control, not a claim about baseline behavior.
Both orientations also test mismatched IDs/paths, a newer opening generation,
the existing Open command and unchanged BookState. The fixture advances past
the existing loading grace period; it is not PPW5 timing or e-ink evidence.

## Focused verification and evidence

- **77 focused native tests pass; 0 fail, 0 ignored.** Covers bounded Home selection/cache rebuild, zero/insufficient/sufficient recommendations, pins/Finished rules, first-use navigation, Transfer routing/save failure/reentry, menu persistence/failure, loading identity/generation, effective margin geometry, preview bounds, all twelve Drawer mappings and retained explicit Apply/Cancel. Accepted B2/B3 pagination, disabled arrows, selected contrast, centered picker labels/list insets, dismissal, dropdown fit and Settings spacing guards also pass. [Output](evidence/focused.log).
- **28 baseline / 44 final native host journeys**, both PW5 orientations at **1236×1648 / 1648×1236, 300 dpi**. Checks include unique cards across three pages, no-history and exhausted eligibility, history held only in a Finished book, Show empty folders restart persistence, empty shelf capacity 3 portrait / 5 landscape, toolbar confirmation/cancel/start, outside-dismiss followed by an independent tap, menu bounds/targets and actual saved margin values. [Full-resolution frame index](frames.md), [before receipts](evidence/before/receipts.json), [after receipts](evidence/after/receipts.json).
- Actual native images were inspected in both orientations for menu icon weight/insets, selected contrast, fixed footers, first-use action, margin geometry/bar fit and compact Drawer hierarchy. The retained sheets resize original PNGs only. All originals, state JSON, simulator logs and the eight controlled loading frames are retained separately.
- Strict Rust type checking/Clippy (`-p verso --all-targets -- -D warnings`), desktop debug build, formatting and diff checks pass. [Commands](evidence/commands.txt), [Clippy](evidence/clippy.log), [build](evidence/build.log), [source/binary identities](evidence/source-identity.json), [preservation](evidence/preservation.json).

The baseline executable is hash-matched to the B3 correction's retained binary
receipt. The candidate was built before this local commit and therefore carries
the parent version stamp. Each capture phase checks its binary hash before and
after the journeys. Transfer Start exercises the existing loopback listener and
simulated radio, not Kindle Wi-Fi or an external provider. Preliminary captures were replaced after actual-size review
caught missing menu icon rendering and undersized bar-band typography; retained
final frames all use the final candidate identity. Early Clippy findings were
test-only redundant cast/Copy-clone warnings, corrected before the final pass.

No full workspace suite or Kindle build was run. Exactly **166 canonical IDs**,
**292 immutable feedback records**, `NETWORK_UPDATES=false` and unrelated owner
files are preserved. No startup/launcher/admission, settings architecture,
persistence/identity redesign or unrelated accepted Settings/Onboarding changes.

## Exact changed paths

Under `crates/verso/src/`:

- `library/home.rs` — bounded derived recommendations and focused regressions.
- `screens/books.rs`; `screens/books/{gesture,home,opening,screen}.rs`; `screens/books/tests.rs`; `screens/books/tests/{batch4,home}.rs` — Home action/backfill, Library toolbar/menu, cover handoff, capture metadata and tests.
- `screens/mod.rs`; `screens/reader/lifecycle.rs` — transient decoded-cover handoff.
- `screens/reader/page_layout.rs`; `screens/reader/page_layout/{preview,tests}.rs` — existing margin-model projection and verification.
- `screens/top_drawer.rs`; `screens/top_drawer/{draw,layout}.rs`; `screens/top_drawer/tests/{placing,tiles}.rs` — hierarchy/spacing and preserved mapping/fit checks.
- `ui/widgets/popup_menu.rs` — opt-in quick-action icon rendering and six-row pixel/target regression.

Supporting paths: `scripts/{verify,compare}-ppw5-batch4.py`,
`docs/ppw5-batch3/{README,acceptance}.md`, and this `docs/ppw5-batch4/` report,
comparison sheets, full-resolution evidence and exact path manifest in
[source-identity.json](evidence/source-identity.json).

## Remaining physical checks and stop

Owner review remains required for B4. On PPW5, verify real-library eligibility,
touch comfort and e-ink legibility in both orientations, rotation loading with
actual embedded/missing covers, margin-preview correspondence to actual pages,
Transfer confirmation/permission/Wi-Fi/service lifecycle and Drawer policies on
appropriate hardware. The controlled host checks establish neither physical
rotation nor radio behavior. B1/B1.1 startup improvement remains unverified.

No Kindle ZIP/build, admission update, installation, push, PR, deployment or
release. No subsequent batch started. **Stop for owner review.**

After retaining evidence, removed only this session's disposable fixture/capture
roots, executable copies and reproducible compiler intermediates (including
5,632 codegen objects). Recovered approximately **6.4 GiB**, leaving **39.2 GiB**
free at the recorded check. Final desktop/test executables are preserved and hash-checked; owner books,
settings, original archives and sealed payloads are untouched.
[Storage cleanup receipt](evidence/storage-cleanup.json).

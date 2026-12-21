# PPW5 Refinement — Batch 3

> **Subsequent owner decision:** the corrected B3 host implementation at `50427390f5e798f0d0f588968524bfd8e378ab56` is accepted and closed. [Separate prospective acceptance](acceptance.md) supersedes the historical pending wording below only. Physical verification and startup measurement remain pending.

> **Owner rejected the spacing at `b49a301b4854a200f4d4bd3e8723bb7719ccbbe7`.** The [B3 visual correction](correction/README.md) is the current pending implementation, including the owner's clarified Orientation, Tap zones, animation/Dark mode and Progress Sync requirements. The report and frames below remain historical; neither B3 checkpoint is owner-accepted.

**Host implementation complete; owner review and physical PPW5 verification pending.** Baseline: native `04585ecd9a44e2332cbd56a19384efad42e66106`. [Batch 2 host acceptance](../ppw5-batch2/acceptance.md) is recorded separately; historical evidence is retained. Batch 1/B1.1 startup performance remains unverified.

The owner clarified the four affected Onboarding pages in this session. Welcome and Library Onboarding remain the accepted B1 implementation. No new options, defaults, import capabilities or flow steps were added.

## Settings

![Settings before and after in both orientations](settings-comparison.png)

- **Library & Home:** removed the redundant manual Rescan Library action, its search entry and its UI-only job observer. Removed the repeated Library folders / Discovery headings. Folder management and intake links precede Library and Home preferences; separators mark groups rather than every row. The existing collection balances its pages and distributes complete rows through the available body. Show empty folders remains available here; the Library quick-menu placement is deferred to B4.
- **Reading:** removed the repeated Reading behavior heading, shortened the Typography heading and explanatory copy while retaining supplied-label fallback, jump semantics, shaping variants and next-book timing. **Display & interface:** removed the repeated Interface heading and shortened Pagination swipe guidance while retaining its Reader exclusion. The meaningful Screen & sleep grouping remains.
- Reused the accepted B2 row-distribution algorithm for single-page Reading / Display hosts as well as their existing paginated layouts. Their unnecessary row rules are suppressed locally. Standard Settings pagination retains its bottom allocation and arrows; picker labels, selected contrast and list insets retain B2 behavior.

Removing Rescan Library introduces no scan dependency: Books retains the strong shared Library worker; Store's worker accessor shares it. Startup scanning, changed-root admission and scan observation remain with Books / Library worker. The Settings clone and observer existed solely for the removed manual action. Text files' existing Save-and-rescan / Retry actions remain because they apply scope changes. No Library discovery owner or scanning implementation changed.

In the one-root review fixture, Library & Home changes from 2 portrait / 3 landscape pages to 2 / 2; Display changes from 2 / 2 to 1 / 2 after trimming redundant content. Reading remains 1 / 2. When pagination is present, it stays at the screen bottom. These counts concern only the affected Settings content; Library book/folder capacities remain unchanged.

## Onboarding

![Onboarding before and after in both orientations](onboarding-comparison.png)

- **Turning pages:** removed the two static instructional paragraphs. The unchanged diagram, choices and bookmark control form one centered group in portrait and two balanced columns in landscape. Existing feedback after trying a diagram zone remains; it is not new explanatory copy.
- **Your page:** removed Make the page feel like yours. The embedded preview and four control rows occupy the body, with Chapter marks ending above the fixed navigation region. Landscape uses the existing preview/control columns. Complete control rows retain comfortable targets. The standalone Reader Page Layout and its child editor keep their existing behavior.
- **From KOReader:** one consistent text column groups a shorter secondary intro, primary status and smaller supporting/access note. Existing Import remains above navigation when available; long status text uses the existing pager in the remaining body. Empty, progress, preview, error and import-result strings still come from the original Flow. No KOReader import logic changed.
- **A page awaits:** removed the Open a book…when enabled instruction block. The title and automatic-check control form a centered group. Check for updates automatically is the primary label; Every 6 hours… is smaller, muted secondary text. Existing empty-library guidance remains for the no-books case. The moved check toggle and bookmark toggle use explicit 44 px reserved hit areas without enlarging their visible pills.

## Verification and evidence

- **69 unique focused native tests passed, 0 failed, 0 ignored:** [65 affected-owner tests](evidence/focused-final.log) and [4 B2 picker/dropdown guards](evidence/b2-guards.log). Coverage includes immediate picker redraw/close, outside-contact consumption, no stale dismissal, centered option text and list inset pixels, dropdown fit, passive Home/Library/Empty Folder docks, landscape capacity 5, folder-browser and Settings arrows, Settings search/restoration, discovery after root/scope changes, explicit Save and all affected Onboarding owners.
- New regressions cover both-orientation embedded control bounds/targets, the Chapter marks trailing gap, unchanged settings on passive visits to all four affected Onboarding pages, Ready toggle persistence and setup remaining incomplete until its existing completion action. Existing tests cover immediate Your page saves, child picker ownership, conditional KOReader flow/import blocking and completion-save recovery.
- The existing supported-font test was rerun with explicit fit assertions for all five retained diagram-tap feedback messages in Inter and Literata, portrait and landscape: [pass](evidence/feedback-fit.log). This overlaps the 69-test total.
- **20 baseline + 20 final native host journeys**, five Settings and five Onboarding representatives in each orientation. The after runner verifies the removed action, retained Show empty folders and identical saved settings for every passive before/after visit. Raw PNGs, capture states, binary identities and saved-settings receipts are in [evidence](evidence/). The two sheets use those original frames without altering UI content.
- Text logs have trailing whitespace and terminal blank lines normalized for the repository diff check; test outcomes and output text are retained. Native PNGs and JSON receipts are unchanged.
- Strict Rust type checking / Clippy (`-p verso --all-targets -- -D warnings`), desktop debug build, formatting and diff checks pass. [Commands](evidence/commands.txt), [Clippy](evidence/clippy.log), [build](evidence/build.log), [source identity](evidence/source-identity.json).

The baseline binary was built from exact `04585ecd` source and preserved before candidate edits were built. Each final capture phase checks its binary hash before and after all journeys. The candidate was built before the local commit, so its version stamp names the parent checkpoint. An initial capture started before the candidate build finished was rejected and discarded; the retained final phases use fixed, distinct binary identities. An existing Your page test's old tap coordinates were updated to the new layout, then passed with the complete focused set.

No full workspace suite or Kindle build/install was run. No launcher, admission, startup diagnostics, BookState or persistence implementation, Library discovery implementation or B4 quick menu changed. NETWORK_UPDATES=false remains. Design Explorer and its 166 canonical IDs / 292 immutable feedback records are untouched; unrelated owner work remains outside this commit.

## Remaining owner/device review

Review the two comparison sheets and original-size frames for hierarchy, density and whitespace. Physical PPW5 portrait/landscape touch comfort, e-ink legibility/refresh and real KOReader access/import status remain to be verified. The separate B1/B1.1 startup measurement remains pending. Host checks do not establish device acceptance.

Batch 3 is not owner-accepted. No Batch 4, automatic installation, release, push, PR or deployment. Stop for owner review.

## Changed paths

Relative to `crates/verso/src/`: `screens/setup.rs`, `screens/reader/page_layout.rs`, `screens/reader/page_layout/tests.rs`, and `screens/settings/{display_index,layout,library_management,reading,screen,search}.rs`. Search changes only update the test of the shared registry after the removed action; production search consumes the same registry.

Supporting paths: `scripts/verify-ppw5-batch3.py`, `scripts/compare-ppw5-batch3.py`, `docs/ppw5-batch2/acceptance.md`, this report and its two sheets / focused evidence. The owner's pre-existing `.gitnexusignore` and Design repository modifications remain outside the commit.

## Requested storage cleanup

After retaining all review frames and receipts, removed this session's disposable captures/photo extracts/baseline copy and reproducible native compiler intermediates: 2,816 codegen objects and the incremental cache. Free space increased from about 31.0 GiB to 35.3 GiB (about 4.3 GiB recovered). Final desktop/test binaries were hash-checked and preserved; original Archive.zip, books, settings, source, owner edits and sealed payloads remain untouched. [Cleanup receipt](evidence/storage-cleanup.json).

# PPW5 B3 — visual spacing correction

**Pending owner review; B3 is not accepted.** Baseline: native `b49a301b4854a200f4d4bd3e8723bb7719ccbbe7`. The owner rejected its spacing and explicitly clarified the remaining B3 information architecture requirements. The original B3 report and frames remain historical. B1/B2 host acceptance and physical-evidence limits remain intact.

## Spacing and grouping

![Settings before and after](settings-comparison.png)

The previous Settings layout added all spare body height to rows. Library & Home did this in its own layout; Reading and Display also invoked the editorial distributor on single-page lists. The embedded Your page editor derived landscape gaps from the full body height, while From KOReader left its action detached at the bottom.

- Affected editorial hosts now retain **content-driven rows**, ordinarily 44 logical px, with 16 px between sections and a 24 px heading allocation directly above its own content. Notes retain their measured content/variant budget. No remaining-height distribution runs for Reading, Display, Reading controls, Orientation, Dark mode, Screen refresh or Connections. Unaffected hosts retain their accepted B2 presentation.
- Library & Home uses 44 px rows and 12 px between related groups. The existing Collection still owns pagination. The standard one-root fixture uses up to eight rows in portrait and four in landscape so the four Library display preferences stay together. The short Home-preference page remains compact, with intentional whitespace. This gives 2 portrait / 3 landscape Settings pages; it does not change Library book/folder capacities.
- Settings pagination, when present, remains at the bottom with its accepted arrows and disabled boundaries. No new pagination system was introduced. Home / main Library / Empty Folder remain passive, without arrows; landscape Empty Folder capacity remains five.

![Onboarding before and after](onboarding-comparison.png)

- Turning pages balances the complete diagram/choice/bookmark/feedback group within the body. Choices sit directly below the unchanged illustration in both orientations. Landscape keeps the bookmark row alongside the illustration; dynamic tap feedback has a stable reserved area below the choices. Static instruction paragraphs remain removed.
- Your page balances a fixed preview/control composition. Related progress controls have 4 px gaps, the Bar content group has a bounded 12 px separation, and the preview has a 16 px separation in portrait. Landscape no longer stretches row gaps to reach the navigation region. Controls retain at least 44 px targets, including the master toggle; the standalone Reader editor is unchanged.
- From KOReader measures the intro, status, supporting note and optional Import action as one group and balances that group within the body. Import follows the status by 16 px with a 44 px hit allocation. Long statuses use the incumbent pager in the available body. Flow/import logic and all status/access/error strings remain unchanged.
- A page awaits balances one title/check/secondary-description group, with a bounded 24 px separation before the control. The check label and Every 6 hours… hierarchy, empty-library variant and saved/default behavior remain intact.

Back / Next / Skip / Start reading and progress navigation stay fixed. Welcome and Library Onboarding remain untouched.

## Remaining B3 requirements — implemented with evidence

![Orientation and Settings ownership before and after](structure-comparison.png)

| Requirement | Implementation and evidence |
| --- | --- |
| Orientation 2×2 | Four direct buttons reuse the native Portrait / Landscape / upside-down values and the existing `select_orientation` adapter. Two-line labels fit without shrinking. The unit journey exercises every origin/target pair in both viewport orientations: 32 taps, including locking the current direction. Saved orientation and Auto-rotate Off are checked after each tap. Sensor-only policy controls and their incumbent Off / All / Portrait / Landscape semantics remain; PPW5 itself has no sensor controls. |
| Tap zones below the illustration | Reading controls presents the existing diagram before the existing Tap zones choice row, followed by Bookmark gesture. Its existing selection panel and stored values are retained. Turning pages uses the same look-then-select order. Native frames show both orientations. |
| Dark mode preferences stay with Dark mode | Display & interface → Screen & sleep retains its Dark mode switch and details link. The existing Dark mode page groups the switch, preset, refresh cadence, chapter and picture controls together. Redundant nested headings no longer strand the switch on a separate page; all five fit one page in both review orientations. Screen refresh no longer has a duplicate Dark mode preferences link. Presets, hidden fields, failure behavior and stored values retain their owners. |
| Page turn animation belongs to Reading controls | Moved the capability-gated row and the original light/dark constraints from Screen refresh to Reading controls. The existing Save adapter still owns the same setting. Unsupported devices hide it without changing the saved value. Screen refresh now contains the existing e-ink full-page-refresh control and its essential warning only. |
| Progress Sync disposition | Connections already has a network-services group, so Progress Sync moves there after File transfer. No new page/section or explanatory copy was added. Its existing details/Server/Options screens remain; Settings search and parent navigation use Connections. The unit fixture checks both saved Off and On, and verifies that opening the destination changes no settings/consent values. Default Off is unchanged. |

These are host implementation results, not owner acceptance or proof of physical firmware behavior.

## Focused verification

- **80 focused native tests pass, 0 failed, 0 ignored:** [output](evidence/focused.log). They cover intrinsic Settings rows/bounded group gaps, bottom paging, all four Orientation targets, native selection/save adapters, animation capability/ownership, Sync disposition, discovery, B1 Onboarding recovery and the accepted B2 pagination, selection, dismissal, dropdown and explicit-Save behavior.
- The supported-font test includes the longest KOReader preview in Inter and Literata, both orientations. It verifies complete readable pages, preservation of every status/access word and the Import target staying above navigation. This caught an inherited trailing-newline issue: a five-line page slice was measured as six lines and could ellipsize the last real line. Setup now omits only trailing whitespace when drawing each paged status; the shared pager and import engine remain unchanged. The corrected case passes within the final 80-test run.
- **40 baseline and 40 final host journeys** use the explicit PW5 capability preset at **1236×1648 / 1648×1236, 300 dpi**. The runner checks binary identity before/after each phase, the Orientation 2×2 target geometry, retained Show empty folders / absent Rescan Library, and unchanged saved settings on every passive before/after visit.
- The actual native results were visually inspected, including the compact first/last Library pages, the landscape Library preference group, Reading/Display hierarchy, both Orientation grids, Reading controls, all Dark mode fields, Connections and all four Onboarding pages. The three sheets contain five representative cases per visual batch, in both orientations. [All full-resolution before/after PNGs](frames.md) include additional first/last pages and the empty/importable KOReader states; sheets only resize these frames for comparison.
- Strict Clippy/type checking, desktop debug build, formatting and diff checks pass. [Commands](evidence/commands.txt), [Clippy](evidence/clippy.log), [build](evidence/build.log), [source/binary identity](evidence/source-identity.json), [preservation](evidence/preservation.json).

Old tests that required a bottom-filling last row now assert intrinsic heights, bounded gaps and a fixed bottom pager. The search fixture still requires and exercises a later result page, but selects a real semantic query rather than pinning the obsolete pre-move result ranking. No production search algorithm changed. Preliminary renders were replaced by the final binary's complete capture phase.

The baseline simulator is the preserved B3 executable, hash-matched to its earlier source receipt; its version string was stamped before that local commit. The final simulator was built before the correction commit. Neither executable is an admitted Kindle payload.

## Changed paths and limits

Under `crates/verso/src/`: `screens/setup.rs`, `screens/reader/page_layout.rs`, `screens/reader/page_layout/tests.rs`, and `screens/settings/{dark_mode,display,layout,library_management,mod,reading,screen,search,wifi}.rs`. Supporting paths: `scripts/verify-ppw5-batch3.py`, `scripts/compare-ppw5-batch3.py`, the historical B3 report's status link, and this correction's report/evidence.

166 canonical IDs, 292 immutable feedback records, NETWORK_UPDATES=false and unrelated owner work are preserved. No launcher/startup, native persistence implementation, import engine or B4 Library quick-menu changes. The owner's `.gitnexusignore` and Design repository changes remain outside this commit.

Actual PPW5 touch comfort, e-ink readability/refresh, physical rotation and KOReader access/import remain pending. B1/B1.1 startup performance is still unverified. No full workspace suite, Kindle build/install, release, push, PR or deployment. **Stop for owner review.**

After retaining all evidence, removed this correction's disposable fixture/capture roots, baseline copy and reproducible compiler intermediates. About 3.8 GiB was recovered, leaving about 38.2 GiB free. Final desktop/test executables were hash-checked and retained; owner data, books, settings, original archive and sealed payloads remain untouched. [Cleanup receipt](evidence/storage-cleanup.json).

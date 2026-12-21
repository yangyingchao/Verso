# B4 — orientation-specific Page Layout composition

**Implemented on host; pending owner review.** Baseline:
`b8f40292ce7b1b72eeebe410f899ef709306fd48`.
Portrait is owner-accepted and retained; this corrects Landscape only.

- Portrait keeps the independent upper Bar/Progress/Chapter preview and separate
  lower selected-category margin guide. The native portrait frame is pixel-identical
  to the accepted baseline.
- Landscape uses **one shared large preview**, retaining its original logical
  allocation `(8,76,208,156)` / native `(27,261,715,536)`. There is no second
  thumbnail, thumbnail row, placeholder or margin-selection label below it.
- Reuse the approved edge-band and filled-arrow painter. Only Top, Bottom or the
  two Side bands/indicators appear. Fixed 22 px edge bands and 2 px separation
  keep every marker outside the content region. Existing Bar/Progress/Chapter
  drawing runs inside that stable region with its own current data and visibility.
  The outer page stays the same size; numbers never resize/recompose the drawing.
- Margins options, adjustment targets, footer/panel boundaries and all input/save
  owners are unchanged. Embedded Onboarding, child Bar content and fixed-page
  composition retain their existing paths. Other accepted B1–B4 work is untouched.

## Focused results

**7 Page Layout tests pass**, zero failed/ignored. Coverage: orientation-specific
composition, original large Landscape allocation, no thumbnail, selected-only
solid indicators and shading, content/marker separation, numeric pixel stability,
Bar/Progress/Chapter changes with real chapter fixture data, and existing draft,
Reset/Cancel, reopen, child/picker and Onboarding behavior.

**5 full-resolution native frames**: Portrait Side; Landscape Top, Bottom, Side;
and Landscape Side after an actual increment from 3 to 4 mm. Native pixel checks
confirm the entire Portrait frame matches the accepted baseline, the Landscape
content is identical across selected categories, and the entire shared preview
including bar labels is identical after the numeric increment. Source settings
are isolated fixtures. The binary is frozen and identity-checked during capture.

Actual native frames were visually inspected. Markers are bold and legible at
native size, inside their bands and clear of bar text/progress. Strict package
Clippy/typecheck, desktop debug build, format and Python syntax checks pass.
No broad tests or historical audit were rerun.

| Native frame | Full resolution |
| --- | --- |
| Portrait, accepted composition | [1236×1648](evidence/default-side-portrait.png) |
| Landscape Top | [1648×1236](evidence/default-top-landscape.png) |
| Landscape Bottom | [1648×1236](evidence/default-bottom-landscape.png) |
| Landscape Side | [1648×1236](evidence/default-side-landscape.png) |
| Landscape Side, numeric increment | [1648×1236](evidence/stepped-side-landscape.png) |

[Tests](evidence/tests.log) · [Native pixel checks](evidence/visual-checks.json) ·
[Exact paths and source/binary hashes](evidence/source-identity.json) ·
[Commands](commands.txt).

Changed production/test paths:

- `crates/verso/src/screens/reader/page_layout.rs`
- `crates/verso/src/screens/reader/page_layout/preview.rs`
- `crates/verso/src/screens/reader/page_layout/tests.rs`

Capture fixture: `scripts/verify-ppw5-b4-shared.py`. This report and its evidence
are under `docs/ppw5-batch4/orientation-composition/`.
No Reader engine, margin model, persistence/defaults or other screen changes.
Canonical design/feedback and NETWORK_UPDATES=false remain untouched.
Owner files and pre-existing `.gitnexusignore` are preserved. Only owned temporary
files and reproducible build caches are cleaned after archiving; desktop/test
binaries remain retained ([receipt](evidence/storage-cleanup.json)).

No Kindle build/install, Final Integration, push or deployment. Physical PPW5
verification remains pending. **Stop for owner review.**

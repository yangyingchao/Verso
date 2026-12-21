# B4 — final Margins illustration correction

**Host correction implemented; pending owner review.** Baseline native
`c5755bac803ba750463cc15511cca029b04f596c`. Its margin-guide interpretation is
not accepted. The other three B4 corrections remain intact.

## Original reference and correction

The primary reference is the owner's archived Page Layout export:
`Verso Reader Redesign/artifacts/exports/screens-high-quality/07-page-layout.png`.
[Unmodified reference copy](owner-original-page-layout.png). The comparison sheets
place that original directly beside the baseline and corrected native screens.
The original illustrates Side; Top and Bottom adapt its graphic language.

- The upper page represents Bar content, Progress line and Chapter marks only.
  It has no margin arrows, selection annotation or margin shading. Existing bar
  content, progress direction/visibility and chapter-mark drawing are retained.
- The lower static diagram shows **only the selected category**. Top has one
  vertical opposing indicator and upper shaded region; Bottom uses the matching
  lower indicator/region; Side uses two original horizontal opposing indicators
  in the left/right shaded regions. Inactive regions are white with no indicators.
- Restore the original 116×92 shape, 22 px active edge bands, crisp black region
  boundaries, light gray #e6 shading and seven fixed asymmetric gray reading lines.
  The opposing arrows have prominent filled black heads and a uniform 1.2 px shaft.
  Top/Bottom use the same shape rotated vertically. There are no extra labels,
  ruler ticks or simultaneous categories.
- Portrait keeps the original lower diagram allocation. Landscape uniformly fits
  the same 116:92 guide into the existing space below the left Bar preview, above
  the fixed footer (70.6×56 logical). This replaces the old margin-selection text
  there; all controls and the upper preview retain their geometry. The diagram's
  shape and dimensions are constant within each orientation, across all numbers.

![Default values: original, before and after](default-comparison.png)
![Combined values: original, before and after](combined-comparison.png)

## Verification

**7 focused Page Layout tests passed; zero failed/ignored.** New assertions cover
selected-only shading/solid arrows, inactive regions fully white, text/indicator
separation, fixed proportions, lower pixel equality across numeric values and upper
pixel independence from selected margin/value. The upper preview also changes when
Bar, Progress or Chapter marks are changed using nonempty chapter data. Existing
shared draft, Reset/Cancel, reopen, child/picker/outside dismissal and Onboarding
layout tests pass. No broad workspace suite was run.

Strict package/all-targets Clippy with warnings denied (including type checking),
desktop debug build, format and Python syntax checks pass. These are desktop host
checks; no Kindle build/package/install or physical e-ink claim.

**12 before + 12 after native fixtures**, 1236×1648 portrait / 1648×1236 landscape,
300 dpi: default and combined (Top12, Bottom7, Side15) values, each with Top,
Bottom and Side selected. The physical panel is always configured 1236×1648 and
native orientation turns the canvas. Each phase uses a frozen binary and isolated
fixture data. Settings match across phases. Pixel checks confirm lower geometry
and pixels remain identical between value sets for each selected category; the
upper preview is identical across selections within each value set, with a clean
white edge strip. The upper's truthful page-count labels can differ with actual
Reader pagination; they are not replaced with fabricated constant values.

Actual full-resolution Top/Bottom/Side frames and both reference comparison sheets
were visually inspected in both orientations. Indicators stay inside active edge
bands and clear of reading lines; the upper preview is free of margin overlays.

[Full-resolution frames](frames.md) · [Commands](commands.txt) ·
[Test log](evidence/tests.log) · [Clippy](evidence/clippy.log) ·
[Build](evidence/build.log) · [Native pixel checks](evidence/after/visual-checks.json) ·
[Source/binary hashes and exact changed paths](evidence/source-identity.json).

## Changed paths and preservation

Production and focused unit tests:

- `crates/verso/src/screens/reader/page_layout.rs`
- `crates/verso/src/screens/reader/page_layout/preview.rs`
- `crates/verso/src/screens/reader/page_layout/tests.rs`

Directly affected capture/comparison fixtures:

- `scripts/verify-ppw5-b4-margins.py`
- `scripts/compare-ppw5-b4-margins.py`
- `docs/ppw5-batch4/final-margins/` (this report, reference and native evidence)

No input, saving, settings/defaults, Apply/Cancel or Reader margin model changes.
The Library popup, full-height landscape Drawer and viewport-relative Settings
Orientation sources match the baseline byte for byte. The unchanged canonical
catalog and feedback ledger retain 166 IDs and 292 records. NETWORK_UPDATES=false;
owner files and the pre-existing `.gitnexusignore` remain untouched.

Storage cleanup removes only this run's disposable captures after archival, frozen
binary copies and reproducible debug caches/objects. Retain and hash-check the
candidate desktop and focused-test executables; no owner books or settings touched.
See [cleanup receipt](evidence/storage-cleanup.json).

No final integration, Kindle installation, push or deployment. Physical PPW5 review
remains pending. **Stop for owner review.**

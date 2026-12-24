# Architecture

How Verso's crates, layers, threads, rendering pipeline and storage fit
together. Module-internal details live in each module's `//!` doc comments;
Kindle hardware and firmware specifics live in [kindle-notes.md](kindle-notes.md).

---

## 1. Workspace crates

| Crate | Role |
| --- | --- |
| `crates/verso` | Main e-reader binary (`desktop`, `kindle` or `kobo` feature; compile error unless exactly one is enabled). |
| `crates/verso-mdns` | Minimal RFC 6762 IPv4 mDNS responder (`verso-mdns` binary + helper lib, `libc`-only). Separate binary because BusyBox `pidof`/`killall` match by executable name and would confuse a second `verso` process with the main app. Keeps its own crate version so app releases don't churn `tools`. |
| `crates/verso-titlebar` | `std`-only X11 client the launcher runs below firmware 5.12.4 to shrink the framework's title bar to 1 px and back (kindle-notes.md §4). Own binary and crate version like `verso-mdns`. |
| `crates/verso-update` | Release manifests (`latest.json`), Ed25519 minisign verification (`keys/main.pub`, `keys/backup.pub`), component SHA-256 hashing, `installed.json`, staging plans, launcher exit codes/rollback types and the `verso-release` packaging CLI. |
| `crates/verso-dict` | The StarDict disk index (hashed `fold` keys), `.ifo` metadata, and prebuilt indexes from dictionary packs: `build_prebuilt` writes one with `INDEX_FORMAT` in the signature slot, `adopt` stamps the device's fingerprint and renames it into the cache. Bump `INDEX_FORMAT` when the layout or `fold` changes. |
| `crates/verso-wordforms` | Memory-mapped `.vwf` (`memmap2` + `fst`) form→lemma packs for dictionary base-form lookup, shared Unicode folding (case, Cyrillic stress/ё, Arabic/Hebrew marks, ي/ك) and the `vwf-build` OpenCorpora builder. |
| `crates/fbink-sys` | Builds `third_party/FBInk` from source via `cc` for the platform its `kindle` or `kobo` feature names (Kobo adds i2c-tools' `smbus.c`), with one pre-generated ARM bindings file for both. |
| `crates/crengine-sys` | Builds KOReader's crengine fork, its C/C++ dependencies (`third_party/`: FreeType, HarfBuzz, FriBidi, libunibreak, zlib, libpng, libjpeg-turbo, utf8proc, xxHash) and vendored extended LunaSVG purely via `cc` behind a small C shim (`shim/verso_cre.cpp`). Patches a copy of crengine at build time (`CRENGINE_FIXES` in `build.rs`) so `third_party/` stays unmodified. |
| `crates/mupdf-sys` | Builds MuPDF (`third_party/mupdf`) with `cc` at `-Os` behind `shim/verso_mupdf.c` for PDFs and CBZ/CBT comics (with `libwebp`'s decoder for WebP pages, a custom `fz_image` in the shim). `MUPDF_FIXES` in `build.rs` patches copies of a few MuPDF files in `OUT_DIR` (like `CRENGINE_FIXES`), each asserting it still applies; never edit `third_party/`. |
| `crates/hunspell-sys` | Builds `third_party/hunspell` via `cc` behind an exception-catching C++ shim for user-installed `.aff`/`.dic` stemming. |

The release profile optimizes cold dependencies for size (`opt-level = "z"`)
while keeping `verso`, `crengine-sys`, `tiny-skia`, `image`, codec crates and
`cosmic-text`/`swash` at `opt-level = 3`.

---

## 2. Layers and main event loop

```
┌────────────────────────────────────────────────────────────────────┐
│ Screens: Books (Home + Library + Reader) · Settings · Transfer     │
├────────────────────────────────────────────────────────────────────┤
│ App: screen stack, overlays, frame diffing, sleep/wake, rotation   │
├────────────────────────────────────────────────────────────────────┤
│ UI toolkit: Theme (mm/pt), layout, GestureDetector, FrameDiff,     │
│             widgets (no scrolling — everything is paged)           │
├──────────────────────────────┬─────────────────────────────────────┤
│ Graphics (gfx/): Canvas      │ Domain workers: Document (crengine) │
│ (Gray8/Color32), cosmic-text │ Library · Dictionary · Annotations  │
│ + swash, resvg SVG icons     │ Store · Transfer · Updates · Online │
├──────────────────────────────┴─────────────────────────────────────┤
│ Platform trait: display · input · power · frontlight · battery     │
├──────────────────────────────┬─────────────────────────────────────┤
│ Kindle backend               │ Desktop & Headless simulators       │
│ FBInk, evdev, lipc, sysfs    │ winit + softbuffer / scripted PNG   │
└──────────────────────────────┴─────────────────────────────────────┘
```

Only `platform/` knows which device it runs on. Legacy screens use physical
units through `Theme::for_dpi`; redesigned UI opts into `ReferenceViewport` and
`Theme::with_reference`, preserving frozen logical geometry uniformly across
resolutions. Millimetres diagnose usability rather than override composition.
Both paths use `Platform`. Device folders
come from `platform::storage::paths()` and the device's name in text from
`platform::device_name()` ("Kindle", "Kobo" or "Tolino", set when the platform
opens; the Wi-Fi page writes `{{DEVICE}}`); don't hardcode `/mnt/us`, "Kindle"
or add `cfg(feature = "kindle")` above `platform/`.

Redesign widgets opt in through `control` constructors; incumbent callers retain
existing metrics. Measure labels/groups before placing them. Reserve complete hit
targets independently of visible bounds; never overlap expanded targets. Layout's
whole-item/group capacity and List/Grid measured placement reject partial items.
Frozen hosts keep their allocations and report measured text conflicts instead of
widening panels or repaginating by DPI. Reserve adjustment/footer zones before
measuring capacity; a child opening does not repaginate its parent's collection.
Font roles stay independent of document type.
Adopted collection hosts use `pager::{universal,collection}`: presentation emits typed
intents; each host owns capacity, requested/displayed pages and generation tickets.
Accept a current ticket before atomically replacing items. Contents resolves its in-memory
rows synchronously and snapshots its collection/editor context through RelayoutState;
collection Return and numeric coordinates never enter document navigation or position writes.

Settings pages remain data (`screens/settings/`): the six-root registry indexes actual
visible native rows with their capability gates. Reader-only/removed editors have no
Search aliases. Reference categories use measured whole rows/groups and shared
Collection/UniversalPagination/I4.P; later detail pages keep incumbent owners.
PageState/SearchState retain page/focus/query through rotation. App resumes the invoking
drawer and gates Settings entry on the Reader's existing save owners. Settings Retry
retains unapplied Reader drafts; advanced typography keeps its opening snapshot even
when rotation reconstructs the Reader. `SettingsPage` rebuilds rows after saves/events.
Reader's final tap fallback resolves centered top/bottom regions on its oriented screen:
Top Drawer emits the existing App action/gate; Reading Menu keeps its Reader owner.
Bookmark's physical square, links, annotations, selection and overlays retain precedence.

### Event loop (`crates/verso/src/main.rs`)

1. If invoked with `--prelayout`, immediately enter `document::prelayout::run_child()`
   before touching UI or logging.
2. Otherwise open `Platform`, load `Store`, apply saved `Orientation`, build
   `Theme`, spawn `document::thread::Worker`, create the start `Screen` (`Books`)
   and `App`.
3. Loop:
   - Apply any pending frontlight change via `platform.set_frontlight()`.
   - Render via `app.frame()`. If dirty rectangles are returned, call
     `platform.present(canvas, &updates)` and then `app.after_present()`.
   - On the first presented frame, trigger deferred startup: `worker.start()`
     (book font registration), SSH mDNS advertisement, delayed started-marker
     creation (5 s, for update trials), stray crash cleanups (update keep-awake,
     transfer firewall), rollback recording and the update check if one is due.
   - Handle quit (`app.on_quit()`, which may refuse exit if a durable save fails),
     live orientation changes (`prepare_orientation` → drop old stack → rebuild
     via `RelayoutState`; a changed `ui_font` takes the same path with `Full`, and
     `Screen::take_reader` carries the open book through without laying it out
     again), and two-step pending work (runs after a "please wait"
     frame reaches the screen).
   - Drain up to `MAX_BATCH = 64` ready events (`begin_batch` → `next_event` →
     `finish_batch`) so drags and burst touches coalesce into one redraw, then
     run `gestures.on_tick` and `app.on_tick`.

Background threads wake the blocking event wait through a cloneable
`platform::Waker` (`eventfd` polled alongside evdev on Kindle; `EventLoopProxy`
on desktop; condvar in headless mode).

### Overlay stack (`crates/verso/src/app.rs`, Top Drawer in `app/drawer.rs`)

`App` owns `stack: Vec<Box<dyn Screen>>` and draws app-wide layers in fixed
z-order (bottom to top): active `Screen` → `TopDrawer` → queued startup
`Notice` (`RollbackSheet`, `WhatsNewSheet`, `UntestedSheet`) → `UsbPrompt` → `ExitPrompt` →
`Toast`. Feature recovery selects its actual existing stack owner for draw/input;
covering drafts stay retained. Local pickers and Reader status/pills yield to it.
Report/Sync terminal results share one protected notice slot, leaving other
results at their owners until admission. DrawerWorker retains service-bound
failures through presentation acknowledgement, clearing only matching resolution.
Screens return `screens::Action` (`Push`, `Pop`, `Exit`,
`ExitWith(i32)`, `Orientation`, `OpenTopDrawer`) instead of mutating `App`.
Feature screens retain panel drafts/selection/pending work. Adopted Sheet routes return
Content/Consumed/Dismiss intent; hosts latch one touch owner, route keyboard first where
specified and return after dismissal. Recovery opts out of outside dismissal. In-memory
field/area/keyboard snapshots exclude presses.
Opt-in `pager::gesture::PaginationGesture` latches collection identity/revision, body
geometry and Store pagination mode at Down. Route child/keyboard/bar/control owners
first and cancel the latch when they take over. Swipe outcomes are intents, including
consumed disabled axes/boundaries; document navigation and legacy Pager stay separate. An unsnapshotted editor can defer rebuild
with `Screen::can_relayout`; App checks it and active touches before on_quit side effects.

---

## 3. Threads and child processes

| Worker | Owner | Responsibility |
| --- | --- | --- |
| **Main UI thread** | Process | Owns `Platform`, `App`, `Canvas`, `FrameDiff`, `Screen` stack and `GestureDetector`. Never blocks on engine, disk scan or network I/O. |
| `verso-book` | `document::thread::Worker` (`Rc`) | **Sole owner of `CreEngine` / `CreDocument` and the open `PdfDocument` (whose MuPDF context and capped resource store live and die with it).** Registers fonts on `Command::Start`, opens books, lays out typography, renders pages + neighbor prefetch into a bounded `PixelPool` (≤4 buffers / 32 MiB), resolves TOC, links, selection, incremental search (60 ms slices) and annotations (a relayout keeps checked ones painted and only re-locates them), and calls `malloc_trim(0)` on book close. |
| `verso --prelayout` | `document::prelayout::Runner` (child process) | Runs at idle (`nice 19`, `IOPRIO_CLASS_IDLE`, `PR_SET_PDEATHSIG(SIGKILL)`) to pre-populate crengine's `.cr3` cache for up to 8 likely-next books (skipping slow books and keeping MRU index 0 pinned). Killed before any interactive book open, followed by `verso_cre_cache_reload()`. Never writes Verso JSON data. |
| `verso-library` | Shared via `Weak` in `Store` | Incremental EPUB, FB2, TXT, PDF, comic and Markdown scanning (a `.txt` is a book only by the text-file rule in `library/format.rs`, applied here, in discovery, folder counts and `apply_home`; a change to it rescans; the scan and folder counts skip discovery's app folders at the storage root), metadata/cover extraction (FB2 and TXT stream, never calling crengine) (short-lived MuPDF contexts for PDFs/comics, dropped before returning; upload checks and language detection do the same), tile thumbnails, `library.json`/`home.json`/`opened.json` rebuilds, folder hierarchy and Browse by’s metadata groups (`library/groups.rs`, in each snapshot; the screen builds only Status, from reading states), sleep pictures and book sleep covers (prepared once each, so sleep only decodes a small cached PNG), Home/Library warm-up, recursive delete counts and folder/selection deletes (including reading-state removal). Ordinary work pauses while reading or during Wi-Fi transfer; a one-shot sleep cover and cancellable read-only Finished query still run. `library/worker/finished.rs` caps records, metadata, state batches and time; it shares the published index and validates snapshot/status, roots/rules, mutation/rescan and authoritative write generations. Absent checked state differs from failed reads; capped Home data cannot prove completion. |
| `verso-thumb` | `screens::books::Thumbnails` | Decodes cached cover PNGs (bounded cache: 6 MiB `Gray8`, 18 MiB `Color32`) and prefetches visible/nearby library pages and Home covers. |
| `verso-dictionary` | `Store::dictionary_service` (`OnceLock`, lazy) | **Sole owner** of StarDict indexes/definitions, `dictionaries.json` writes, `.vwf` mmaps, Hunspell handles (`malloc_trim(0)` on release), and swapping/removing downloaded packs. |
| `verso-dict-download` | `dictionary::downloads` (`Store::dictionary_downloads`) | Fetches the signed `dictionaries/catalog.json`, downloads/resumes pack archives, checks SHA-256, unpacks to `.staging/<id>`, and hands off to `verso-dictionary` to swap in. |
| `verso-annotations` | Per open `Reader` | Checks KOReader `.sdr` mtime before hashing, computes SHA-256 book fingerprint, loads/commits immutable annotation records + manifest, KOReader highlight import and Markdown export. |
| `verso-position` | Per open `Reader` | Single ordered FIFO writing `books/<id>.json` (`Presented`, `Status`, `Language`, `Seen`, `SyncSeen`), `reading-speed.json`, reading statistics (`stats/`) and syncing `home.json`/`opened.json`. |
| `verso-sync` | `Store::sync()` (lazy; worker clones strip handles) | Owns local sync state and the legacy injectable worker. Production transport is gated before dispatch pending consent/account isolation; imported On never activates historical backfill/retries. Raw preferences/local records remain. Future transport must join Keeper request generations and acknowledged quiescence. |
| `verso-navigation` | `Books` | Coalescing async writer for `library-navigation.json` and the library sort choice (`library_sort` in `settings.json`, serialized with other settings writers through `Store::update_settings`), queued after the frame presents, so FUSE fsyncs never stall UI turns. |
| `verso-wifi` / `verso-wifi-bt` | `wifi::Keeper` (one, in `Store`) | **Sole owner of Wi-Fi switches and cancellation generations.** Direct intent is separate from Automatic policy; request leases survive cancellation until actual quiescence. DrawerWorker stops dependent owners before Keeper radio Off. One confirmed unexpected-Off incident permits one bounded recovery with eligible current demand; incident allowance resets only after demand/request quiescence. Typed identity-guarded notices send service revalidation/cleanup to the existing network worker, never back into the radio worker. Screens read an atomic snapshot. `-bt` restores Bluetooth with platform intent fencing. In Automatic mode it also notes the launch state for `verso.sh` to restore. Rules: `platform/wifi/keeper.rs`. |
| `verso-net` | `App` (`DrawerWorker`, `Arc`, lazy; shared by the Top Drawer and Settings → Wi-Fi & transfer) | Reads Wi-Fi, Bluetooth and SSH state and runs SSH start/stop off the UI thread. Each Bluetooth switch gets a one-shot `verso-bluetooth` thread, as it can take tens of seconds. |
| `transfer` / `web-*` | `transfer::Session` | Active only while Wi-Fi transfer is open: HTTP server (≤12 connection threads, ≤6 per client address), firewall port 80, `verso-mdns`, 10-minute idle stop, 60 s sleep-timeout refresh. |
| `update-check` / `update-wake` / `update-download` | `update::Updates` | One-shot HTTPS manifest check (`ureq` + `rustls`; with Automatic Wi-Fi off, a check due after a wake waits up to 2 min for Wi-Fi), archive download, hash/signature check and staging; module installs and removals. |
| `online-lookup` | `online::Service` | Wikipedia and translation (Google `gtx` or optional DeepL Free/Pro API) requests: at most 3 short-lived threads, each checking Wi-Fi (in Automatic mode, holding it and waiting) before opening a socket; blocking calls retain a Keeper request lease until return, with submission-generation and mailbox guards before further dispatch/result delivery. Cached tabs hold no demand. |
| `lipc-wait-event` ×2 | `Kindle::power` / `Kindle::_hal` (children of threads `verso-power` / `verso-hal`) | Stream `com.lab126.powerd` events and `com.lab126.hal` USB events (`PR_SET_PDEATHSIG(SIGTERM)`). The powerd one exiting emits `Event::Quit` so Verso returns cleanly via the launcher; the hal one exiting falls back to powerd for cables. |
| `verso-remotes` / `verso-remote-port` | `platform::kindle` | Page-turner remotes: opens the ones that appear in `/dev/input` (inotify) and hands them to the UI thread; answers page turns on 127.0.0.1:8323. |
| `verso-motion` | `Kindle::motion_watcher` | Only while auto-rotate is on and the Kindle is awake: reads the orientation interrupt (`bma_interrupt`, `bma4xy_feature` on the Scribe 2; never grabbed) and the sensor's sysfs x y z (`value` or `acc_value`), and sends turns that held for 1 s through a channel and the waker. |
| `verso-light` | `Kindle::light_writer` (lazy) | Coalescing frontlight writer (`platform/kindle_light.rs`): keeps only the newest pending level and runs `lipc-set-prop` off the UI thread. |
| One-shot helpers | Various | `verso-input-init` (touch and buttons open during the first frame), `verso-postpone` (idle sleep, while a remote is used), `verso-frontlight` (startup read), `verso-sleep` (the Sleep tile's `lipc`), `verso-language` (`whatlang`), `verso-koreader` (bulk import), `verso-report` (`report.sh`), `verso-stats` (Stats screen history read), `verso-update-save` (Later or Skip's `state.json` write), `verso-storage` (About's `statvfs`, which is FUSE), `started` (5 s trial marker), `ssh-restart`. |


### Live text preview (`screens/reader/replies.rs`, `document/thread.rs`)

- While the Text sheet or Font list is open, each change sends `Command::Layout { preview: true }`. On a multi-section book crengine lays out only the section at the pinned anchor (`verso_cre_partial_*`, about 20 ms of CPU on the PW6) and the reply is `Reply::Preview`. Single-section and small books, or one fragment over 80% of the book, decline and take the normal full layout.
- A preview never moves `Reader::anchor`, saves a position, prefetches neighbours or updates the page count (the bars hide the pagination items while `pages_stale`). It refreshes with `Ui`, not `Full`.
- Closing the sheet, or sleeping with it open, sends `preview: false` at once; `verso-book` ends partial mode with one full layout (as slow as before, seconds on a long book), and the reader keeps the preview on screen until it lands. A page turn in that time waits in `LayoutState::Finalizing`.
- crengine never saves a partial layout to `.cr3`, and any other book command first gets the full layout. `getToc()` is off limits in partial mode: it marks the cache stale.
---

## 4. Drawing, damage tracking and e-ink refresh

### Dual-mode canvas and rotation

- `Canvas` (`gfx/canvas.rs`) selects `Gray8` (1 byte/px) or `Color32`
  (4 bytes/px, when `has_color_panel && bpp == 32`) once at startup, branching
  per draw call rather than per pixel. Monochrome Kindles keep 1 byte/px
  buffers, 8-bit crengine rendering and grayscale cover caches.
- **Pictures are dithered** on `Gray8` to the panel's 16 grays (ordered 8×8,
  `gfx/dither.rs`; panel grays stay exact): crengine's `setDitherImages`,
  gray PDF parts of pages with images, and the canvas `*_picture` blits.
  Draw new picture paths through those; something drawn every frame (library
  covers) is dithered once into its cache and copied with
  `blit_dithered_gray_picture`.
- Kindle panels cannot rotate in hardware (`canRotate = 0`), so Verso turns
  frames as it copies them, in any of four orientations (`Orientation`, which
  also maps rects and touches both ways). The landscape ones draw on a
  `height × width` canvas and transpose it in 4×4 blocks with ARM `PLD`
  prefetch; upside down reverses each row. Sleep covers stay portrait, upright
  as the device is held (turned 90° onto a landscape canvas).
- The simulator's `colorsoft` preset can preview Kaleido 3 color (`C` key,
  `platform/kaleido.rs`): 300-dpi luma with 2×2 averaged 150-dpi muted chroma.
- **Dark mode:** screens draw light-polarity pixels; `Writer` flips them on the
  copy into `/dev/fb0` (and simulators), while covers, behind-cover strips,
  sleep covers, viewer images and crengine book images/colored text pre-flip so pictures stay
  normal and colored text keeps its hue with inverted luma. Live switching defers
  `canvas.dark` and `App::frame()` up to 500 ms while `Reader` re-renders, then
  commits with one `Full` refresh. `DarkRefresh` (`dark_full_updates`,
  `dark_pictures`) applies live in `plan_refresh`.
- **Dark rendering:** `Display` picks `DarkRendering` from the panel; it is not
  a setting. 8-bit mono MTK with eclipse waveforms uses driver night mode
  (`GRAYSCALE_8BIT_INVERTED`), color MTK and i.MX with them use `Eclipse`
  (software flip), panels without them `Light`. Under driver night Verso owns
  the grayscale flag (`GrayscaleFlag`): night while dark, day while light, even
  if Amazon's dark mode was on. It puts the value found back at exit; while the two differ, `/tmp/verso-fb-grayscale` holds it so
  `verso.sh` restores it after a crash. An Oasis turned upright at launch notes
  its found rotation in `/tmp/verso-fb-rotate` the same way. Dark frames never get eclipse waveforms
  until night mode is engaged: if the switch fails, they use `Light` (one
  `warn` line), with no retry until Verso wants a different flag value.

- Reference `Sheet` free-edge borders own their boundary pixels. Internal rules use
  `Sheet::divider` to clip inside that edge; hosts call `Sheet::draw_border` after
  children, including pressed backgrounds. Every partial update still starts from
  the complete scene before FrameDiff; never repaint a gray rule over the edge.

### Frame comparison and refresh planning (`ui/damage.rs`, `app.rs`)

Screens redraw the full logical scene into `Canvas`; `FrameDiff` compares it
against the previous frame in **16×16 tiles**:

- **Full-screen bypass:** when `forced` already covers the whole screen at
  `>= Ui` (page turn, wake, first frame) with no stronger local rect, tile
  diffing is skipped and `mark_canvas_as_baseline()` defers copying `Canvas`
  into `prev` until a partial frame actually needs to diff (`sync_baseline`).
- **Skip rects (`FrameDiff::present`'s `skip`):** pixels inside forced `Clean` or `Full`
  rects (such as grid-only library paging) copy straight into `prev` without comparison;
  remaining bands check 16-row strips in 64-byte chunks before per-tile tests.
- **Hints & ordering:** changed tiles take the strongest overlapping widget
  hint (default `Ui`), merge into rectangles, drop rects subsumed by stronger
  forced updates, and sort **non-flashing before `Clean` and `Full`** so
  non-blocking flashes never stall same-frame chrome updates.
- **Frame check (`frame_watch.rs`):** after the launch and wake frames the log
  says whether the framebuffer still holds Verso's frame (2 s later on the
  Kindle, and at the first touch). For 10 s after the launch frame it also
  looks every 0.1 s and draws the whole screen again (`Ui`) if Amazon's UI
  drew over it.
- **Image viewer (`screens/reader/image_viewer.rs`):** `Page.image_rects`
  indexes rendered `<img>`/`<svg>` boxes; long-pressing an eligible image
  (`≥ 8 mm` on either side) requests `Command::Image`, which decodes once onto
  white paper within a 4M-pixel cap (LunaSVG at up to `2×` screen size for
  SVGs) so `ImageViewer` can crop-then-scale on the UI thread (`Clean` on
  open/zoom/rotate/trim/close, `Ui` on pan-on-lift and bar toggle).
- **`Fast` is binarized:** in changed tiles that resolve to `Fast`, the pixels
  that differ from `prev` are set to black or white (luma < 128 is black)
  before presenting and committing (`FrameDiff::binarize_fast`). On i.MX, `DU`
  leaves a pixel heading for a gray as it was while the EPDC records the gray,
  so a later `Ui` pass saw no change. Now the next normal frame differs wherever
  grays belong. Gray-only marks (a `LINE` slider track) vanish under `Fast`, so
  widgets draw them black while pressed.
- **Solid dark fills retain `INK_FILL=0x22`:** upstream commit `16657acc` reports
  text ghosting/erosion with pure-black overlays under i.MX partial updates.
  This is a retained hardware workaround, not a quantization or waveform sentinel:
  both `0x00` and `0x22` are valid panel grays. Partial GC16 does not guarantee a
  drive of unchanged pixels; forcing a Ui rectangle is not a Full flash. The exact
  `0x22` choice and safe per-device removal still need optical validation. Text,
  icons and outlines stay `INK`; do not replace the global fill token blindly.
- **`fast_debt`:** every `Fast` rect is remembered and given a `Ui` pass once
  the finger lifts; the lift also forces that redraw.

### Waveforms and flash cadence

| `RefreshMode` | Purpose | Light mono | Light color | Dark mono (eclipse) | Dark color (eclipse) | Flashes? |
| --- | --- | --- | --- | --- | --- | --- |
| `Fast` | Press feedback, slider drags, selection | `WFM_DU` | `WFM_DU` | `WFM_DUNM` (MTK) / `WFM_DU` (i.MX) | `WFM_DUNM` / `WFM_DU` | No |
| `Ui` | Menus, chrome, `fast_debt` cleanup, wake strip | `WFM_GL16` (MTK) / `WFM_GC16` (i.MX) | `WFM_GL16` | `WFM_GLKW16` | `WFM_GLKW16` | No |
| `Page` | Reading page turns | `WFM_REAGL` | `WFM_GLRC16` | `WFM_GLKW16` | `WFM_GLRCK16` | No |
| `Clean` | Pictures only: image pages and covers (Tiles grid paging, Home/Library, sort and view, scans, moves, selection results; List uses `Ui`) | `WFM_GC16` | `WFM_GCC16` | `WFM_GCK16` | `WFM_GCCK16` | Light; dark per `dark_pictures` |
| `Full` | Light chapter starts, periodic flash, wake, first frame, sleep cover, dark mode switches, layout changes, drawer Refresh, drawer close (its area only) | `WFM_GC16` | `WFM_GCC16` | `WFM_GCK16` | `WFM_GCCK16` | Yes |

Eclipse modes gate on `has_eclipse_wfm` and the rendering (`Light` uses the
light columns). A dark `Clean` is partial by default (`Changed`), flashing with
`Full`, and planned as `Page` with `NoFlash`; `dark_full_updates` makes
`WFM_GLKW16` flash. `FlashFence` gates on `Clean` and `Full`. Only `Full` is the whole-screen clean: `refresh_all(Full)`
drops queued refreshes and fast debt.

- **REAGL is FULL:** `Page` on mono panels sends `WFM_REAGL` with
  `UPDATE_MODE_FULL` (`is_flashing`): FBInk requires REAGL to be flashing on
  Kindles, and sent partial it clears the old page slowly while the new one
  draws. It still avoids a `GC16` flash. Color `Page` (`WFM_GLRC16`) stays
  partial.
- **Non-blocking flashes (`platform/flash.rs`):** `Display::present` records
  FBInk's refresh marker in `FlashFence` instead of blocking ~300 ms immediately,
  and awaits it lazily right before the next framebuffer write or
  exit.
- **Periodic cadence (`reader/mod.rs`):** flashes every `page_flash` turns
  (default `0` = never). Pages with images request `Clean` and TOC chapter
  starts `Full`; both reset the counter. In dark mode
  (`EventCx::dark`) `dark_page_flash` replaces `page_flash` when set, chapter
  starts flash only with `dark_chapter_flash`, and text sheets never do. Rapid turns (`< 400 ms` apart)
  defer periodic flashes up to `2 × page_flash` turns.

---

## 5. Persistence and file formats

User data: `/mnt/us/verso-redesign/data/` on Kindle; `$XDG_DATA_HOME/verso-redesign`
or `VERSO_DATA` on desktop. `store::atomic_bytes` writes `<path>.tmp`, syncs,
renames, syncs the renamed file and parent (tolerating FAT/FUSE directory-sync
`EINVAL`/`ENOSYS`, cached per folder).
Writes reject stock paths and symlinks. Settings merge changed fields into raw
JSON; book records retain unknown fields. Malformed edit reads fail without
quarantining or defaulting BookState, Statistics, Library or installed-pack metadata;
existing recovery copies remain untouched. A non-object Settings source blocks writes
even after the settings cache was populated. Missing records alone allow initialization.

```
<data>/
  settings.json                Global Settings (field-by-field fallback on parse error)
  library.json                 LibraryIndex (v1): book paths, ids, stamps, metadata (v7), covers, scan scope/completeness/uncertain paths
  home.json, opened.json       Derived Home summary (v9, ≤256 KiB) and folder-preview ranks (≤256 KiB)
  library-navigation.json      Saved Library view (Browse by), folder or group, and pages
  reading-speed.json           Global seed reading speed (chars/sec)
  books/<id>.json              Authoritative BookState (XPointer or `pdf:<page>[.<part>]`, page, progress,
                               finished, status_at, rereading, did_not_finish, language, reading_speed,
                               pdf_view, koreader_seen, sync_seen, wikipedia_language, stats: cached reading totals,
                               hide_notes (None follows Settings), hidden_sections (left-out Contents entries,
                               `{position, level}`); progress counts the main text only, raw_progress (written
                               when they differ, else progress is raw) the whole book, for reopening)
  sync-state.json              Progress sync (rebuildable, written by `verso-sync` only): this device's id, cached book keys by library stamp (kosync partial MD5), pending positions; scoped to `login` (cleared on change): pushed timestamps, `refused` (records that stopped a send), `backfilled`
  stats/YYYY.json              Reading sessions of one local year: the source of truth
  stats/books.json, stats/summary.json  Finished-book names/dates (kept after deletion); derived today/week time, so Home never parses a year
                               (stats files newer than the build are ignored and never rewritten)
  covers/<k2>/<key>[-s|-WxH].png, home-covers/  Cover thumbnails sharded by the key's first 2 hex digits (FAT32 limit; sizes in covers/sizes.json); the Continue cover, at most two sizes
  annotations/book-<id>.json, annotations/<rec-id>.json  Atomic per-book manifest (v1, record ids + import tombstones) and immutable highlight/bookmark records (never edited in place); exports/ holds exported Markdown highlights
  dictionaries/                Native StarDict folders
  hunspell/                    User-installed Hunspell .aff/.dic pairs
  dictionary-cache/, dictionaries.json  Rebuildable StarDict search indexes; sets, ordering, enabled/disabled flags
  dictionary-folders.json      Extra StarDict folders (Kindle default: KOReader's dict dir)
```

App-level files sit beside `data/` in `/mnt/us/verso/`: `installed.json`,
`cache/` (crengine `.cr3` cache capped at 256 MiB and a quarter of free space, `fonts.list`, `prepared.json`),
`running` (the launcher's session marker), `update/` (`state.json`, `staged/`,
`previous/`, `trial`, `rollback.json`, `seen-version`, `journal-*`), `reports/`, `ssh/`, `bin/`,
`tools/`, `fonts/`, `wordforms/` and `dictionaries/` (installed dictionary packs,
`installed.json`, cached `catalog.json`, `.download/`, `.staging/`). The user's
pictures are in `sleep/`; prepared copies and the last shown are in
`cache/sleep/` (`library/sleep.rs`). `covers/` below it keeps four book covers
(`library/covers.rs`), prepared at launch/open/fit changes; sleep loads PNGs only.

### Updates and modules (`verso-update`, `update/`)

- **Hosting:** `.github/workflows/updates-mirror.yml` copies each published
  GitHub Release to a public R2 bucket, `updates.verso-reader.app`: the
  Kindle's files at its root and the Kobo's under `kobo/`, archives first and
  manifests last, so a manifest never names a missing file. Manifests and
  catalogs are `no-cache`, archives immutable.
  Every build keeps the address it shipped with, so it can't move. The host isn't trusted (the manifest is signed), and the app has no
  GitHub fallback. `release.sh` publishes only plain versions as latest;
  pre-releases (`--prerelease`) never reach the mirror or devices.
- **Kobo:** its components are in `dist/kobo/components.json`, its manifest is
  `kobo/latest.json` with its archives beside it, and its install root is
  `.adds`, so `verso/` components land in `.adds/verso`. Starting files
  (`stage::ENTRY_COMPONENTS`) include the NickelMenu and KFMon entries. Its
  archives are `kobo-<id>-<version>.tar.gz` so both platforms share one
  GitHub Release, where its manifest is `kobo-latest.json`
  (`scripts/release-assets.sh` maps the two layouts).
- **Components** are listed in `dist/components.json`. A **module** is one with
  `required: false` (data or helper files, never app features): updated only
  once installed. A release changing only absent modules is not an update.
  `licenses` (`verso/licenses/`) is required, so OTA installs carry the
  third-party texts.
- **Installing a module** needs a device up to date with the newest manifest,
  the only release whose archives exist (`check::installable_module`).
  `state.json` keeps the manifest's module list for the Downloads screen.
  Hints elsewhere (font list, Dictionaries, lookup) offer only what
  `Updates::offers` returns: Install in Downloads, under a launcher that installs.
- **Module changes go through the launcher** like updates (a staged plan, trial
  start, rollback), because fonts register at engine start and word-form packs
  are memory-mapped. The release version stays: a plan whose `from` equals its
  `version` hides Go back, and rolling it back skips no version.
- **Font modules** install to `verso/fonts/<pack>/` (the only font subfolders
  scanned). They change crengine's font hash, so each book lays out again;
  the hash is part of the pre-layout key, so idle pre-layout redoes them.

### Dictionary catalog and installer (`verso-update`, `dictionary/downloads.rs`, `verso-dict`)

- **Catalog & key:** `dictionaries/catalog.json` sits on the same R2 bucket,
  signed by `keys/catalog.pub` (`CATALOG_KEYS`, trusted comment
  `verso-dictionaries <date>`). Release keys never verify the catalog and
  `catalog.pub` never verifies app releases, so a leaked catalog key can't ship
  code.
- **Installer:** `verso-dict-download` checks battery (≥20% or charging), free
  space and SHA-256, holds keep-awake/Wi-Fi, resumes in `.download/` and unpacks
  to `.staging/<id>`. `verso-dictionary`
  then closes any old version, swaps the folder in, calls `verso_dict::adopt`
  to stamp the shipped `.vindex` with the local fingerprint and rename it into
  `dictionary-cache/` (so the first lookup builds no index), and rescans.

U2 retains exclusion models and saved values but initializes
`Reader::section_exclusions` to false pending I3.3/I4.3 review. This gates
counting, skipping, finishing, Contents controls/callbacks and section pruning;
Settings does not expose or mutate the deferred preferences. Infrastructure tests
opt in explicitly. This policy is separate from persisted user choices.

### Lookup: context window, longest match and compounds (`dictionary/worker.rs`, `document`, reader)

- A long-press word tap carries a context window from crengine: one grapheme
  cluster selected for unspaced scripts (up to 2 clusters back, 7 forward),
  the tapped word for spaced ones (2 words back, 3 forward, 96-byte cap);
  `<rt>` furigana is never selected or collected. The worker probes spans
  covering the tapped unit (unspaced scripts, and Vietnamese when it leads the form
  languages or is the book's language) or forward phrases (other spaced
  languages); longest wins, ties prefer the tap. No hit falls back to the
  tapped word: exact, then base forms. Each match records its unit range and
  query. Production never follows matches into the original Reader range or
  explicit query/action/online ownership. Dragged selections pass no context.
  History and orientation snapshots retain original-range ownership and text origins.
- Compound parts are a second pass after every dictionary has missed the
  exact word and its base forms, only for de, nl, sv, da, no, nb, nn, is, fi
  and af, capped per word (`forms/compound.rs`, `MAX_PROBES`).

### Release notes (`verso-update`, `update/whats_new.rs`)

The manifest's `details` holds the full notes (`MAX_DETAILS` 16 000 bytes, the
format of `dist/release-notes/<VERSION>.txt`: `## ` headings, `- ` bullets,
paragraphs); `Offer.notes` carries it, or `notes` from older manifests. `notes`
stays for builds up to beta.10, which reject over `MAX_NOTES` (2000 bytes):
`verso-release pack` derives it from the same text (`legacy_notes`: no
headings, about 8 lines / 600 bytes, then a pointer to What’s new). At start
`Updates::whats_new()` compares this version with `update/seen-version` (else
the launcher’s previous version): a fresh, dev or older install remembers
quietly; a newer one shows up to five versions’ notes until OK. `build.rs`
embeds every `dist/release-notes/*.txt`, so What’s new works offline.

### Position-writer ordering rule (`store/position.rs`)

1. **Presented-only:** a page enters `verso-position` only from
   `Reader::after_present()` after `platform.present` returns; speculative or
   prefetched pages never enter the FIFO.
2. **Single FIFO:** `Presented`, `Status` (finished/unfinished/rereading/resumed),
   `Language`, `Seen` (KOReader), conditional `ImportProgress`, `Seed`, `HideNotes` and `HiddenSections` all serialize through `verso-position`
   so metadata never clobbers a newer position. Best-effort `Stats` joins `Flush`
   or a turn/pause after 10 minutes; failures never block close. Consecutive
   `Presented` coalesces to the newest without crossing barriers/status changes.
   Bulk progress preview binds native identity/version/location, source/history
   hashes, root/filter and reading revisions. Changed flowing locations remain
   Need attention: the existing synchronous engine open paginates and its restore
   includes compatibility recovery; syntax alone cannot authorize an offline write.
   Its job uses a non-Reader FIFO;
   the owner rechecks receipts and active Reader claims before a per-book atomic
   commit, preserving status/opened/pins/statistics and unknown fields. Only
   acknowledged imports refresh derived progress. Retry always prepares anew.
3. **Authoritative vs derived:** `books/<id>.json` is authoritative; `home.json`
   and `opened.json` are derived caches serialized under `SUMMARY_WRITE` and
   updated only on fresh open, status change and `Flush`.
4. **Barriers:** close, sleep, relayout and quit send `Flush`. `Screen::on_relayout`
   preserves the Reader Page Layout draft and tool snapshot while flushing applied
   settings; a failed rebuild Retry uses that same barrier. Submission is queued;
   acknowledgement follows required atomic writes, including retries. File sync runs
   before/after rename; directory sync may be unsupported on FAT/FUSE. This does not
   prove power-loss safety. Failed normal close/quit retains Reader and I2.3 recovery;
   Retry reuses the same barriers. A screen that owns actionable save recovery
   reports `owns_save_recovery`; App exposes it instead of a duplicate exit toast
   or confirmation. Statistics and sync remain best effort.
5. **External cache coherence:** `StoreBackend` tags its cached `BookState` with
   `Store::book_saves` so routine page turns skip FUSE re-reads yet pick up
   external writes (`set_finished`, bulk import, etc.). Every writer of a book
   record holds `Store::lock_books` and bumps the counter before releasing it,
   so a page-turn write can't overwrite an external save.

### Freezing writes for live-data restart

When developer-mode Wi-Fi transfer edits live files under `data/` (`stats/`
included), `Store` sets `live_data_edited`. Choosing **Restart** calls `Store::freeze()`, registering
the data root so `atomic_bytes` and `remove_book` become no-ops during teardown
and Verso exits with `EXIT_RESTART` (87) for the launcher to relaunch cleanly.

---

## 6. Cross-module rules

- **crengine is single-threaded and generational:** only `verso-book` calls
  `crengine-sys`. Every reply carries a monotonic `generation` (preserved across
  orientation rebuilds via `RelayoutState::book_generation`) and request ID so
  stale replies are always dropped.
- **Complete font registration:** every font in the configured font directories
  must register (via `fonts.list` or file open) so crengine's `font_list_hash`
  stays stable across runs; omitting a font invalidates every cached `.cr3`.
- **Prelayout coordination:** always call `prelayout.before_open(&engine)` (kill
  child + `verso_cre_cache_reload()` once a run started its engine) before opening a book.
- **No `Store` self-cycles:** worker clones strip `dictionary_service` and
  `library_worker` handles (`Store::dictionary_context`, `Store::library_worker`).
- **Sort keys are built once** per index or sort change (`library::sort::Keys`;
  Recently read also when the opened order changes), so comparisons never fold
  text or parse numbers.
- **Immutable annotations:** edits write a new `<rec-id>.json`, then atomically swap
  `book-<id>.json`; never modify committed records. Re-serialize loaded bytes exactly:
  omit default fields (`kind`, `style`, `color`); unknown fields must block unsafe saves.
  Reader keeps the committed collection/resolution visible until ordered worker acknowledgement;
  failed drafts remain staged for retry. Selection/editor/removal transitions wait for success.
  Notes rebuild by record ID; page numbers are display metadata, never annotation identity.
- **Launcher owns Kindle UI processes:** Rust never signals `awesome`,
  `JunoStatusBarDriver`, `pillow` or `volumd` directly, and Amazon's UI stays
  paused through sleep: Verso always draws its own sleep screen.
- **One HTTPS stack:** updates and online lookup both go through `net.rs`
  (`ureq`, bundled `webpki-roots`, bounded replies). Looked-up text comes from
  someone's book: it never goes into the log, and replies are never stored.
  Credential-bearing methods refuse redirects; public downloads retain them.
  `store/credentials.rs` owns atomic provider/profile edits, safe projections and
  opaque original-generation lookup access. Credentials stay plaintext in private
  POSIX settings/archive files (FAT modes are not confidentiality). Post-rename
  errors quarantine all Settings writes until restart. Transfer HTTP cannot accept
  new provider/Sync credentials; GET never returns keys/suffixes. Format-3 reports
  project safe settings/events, omitting raw logs; Files denies all report
  downloads, raw settings/logs and the SSH subtree even in Developer mode. Standard
  reports need no additional review step. Optional [local context review](diagnostics.md)
  uses existing files/tooling without changing logger/report interfaces or adding a service.
- **Never edit `third_party/`:** patch library code at build time instead.

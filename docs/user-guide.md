# Verso User Guide

> **Redesign preview.** This guide includes upstream features and device
> instructions. Use the [Redesign README](../README.md) for the fork's
> status, build and storage paths. Original Verso packages, paths under
> `/mnt/us/verso/` and the installation and removal steps in section 1
> belong to the original app. Network updates are disabled in this fork.

Verso is a fast, modern e-reader for jailbroken Kindles. This guide covers
installing it, reading, organising your library, looking words up,
transferring books over Wi-Fi, importing from KOReader, updating and
reporting problems. The latest version lives online at
[verso-reader.app/guide](https://verso-reader.app/guide), alongside the
[roadmap](https://verso-reader.app/roadmap).

---

## 1. Install, launch and uninstall

**Requirements:** a jailbroken Kindle on firmware **5.16.3** or later (or the
final firmware for older supported models, listed below), with one of these
ways to start Verso:

- the **Universal Hotfix**, which lets you start Verso straight from your
  Kindle library, with no KUAL needed;
- **KPM**, recommended on 5.19.4 and later, where KUAL is broken;
- **KUAL**.

Older models whose final update came earlier are supported on that firmware,
starting Verso from the Kindle library (with the Universal Hotfix) or from
KUAL: **5.16.2.1.1** on the Paperwhite 3, Basic 2, Oasis 1 and Oasis 2,
**5.13.6** on the Voyage, and **5.12.2.2** on the Paperwhite 2 and Basic
(2014). The full list of supported devices is at
[verso-reader.app/install#devices](https://verso-reader.app/install#devices).

1. Plug the Kindle into your computer over USB, download `verso-<version>.zip`
   from [verso-reader.app/install](https://verso-reader.app/install), and
   unpack it into the top folder of the Kindle drive (`/mnt/us/` on the
   Kindle). This adds `verso/`, `extensions/verso/` and `documents/Verso.sh`.
2. Eject the Kindle and tap **Verso** in your Kindle library (with the
   Universal Hotfix), or start it with KUAL or KPM below.

**Other ways to install and start Verso:**

- **KPM:** use this on 5.19.4 and later if `.sh` items don't show up in your
  library, or if you prefer a package manager. Copy `verso-<version>.kpkg` to
  the top folder of the Kindle drive over USB and eject. Then type
  `;kpm install file:///mnt/us/verso-<version>.kpkg` in the Kindle's search bar
  (over SSH or in kterm, leave out the `;`). Start Verso with
  `;kpm launch verso`.
- **KUAL:** the same zip adds a KUAL entry. Open **KUAL → Verso → Start Verso**.

**Copying from Windows to newer Kindles:** newer Kindles connect to a
computer over MTP instead of as a USB drive. On these, Windows may copy the
`verso` folder as a single file named `verso` instead of a folder. It may
also hang when deleting or replacing files in the `documents` folder. If this
happens, install with KPM instead: you only copy one file, the `.kpkg`.

While Verso runs, its launcher pauses Amazon's interface in the background.
When you exit Verso, or if it crashes, you always return to Amazon's home
screen. Verso won't start while KOReader is running or while the Kindle is
asleep.

- **Connecting USB while reading:** when you plug the Kindle into a computer,
  Verso asks what to do. **Exit to connect to computer** goes back to Amazon's
  interface so you can transfer files over USB. **Keep reading** stays in Verso
  and charges. A wall charger just charges, without asking.
- **Where files live** (`/mnt/us/` on the Kindle is the top folder of the USB
  drive):
  - the app and its logs: `/mnt/us/verso/`
  - your data: `/mnt/us/verso/data/`
  - problem reports: `/mnt/us/verso/reports/`
  - the KUAL entry: `/mnt/us/extensions/verso/`
  - the library launcher: `/mnt/us/documents/Verso.sh`
- **First launch:** a short setup walks you through Welcome, Library folders,
  tap zones, page layout, KOReader import (when KOReader is installed) and
  Ready. Folders that hold books are found and ticked for you. Every choice
  is saved right away, and you can skip any step. To go through setup again,
  use **Settings → System & support → Run setup again**. If completion cannot
  be saved, setup stays open with **Retry**. Restarting incomplete setup returns
  to Welcome with saved choices intact; running it again keeps books and reading data.
- **Uninstall:** if you want to keep your progress, highlights, notes and
  exports, first copy `verso/data/` (`/mnt/us/verso/data/`) somewhere safe.
  Then, over USB, delete `verso`, `extensions/verso`, `documents/Verso.sh` and
  `documents/Verso.sh.sdr` from the top folder of the Kindle drive. If you
  installed with KPM, you can run `;kpm uninstall verso` instead; it keeps
  `/mnt/us/verso/data/`. Verso never touches system files or your books.

---

## 2. Home and Library

Verso opens on **Home**. Tap the clock to open the Top Drawer. Search,
Reading stats, screen Refresh and Quit follow on the right. Screen Refresh redraws
the current surface. Verso scans at startup and checks again on wake and after
Library changes. Settings is available through the Top Drawer.

The featured book is the available unfinished or rereading book you opened most
recently. Its title and subtitle use source metadata without changing the Library
name. Tap the progress label to choose Page position, Pages left or Time left and
Book or Chapter scope. Missing page totals, chapter context or a measured reading
speed use a neutral Reading label. Accurate current-layout chapter and page context
is available after returning from Reader during the current session.

Before any reading history, Home directs you to Library without presenting catalog books as recents. After reading begins, the lower shelf shows Recent books, or eligible unopened books under Start reading
when there are no recents. Swipe within this shelf to replace a whole page. Portrait
shows four books per page, up to twelve; landscape shows five, up to fifteen. The
shelf has at most three pages and never wraps. Two or three passive dots show the
current page beside the portrait tabs or at the bottom of the landscape rail. Your
Pagination swipe setting controls which swipe axes turn pages. Returning from Reader
starts the shelf on page one; rotation keeps the visible book context where possible.

You can pin up to four books using a book's action menu. Pins come first, newest pin
first, followed by native recency order. The featured book appears only once. Finished
books can be pinned; did-not-finish, unavailable and removed books are excluded. Remove
from Home retains the Library entry and reading state. Opening that book again restores
normal eligibility. Recent books can be hidden in Library preferences; its space is
then reclaimed by the larger featured-book composition.

Home and Library tabs retain their positions independently of the shelf dots. Library
returns to the saved browsing location on page one. Back inside a collection restores
the parent page; changing Browse by starts the new view on page one. Book Details is
read-only, shows available source metadata and the full path, and paginates overflow.
Closing book Details from ordinary Library browsing resets that collection to page one.
A long synopsis uses the shared page controls and owning-body swipe preference.

During discovery Home retains known content or shows processing feedback. Only a
completed empty scan presents an empty Library and offers Send books over Wi-Fi and
Choose folders. Update and crash-report indicators remain available through the clock
and their existing Settings destinations.

When a Library scan needs attention, open **Library options → Scan diagnostics**
to read all retained folder and access errors. Check the named locations and use
**Rescan library** after correcting them. Known books remain available.

### Reading stats

The **Reading stats** top-bar action opens **Statistics**. Time counts only
while a page is on screen with no menu, selection, Search or Lookup over it,
including folded Search and Lookup. A page dwell must last between 2 seconds and
5 minutes; longer dwells are discarded. Sessions under 10 seconds are discarded.

The three tabs keep their place while you switch between them:

- **Overview** shows Week, Month, Year or All-time totals. The average divides
  recorded time by days with reading. Pages include revisits. The outlined chart
  interval is still in progress. Today's goal and whole-history streaks keep their
  current scope while you browse older periods.
- **Calendar** shows the whole month. Its month arrows and legend sit below the
  dates. Select a day, then **View day** for recorded sessions, optionally grouped
  by book. Times use the local date and offset recorded during reading.
- **Books** lists All or Finished history, including removed books. A row opens
  its lifetime reading history. Finished includes earlier completions of a book
  being read again; an unknown finish date contributes only to All-time counts.

**Change goal** applies and saves each explicit 15-minute step, from Off to eight
hours. **Done** exits the editor. Your current goal also applies to past days and
streaks; there is no history of earlier goal settings. Rounded minutes determine
qualification, and Off requires one rounded minute for a streak. Existing exact
goals are preserved until you step them. If saving fails, the editor retains your
choice and offers **Retry**; the choice is durable only after the write succeeds.

Missing or unreadable history is different from confirmed empty history. Incomplete
history shows recorded values with unknown gaps and withholds goal/streak claims.
A failed refresh keeps an earlier usable snapshot with an explanation and **Retry**.
Set the device date when Statistics cannot trust dated history. Imported or earlier
finishes without recorded reading time keep their known dates without invented time.

A book's *Details* also show its stats, and the **Finished** sheet shows how
long you spent reading the book.

Finished status and its history are saved separately. If history saving fails or
its outcome is uncertain, the message distinguishes that from an unsaved status.
Do not mark the book again just to retry history. A storage failure or an unexpected
stop between the saves can leave a missing history entry; automatic recovery is
not pending. **Mark unfinished** and **Undo** keep existing history dates.

### Folder browser

Verso looks for books in the folders chosen during setup (or
`/mnt/us/documents` if you skipped it). It searches these folders and all
their subfolders for `.epub`, `.fb2`, `.fbz`, `.fb2.zip`, `.pdf`, `.cbz`,
`.cbt`, `.md`, `.markdown` and `.txt` files, skipping hidden files, `.sdr`
folders and symlinks. When a library folder is the whole Kindle storage, Verso
also skips the folders of apps that live there (`extensions`, `koreader`,
`verso`, `system`, `fonts` and a few more) so their files never show up as
books.

**Settings → Library & Home** lists the watched Library folders. Removing a
folder changes only Library coverage: physical files, reading data and annotations
stay on the device. At least one accessible watched folder must remain.
**Add Library folder** opens the shared physical folder picker. From onboarding, a confirmed save returns to its Library step and updates the folder list. Existing saved trial or user folder lists stay unchanged; only an absent/default Kindle configuration uses `/mnt/us/documents`. Duplicate roots
are disabled. Choosing a child of a watched folder asks you to confirm **Replace**,
naming both paths and the books that will leave Library listings. Other watched
folders stay unchanged. Adding a parent of watched folders is blocked.

**Library grid** lets you choose **Larger covers**, **Auto** or **More books**.
The same page controls the Empty folders shelf, series badges, Solid or Dotted
progress, progress by book length, the Home recent-books shelf and Home progress
information. Show empty folders starts Off when no preference was saved.
Use **Rescan library** in the Library menu to check the filesystem.

In Redesign, you can create folders and manage books inside watched folders
when the device allows writes. Selecting `documents` includes its `epub`
subfolder. Moving or deleting a book changes the shared file. To try these
actions safely, choose a separate folder containing copies.

If a library folder is renamed, moved or deleted, for example from a
computer, Verso can no longer find it. When that leaves your library empty,
Home and Library say so and show **Choose folders**, so you can pick your
library folders again. You can't make new folders inside the missing one. If
the folder comes back, Verso looks for it again the next time the Kindle wakes.

Folders containing supported books share the main collection with books stored
directly in the current folder. Folder badges count supported books throughout
that folder's descendants. **Settings → Library → Show empty folders** adds a
separate compact shelf for folders confirmed to contain no supported books.
This is off until you turn it on. Such folders can still contain other files.
An incomplete or unavailable scan cannot confirm that a folder has no books.
The shelf and main collection have independent pages.

- **Ordering:** non-empty subfolders come first, by name. Direct books
  follow. The **Sort** button, here and in Search, offers:
  - **Title** (default). When a book has a sort title in its metadata, Verso
    uses it, so *The Hobbit* is filed under H.
  - **Author**
  - **Series**
  - **Recently read**
  - **Recently added** (the newest files first)
- **View:** at the bottom of the Sort menu, choose **Tiles** to see covers, or
  **List** to see each book's title, author, series and progress. List view
  doesn't flash the screen when you turn pages. Sort and View apply to both
  Library and Search, and Verso remembers them. Home always shows covers.
- **Series order:** books whose metadata names a series (calibre or EPUB 3
  metadata) come first, ordered by series and then by number in the series.
  The rest follow, ordered by the first number in their file name or title.
  When only some books of a series have this metadata, check that the order
  looks right. To show series numbers on covers, turn on **Settings → Library →
  Covers → Series numbers on covers**.
- **Navigation:** tap a folder to open it, and the back arrow to go up. Tap the
  current title and choose a browse mode. Long-press a physical folder title,
  or use **Library options → Folder path**, to see its full location. Swipe in
  the collection to turn pages. Pages stop at either end. Two or three pages
  use passive dots; larger collections use a counter that opens the shared
  expanded controls, exact page entry and Return. Swipes keep the pane where
  they began. Home and Library navigation stay centered.
- **Covers** (**Settings → Library → Covers**):
  - **Folder previews**: **Stack** (default, three covers with the book you read
    last in front), **Latest** (the cover of the book you read last under a
    folder tab), or **Icon** (a folder icon with the number of books).
  - **Stretch covers to fill** (off by default): stretches book covers to fill
    their 2:3 frame without margins, instead of keeping their original aspect
    ratio.
  - **Series numbers on covers** (on by default): shows each book's series
    number in the top-right corner of its cover.
- **Progress bars** appear under covers, and under rows in List view. In
  **Settings → Library → Progress bars**, choose a **Style**: *Solid* (default)
  or *Dotted*, where the read part shows as larger dots. **Bar length follows
  book length** (off by default) gives longer books longer bars, with about a
  million characters filling the full width. It also shows empty bars under
  books you haven't opened.
- **Finished books** show a dark check badge and a full progress bar. If you
  open a finished book and turn a page forward, Verso treats it as
  **re-reading**: it returns to Continue reading with its real progress. The
  book still counts as finished. To clear that, choose **Mark unfinished**.
- **Did-not-finish books** leave Home and the **Reading** group, but keep your
  place. Turning a page forward in one, or choosing **Mark unfinished**, brings
  it back.

### Browse by

Tap the Library title and adjacent chevron to browse in different ways:

- **Folders:** your folders, as they are on the Kindle.
- **All books:** every book in one list, without folders.
- **Authors**, **Series**, **Genres** or **Status:** the whole library in
  groups. The Status groups are **Reading**, **Unread**, **Finished** and **Did
  not finish**.

Groups work like folders, and Verso remembers which view you chose and your
place in it.

- Authors are sorted by surname, and a book with several authors appears under
  each of them. Books in a series stay in series order. Inside an author or a
  genre, two or more books from the same series are gathered into a subfolder.
- Genres come from the tags inside the books. Verso merges different spellings
  of the same genre and drops labels such as *Retail*. A genre appears only
  when at least two books have it.
- You can move books, and make or rename folders, only in **Folders**.
  Long-press a group for **Open**, **Mark all finished**, **Mark all
  unfinished** or **Search in this group**.

### Search and touch keyboard

Tap **Search** (`🔍`) to find books by title, author, series, genre or file
name. Search looks through **All books**, the originating folder and its descendants,
or the actual members of the originating author, series, genre or status group.
It defaults to that folder or group, or to **All books** when opened from Home or
the top level of a view. The compact **Folder** or **Group** selector beside the
input lets you switch to All books and back without changing the query or saved
Library location. Its picker shows the full originating name. Accents don't
matter: `di tim` finds *Đi tìm*, and `елка` finds *Ёлка*.

Results keep their last valid contents during the brief typing delay. The input's
Clear action clears the query. The X in the top bar closes Search and restores
the collection and page that opened it. Submitting hides the keyboard and keeps
Search open. The scope, result count and pagination appear at the bottom only
while the keyboard is hidden. In a short landscape Tiles view, dismiss the
keyboard to see complete result tiles; interactive rows are never partly clipped.

The touch keyboard types in **English** by default. Verso also has **Deutsch**,
**Dansk**, **Norsk**, **Svenska / Suomi** (one layout for Swedish and Finnish),
**Русский**, **Українська**, **العربية** (Arabic) and **עברית** (Hebrew)
layouts. Turn the ones you want on in
**Settings → Display & interface → Interface → Keyboard layouts**. The globe key then
switches between the layouts you turned on. The keyboard has Shift
(double-tap it for Caps Lock), `123` and `ABC` to switch to symbols and back,
cursor arrows (`←` and `→`) and a submit key.

### Book actions, multi-select and moving

Long-press a book or folder for its action menu:

- **Books:** view *Details* (metadata, series, language, file path, status and
  date) or the *Synopsis* when the book has one, change its status (*Mark
  finished*, *Mark unfinished* or *Mark did not finish*), *Pin to Home* /
  *Unpin from Home* (up to four books; *Mark finished* keeps a pin, while *Mark
  did not finish* and *Remove from Home* clear it), *Remove from Home*,
  *Select*, *Move* or *Delete…*. Deleting a book removes the file along with
  its reading state and cached cover. Applicable KOReader sidecar data is removed;
  data shared with another format of the same book is kept. Verso annotations stay.
- **Folders:** view *Details*, search inside the folder, mark all its books
  finished or unfinished, create or rename folders, *Select*, *Move* or
  *Delete…*. Before deleting a folder, Verso tells you how many folders and
  books are inside. Your library's top-level folders can't be selected, moved,
  renamed or deleted.

**Select** keeps the existing collection layout and lets you choose complete
items across pages, including eligible Empty folders. **Select all** covers the
whole collection; **Clear all** clears it. Main and Empty folders paging remain
independent. Contextual Move, Delete and Cancel controls replace Home/Library
navigation. Selecting an item never opens a book.

**Move** carries the selection while you browse physical folders. Books stay
visible with opening disabled, and empty destination folders remain available
when their normal shelf is hidden. The header shows the carried count and current
path. **Paste here** becomes available after the worker validates the destination;
source parents, protected roots, missing folders and destinations inside a moving
folder are excluded. Names never silently overwrite or merge an existing file.
Choose **Skip** or **Keep both** for a collision. **Apply to all conflicts** starts
Off for each operation. Keep both preserves the extension and chooses a free
suffixed name. Cancel leaves completed moves in place. An incomplete operation
reports its actual result and retains unresolved items for another explicit Paste.
Supported moves preserve reading identity, metadata, bookmarks and annotations.

Every deletion asks for confirmation. Folder and batch previews distinguish
supported books, physical folders and other visible files; hidden folder contents
and applicable sidecars are also included. Zero supported books does not establish
an empty physical folder. Changed entries or watched roots invalidate confirmation.
Partial results retain recoverable items and require a fresh confirmation to retry.

New folder and Rename have one explicit panel action outside the shared keyboard.
Create or Rename stays disabled until the name meets the naming rules.
Names are trimmed, limited to 255 UTF-8 bytes, and checked for reserved names,
invalid characters and real filesystem collisions. Only physical folders can be
renamed. Recoverable errors keep the entered draft. A failed Library save offers
Retry saving without repeating a filesystem operation that already completed.

---

## 3. Reading

Verso reads these formats:

- **EPUB** (`.epub`), versions 2 and 3
- **PDF** (`.pdf`)
- **CBZ and CBT comics** (`.cbz`, `.cbt`)
- **FB2** (`.fb2`, and zipped as `.fbz` or `.fb2.zip`)
- **Text** (`.txt`)
- **Markdown** (`.md`, `.markdown`): CommonMark, with GFM tables,
  strikethrough, task lists and footnotes

Books must be free of DRM. A DRM-protected EPUB shows a notice instead of
opening. Amazon's AZW3, KFX and MOBI books aren't supported.

- **PDFs** show **Contents** when they have an outline, and **Search** when
  they contain searchable text. Page **Bookmarks** are available. You can't
  select text or look words up in a PDF yet. A PDF or comic that is
  password-protected or can't be read shows a notice instead of opening.
- **Comics:** a comic is a `.cbz` (ZIP) or `.cbt` (TAR) file of page images.
  Its pages are read in order, with the same **Page view** settings as PDFs.
  Pages can be JPEG, PNG, GIF, TIFF, BMP, JPEG 2000 or WebP; animated WebP pages
  stay blank. The title and writer come from the comic's `ComicInfo.xml`, or
  from the file name when it has none. Comics have no Search or Contents. In
  dark mode only the bars go dark, and the pages stay as they were drawn. CBR
  and CB7 files aren't supported.
- **FB2 books** show the title, authors, series, genres, synopsis, cover and
  language from the book's own description. Footnotes open as in an EPUB. A
  book in `windows-1251` or another common encoding reads correctly.
- **Text files** have the file name as their title and a plain title-card
  cover. Verso detects the language from the text, so hyphenation and
  dictionaries match it. Verso lays the text out itself, so line breaks in the
  file don't show as page breaks.
- **Text files in the Library:** a `.txt` file is often a README, a licence or
  a note rather than a book, so Verso lists only the ones that look like
  books. A text file shows when it is at least the minimum size (50 KB by default) and its name isn't one of
  `README`, `LICENSE`, `COPYING`, `CHANGELOG`, `NOTICE`, `AUTHORS`,
  `INSTALL` and similar (also with a suffix, such as `LICENSE-OFL` or
  `readme_ru`). Amazon's `My Clippings.txt` never shows. Change this in
  **Settings → Library → Text files**: **Show text files** turns the list on
  or off, and **Minimum size** is typed in KB (0 shows every size, up to
  100,000). Names on the list stay hidden at any size. Hiding a file keeps its
  reading progress, which returns when the file shows again.
- **Markdown frontmatter:** a Markdown file can start with optional YAML
  frontmatter on its first line, with these fields:
  - `title`; without it, Verso uses the first `#` heading, then the file name
  - `author` or `authors`
  - `lang` or `language`
  - `description` or `synopsis`
  - `series` and `series_index`
  - `tags`, as a list or separated by commas; these become the book's genres
  - `cover`
- **Markdown images and covers:** a relative `cover:` path, and images such as
  `![](image.png)`, are looked up in the folder of the `.md` file. Uploading
  a single file in Wi-Fi transfer's **Books** tab sends only the `.md`, so copy
  its images over USB or with the **Files** tab.

### Saving and recovery

Verso saves the last page shown and your typography choices. Reopening follows
the document position even when a font or size change moves it to another Screen.
If a required save fails, the book stays open. **Stay in book** keeps the current
reading context; **Retry saving** tries the same save again and completes the
pending close only after it succeeds. **Keep reading** dismisses a reading-save
warning without dropping unsaved work; tap **Not saved** to reopen it. A warning
chip uses an existing bar slot. With bars off, tap the alert at the lower-right
corner; it can cover a small part of the page when the margin is narrow. Bars and
book layout stay unchanged. Notes **Keep editing** preserves your draft and leaves
Save and the retained warning reachable. Keep the book open until saving succeeds;
memory retention does not protect against power loss.

Settings save failures keep their corrective guidance. Retry repeats the exact
failed save; a changed profile requires review. If the save outcome is unknown,
exit and restart Verso before editing again. Readable settings are not proof that
the write completed safely. Connection failures appear one at a time, while
Connections retains unresolved failures for each service.

If updating the book fails while a page remains visible, **Keep reading** keeps
that page and **Retry layout** repeats the current layout with your text choices.
The alert remains reachable until a new valid page resolves the failure. A failed
note or link reports its cause without leaving the current page.

Setup saving failures leave the Setup step visible beneath the recovery sheet.
**Back to setup** returns to that step with saved choices intact. **Retry saving**
completes Setup only after the required saves succeed.

### Turning pages and menus

- **Tap zones** (**Settings → Reading → Reading controls**): tap top center for
  the **Top Drawer**, or bottom center for the **Reader Menu**. Both regions cover
  the middle 60% of the screen width and the top or bottom 15% of its height.
  The rest of the screen, including its center and side strips, turns pages:
  - **Standard** (default): the left 30% goes back; the remaining 70% goes forward.
  - **Left-handed**: the right 30% goes back, and the rest goes forward.
  - **Halves**: the left half goes back, and the right half goes forward.
- **Swipes:** swipe left for the next page and right for the previous one.
  Swipe up from the bottom edge for the **Reader Menu**, and down from the top
  edge for the **Top Drawer**.
- **Right-to-left books:** books in Arabic, Hebrew, Persian, Urdu and other
  right-to-left languages turn pages the other way. The tap zones swap sides,
  so the left side of the screen goes forward. Swiping right goes to the next
  page. The progress bar and the slider in the **Reader Menu** fill from the
  right. Verso uses the direction the book declares, and otherwise the book's
  language. To keep left-to-right page turns for every book, turn off **Settings
  → Reading → Tap zones → Flip page turns for RTL books**. Page-turn buttons
  and remotes always go forward and back as labelled.
- **Page-turn buttons:** on an Oasis, the top button turns to the next page and
  the bottom one goes back (in landscape, the right button is next and the left
  one is back). If you turn the screen to hold the Oasis in your other hand,
  the button that ends up on top or on the right still turns forward. To
  reverse them, turn on **Settings → Reading → Swap page buttons**; this
  doesn't affect remotes. The buttons also turn pages in the library, and in
  any list or sheet with pages, such as **Contents**.
- **Remotes:** Verso doesn't pair remotes itself, but it reads the ones paired
  with the Kindle. Amazon's **Kindle Click** works without any setup. With the
  **HID Passthrough** Kindle extension, a paired remote's page, arrow, volume,
  Enter and Space keys turn pages. To remap buttons, use the **Button Mapper**
  extension (1.6.0 or later), and map them to *Next page* and *Previous page*
  on its **Auto** tab. Mappings on its **Kindle** tab either don't reach Verso
  or follow your tap zones.
- **Page turn animation** (**Settings → Display**, off by default): when on,
  a page swipes in from the side as it turns. The setting is only on Kindles
  with a MediaTek chip: Paperwhite 5 and 6, Colorsoft, Basic 4 and 5, and the
  Scribes. Page turns that flash, such as chapter starts, pages with pictures
  and the periodic full refresh, don't animate. In dark mode, some Kindles play
  the animation and others, such as the Paperwhite 6, turn the page without
  it. The Colorsoft never animates dark pages.
- **Bookmark corner:** tapping the top-right corner adds or removes a bookmark
  on the page. You can turn this off in **Settings → Reading → Tap zones**.
- **Confirm before exiting** (**Settings → Advanced**, off by default): when on,
  Exit asks before leaving, and offers to stop the SSH server if it is running.
  When off, SSH keeps running after you exit.
- **Back pill:** after you jump somewhere (from Contents, Notes, the chapter
  arrows, the slider or a link), a `← Back to p. N` pill takes you back in one
  tap. It follows **Settings → Reading → Page numbers** and goes away once you
  turn pages again.

### Top Drawer

To open the **Top Drawer**, pull down from the top edge on Home, Library or
while reading. You can also tap the clock on Home or Library, or tap the top
center reading zone. The drawer covers the page without moving it. In portrait
it opens from the top; in landscape it occupies the right side. Tap outside or
swipe up to dismiss it. A child panel returns to the drawer first.

Home and Settings remain at opposite ends of the header. Home saves and closes
the open book through the normal recovery flow. Closing Settings restores the
drawer and its caller. The centered clock and battery appear only when readings
are available; the battery uses a fill icon without a numerical percentage.

Light and Warmth use the device's integer levels. Unsupported controls are
omitted. Moving Light to zero keeps Warmth. A horizontal slider drag controls
the light; an upward dismissal across it restores the level before that touch.

A new installation starts with **Dark mode**, **Orientation**, **Connections**
and **Refresh**. Refresh flashes the screen to clear ghosting. Other available
controls include the individual radios, Sleep, Exit and Report, with Animation
and Swap keys offered only on supported devices. Sync is offered while progress
sync is enabled. Older saved About shortcuts remain usable.

Connections opens the shared Wi-Fi, Bluetooth and SSH controls. Unknown readings
stay Unknown. Bluetooth keeps its last confirmed state while switching; a pending
shutdown can offer a request to keep it on. Wi-Fi directly controls the radio;
it does not change Automatic Wi-Fi. SSH waits for a joined network and a running
server can be stopped even if its startup prerequisites later disappear.
The drawer's Sync and Transfer shortcuts retain their disclosed integration limits;
File transfer opens its existing destination immediately below SSH in Connections,
followed by the separate Wi-Fi policy section. Automatic Wi-Fi uses the same saved
preference in Settings and grouped Connections; direct radio actions never change it.

Choose **Settings → Display & interface → Top Drawer** to edit Quick controls.
The master switch hides the widgets while retaining their order. Selected lists
show saved ranks and separate Remove, Move up and Move down controls; Available
lists offer Add. Add appends. Keep three to nine configured widgets. Unsupported
choices remain saved and count toward the limit, even when fewer widgets appear
in the drawer. The drawer shows all supported configured widgets together.

Each edit saves immediately. While Saving is shown, another mutation or leaving
the editor waits. A failed write keeps the confirmed configuration and offers
Retry. If storage durability is unknown, restart before editing again. The editor
pages complete rows only when they do not fit. Existing incompatible preferences
remain available for reading and are preserved for recovery; their editor writes
are deferred until they can be reconciled safely.

The drawer's **Orientation** panel shows three reading previews: choose another
edge to become the top. The outline stays still while the reading content turns.
The Orientation page in Settings keeps its existing controls. Oasis Kindles and the Kindle Scribe 2
also have **Auto-rotate**, which turns the screen to follow the way you hold
the Kindle. It has four choices:

  - **Off** (the default) keeps the screen the way the arrows set it.
  - **Portrait** keeps the screen tall and only turns it upside down. Use it
    to read lying on your side without the screen turning sideways.
  - **Landscape** keeps the screen wide and only turns it upside down.
  - **All** turns the screen to whichever side is up.

Choosing Portrait while the screen is wide, or Landscape while it is tall,
turns it at once.
Auto-rotate turns the screen while reading and on Home, Library, Stats and
Settings. It waits while the Kindle lies flat or while a menu, sheet or
keyboard is open. Choosing a reading preview turns Auto-rotate off. The drawer
closes after successful application; a failed save or rotation retains the panel
and reports the error. The widget reads **Portrait** or **Landscape** from the
current display direction when locked, and **Auto** for any enabled sensor policy.

**Automatic Wi-Fi** is on by default in **Settings → Connections → Wi-Fi
policy** and in grouped **Connections → Wi-Fi policy**. Eligible lookup requests and active services keep the radio available.
It turns off after 3 minutes without demand. Direct On with no demand starts the
same countdown. Direct Off cancels old requests and stops SSH and Wi-Fi transfer
before requesting radio Off; if a required stop cannot be confirmed, shutdown
is aborted and the actual state stays visible. A fresh eligible request can
reconnect later. Cached results and opening Settings or the drawer create no demand.
With Automatic off, lookups and SSH need an existing connection. Explicit Wi-Fi
transfer can turn the radio on for its session. Updates and dictionary downloads
remain unavailable in this development build.

If a confirmed enabled radio unexpectedly turns Off while eligible demand remains,
Automatic permits one recovery attempt. A joined readback revalidates the services;
interrupted SSH connections, sockets or uploads are not claimed to resume. If it
fails, or Wi-Fi is lost again before all affected demand and requests are released,
Verso cancels obsolete work and asks the actual service owners to clean up. Check
Wi-Fi before starting affected services again. Manual Off, sleep and exit take
precedence. Unknown readings, a disconnected router or a failed provider request
do not trigger radio cycling. Automatic Off permits no implicit recovery.

When you leave Verso, even through a crash, Wi-Fi goes back to how it was
before, unless that would cut off a running SSH server. Bluetooth stays on, but
a remote may disconnect for a moment when Wi-Fi turns off.

### Reader Menu, Contents, Search and Footnotes

Contents, Search results, long Footnotes, the Reader Font picker and the Page Layout
bar-content picker accept horizontal and vertical swipes by default. Swipe left or up
for the next collection page, right or down for the previous one. Swipes stop at the
ends. These list and panel gestures do not change document page-turn gestures.
The pagination swipe preference is shared across these panels; its Settings control
will be integrated separately. Search keeps the keyboard modal, and swiping outside
a Footnote does not page the note or the book.

- **Reader Menu:** a headerless panel covers the bottom of the page in portrait
  and the right side in landscape. It shows the chapter, progress (using your
  **Page numbers** setting), bookmark ribbon, chapter arrows and slider. The tools
  are **Contents**, **Notes**, **Text** and **Layout**. **Search** sits beside the
  bookmark in the chapter header when the document supports it. Fixed-layout books
  offer **View** in place of Text; comics omit Search and Contents. Tap outside
  to resume reading at the same place. Use the Top Drawer to close the book.
  Tap the outlined number to enter a Screen page (a document page for PDF/comic).
  Book labels appear separately and never change what the numeric entry addresses.
  Enter a whole number within the displayed range; after a layout change, enter it
  again. Tap outside once to dismiss the keyboard, then again to close the menu.
  The slider updates its number immediately and opens the page after you stop moving
  for a quarter second. A failed jump leaves the current page visible.
  After exploring by number, slider, Contents or an internal link, the menu offers
  **Return** to the first place you left. It keeps that place through further jumps,
  page turns, text changes and rotation. Return resolves the same passage in the new
  layout; a failed Return keeps it for retry. Its independent X discards the place
  without moving. The row is absent when there is no Return position.
- **Contents:** the document’s outline is indented by level and split into pages
  of complete rows. It opens around your current chapter, with that chapter’s
  ancestors expanded. Tap a parent title to open or fold its children. A parent
  that also has a destination has a separate page-and-arrow target at the right;
  tap it to go there. Tap a leaf row to open its passage. Folding a section never
  moves the reading page. A folded section containing your current chapter shows
  “Now reading” beneath its title. Long titles wrap without reducing their size.
  Entry numbers follow **Settings → Reading → Page numbers**. While the document
  resolves its outline or new page numbers, the view shows a loading or updating
  message. A failed outline can be retried; a failed destination keeps Contents open.
  X closes Contents at the same reading position. Unsupported documents have no
  Contents action, and Verso does not add placeholder chapters.
  The footer counts pages of entries. Its arrows stop at either end. Two or three
  pages use dots; four or more show a counter you can tap to open navigation.
  Drag the slider, or tap the outlined number and enter a list page. The slider
  waits until you stop moving for a quarter second. Return goes to the list page
  where you opened navigation. Tap outside once to discard an unconfirmed number,
  then again to close navigation. Closing navigation keeps the latest list page.
- **Search in book:** type a word or phrase, then use the keyboard’s **Search**
  key. Editing the field keeps the previous results until you submit. The clear
  button empties the draft and keeps the keyboard open. Empty drafts
  are ignored. Results arrive as they are found, with supplied chapter and page
  references above the matching text. Their footer has its own list pagination.
  Search keeps at most 500 results. “500+ results · limit reached” means the count
  is a lower bound; it is not the exact number of matches in the whole book.
  A search without Latin accents also finds accented words, so “cafe” finds “café”;
  including accents requires that spelling. Vowel signs in Thai and Indian scripts
  always count. Search retains the document engine’s matching rules; image-only
  PDFs and comics have no text Search.
  Tap a result to visit its passage. The bottom search bar shows the selected hit,
  with Previous and Next stopping at the ends. A normal page turn does not change
  the selected hit. Tap its query to return to Results; X there returns to your
  current reading context and keeps the search session. Tap the exposed reading
  page or **Fold** to tuck the bar away. It also folds when it would cover the hit.
  **Show search** in the configured bottom bar brings it back. With that bar off,
  an edge handle appears only when it fits outside the text; otherwise reopen
  Search from Reader Menu. A manual unfold keeps the current hit’s bar open.
  **Return** restores the passage where the session began, including after text
  changes or rotation, and ends the session only after it is shown. **Close** ends
  at the current passage. Failed navigation retains the session for retry. Partial
  failed searches keep their results; tap the incomplete status for recovery.
- **Footnotes and links:** a document-resolved footnote opens in a sheet over the
  unchanged reading page. The sheet fits its text up to 55% of the screen, above
  or below the marker so the marker stays visible. Long notes have whole-line
  pages. Tap outside to dismiss it without turning the reading page. There is no
  generic Close or Back button. **Go to note** opens the full passage and closes
  the sheet when navigation succeeds; Reader Menu’s **Return** brings you back.
  Other internal links navigate directly. Links inside the preview are shown as
  note text; use Go to note for the document’s own navigation.
- **Image viewer:** long-press a diagram, illustration or inline SVG to open it
  full screen. Tiny inline icons fall through to text selection; tapping a linked
  image follows its link. Meaningful blank margins are trimmed on opening.
  The Restore icon brings them back; the Trim icon removes them again.
  A brief notice confirms an explicit margin change. The controls keep
  their places even when trimming is unavailable. **Fit** fits the whole shown
  image; **−** and **+** step through Fit, 1.5×, 2×, 3× and 4×. **Rotate** toggles
  a 90° turn. Drag to pan once on release. Tap the viewport to hide or show all
  controls, including Close. Portrait uses a bottom toolbar; landscape uses a
  right rail. Orientation changes retain the image state. Close returns to the
  same reading context without creating a Return origin.
- **End of book:** turning to the last page marks the book **Finished**.
  Tapping forward once more opens the **Finished** sheet. Read next offers up to
  two books, preferring later explicitly numbered books in the same series,
  then the same authors, physical folder and Library. Unread, Reading and
  rereading books can qualify, including books removed from Home. Finished,
  DNF, unavailable and unverifiable books are excluded. Tap a card to open it.
  Series and Author appear when their collections contain another eligible book;
  Library opens the root. These visits preserve your ordinary Library preferences.
  Checking a large or incomplete Library can produce partial results. An empty
  list normally says “No books to recommend right now.” The all-finished message
  requires a complete, verified Library with every book Finished.
  **Mark unfinished** keeps your place. Dismissing the sheet keeps Finished status.
  Home, cards and Library shortcuts wait for required saves. A failure retains
  the book and exact destination with **Stay in book** and **Retry saving**.


### Leaving notes out of progress

Verso Redesign keeps all pages in progress, page numbering and page turns.
The upstream exclusion controls are deferred pending scoped product review.
Existing global and per-book choices and excluded-section records are retained;
this build does not apply or prune them.

---

## 4. Typography and page layout

Typography and layout settings are **global**: they apply to every book, so
books reopen instantly.

- **Text:** open it with **Text** in the Reader Menu. A live preview sits above the sheet, which has two tabs,
  **Text** and **Format**; tap or swipe to switch between them. On a book with
  several sections the preview takes a fraction of a second. Page numbers and
  page counts in the bars are hidden while you try settings. When you close the
  sheet, Verso finishes laying out the whole book in the background and the
  numbers come back. Turning a page before it finishes waits for it.
  In the Reader, select Contrast, Weight, Line spacing or Font size to activate
  the fixed `−` / value / `+` control below the settings. It starts disabled each
  time you open Text. The picker replaces the Text panel in place, opens on the
  current font's page and stays open when you choose a font. Tap the exposed
  reading page to return to Text; tap outside Text again to return to reading.
  Expanded font pagination and its keyboard dismiss one level at a time.
  Text, Format and Page layout are accessed from the Reader; setup shares the Bar content and Progress line controls and saves each change immediately.
  - **Text tab:**
    - **Font:** the bundled **Literata** (default), the Kindle's reading fonts,
      font packs from [Downloads](#downloads), and `.ttf` or `.otf` files you
      put in `/mnt/us/fonts/`. Fonts for other scripts appear only while a
      book in that language is open. These are the Kindle's fonts for Arabic,
      Hebrew, Indian scripts, Chinese, Japanese and Korean, and the fonts from
      the **Scripts** download. The Kindle's other fonts are left out of
      the list. To use one of them anyway, copy its file into `/mnt/us/fonts/`.
      **Publisher font** appears when the book has its own fonts.
    - **Size:** 6 to 48 pt. Above 24 pt, each tap changes the size by 2 pt.
    - **Weight:** 300 to 700, where 400 is regular. A font that doesn't have
      the chosen weight is drawn thicker or thinner.
    - **Line spacing:** 90 to 200%.
    - **Contrast:** makes the letters darker or lighter, without laying the
      book out again.
    - **Hyphenation**
    - **Book styles:** turn this off to ignore other publisher styling while
      keeping the formatting groups you choose below independent.
  - **Format tab:** Alignment and Paragraphs each have their own **Use book**
    switch. On follows the publisher's formatting for each element, including
    first paragraphs and quotations, even with Book styles off. The custom
    controls stay visible and disabled. Off restores your previous custom choices.
    Alignment offers **Left** or **Justify**, preserving centered and end-aligned
    elements. **Indent** and **Spaced** are independent: select either, both or
    neither. Custom Indent applies only when a paragraph follows another one;
    a first paragraph after a heading stays flush. Centered and end-aligned lines
    keep their axis. **Word spacing** ranges from 50 to 200% and is always enabled.
    Hold `−` or `+` to keep changing it. These Reader preferences apply globally.
  - **Use book margins** (on the Format tab, on by default): many books add page
    margins of their own on top of Verso's. Turn this off to remove them, so
    that only the margins you set in **Layout** apply. Margins the book puts on
    individual parts, such as quotations, stay. This switch controls publisher
    body margin and padding independently of Book styles and the two Use book
    groups. It does not change your Page Layout margins or their Reset.
- **Page view**, for PDFs and comics: open it from the Reader Menu. Verso
  remembers it for each book.
  - **View:** *Page* fits the whole page on the screen. *Width* fills the
    screen's width and steps down the page in screen-high parts that overlap a
    little. *Columns* steps down the left half of the page, then the right
    half.
  - **Crop margins** trims blank margins automatically.
  - **Contrast**, from `-3` to `+5`.
- **Layout:** open it with **Layout** in the Reader Menu. It's a full-screen editor.
  - **Top bar** (off by default) and **Bottom bar** (on by default, showing the
    chapter title, page / total and percent) each have three slots: left,
    centre and right. Tap any slot to choose what goes there (such as chapter
    or book title, pages or time left, percent, clock or battery) or *Nothing*.
    In Reader, open **Bar content**, select a slot, then use the content
    selector. Its picker returns to Bar content after a choice; Back returns
    to Page layout. The shared draft applies when you tap the Page layout X.
    Rotation keeps that draft without applying it.
    *Book page* shows the publisher's page numbers, which don't change with
    your font settings. Only some EPUBs have them. In a book without them,
    *Book page* shows screen pages instead. The bar items stay independent of **Page numbers**, so
    you can still show screen pages, book pages, or both in the bars. Time
    left starts from a typical reading speed and is marked with *~* until
    Verso has timed a few pages of your reading. After that, it uses your own
    speed, and carries it over to the next books you open.
  - **Progress line:** switch it on or off independently of bar content; choose
    *Top* or *Bottom* (default), with optional
    **Chapter marks**. Switching it off remembers its position and marks.
    The Bar content master switch remembers the last visible bars and
    restores the bottom bar when no visible set has been saved. It runs in a thin strip between the text and that edge's
    bar, or on its own when the bar is off. The bars sit close to the screen
    edge, so they take little room from the text.
  - **Margins:** Side (default 3 mm), Top (default 2 mm) and Bottom (default
    2 mm), each from 2 to 20 mm. Side is selected whenever you open the tool.
    **Reset** brings back only these three defaults. The side
    margin is the same in portrait and landscape, so in landscape a wider side
    margin gives shorter lines. PDFs and comics ignore text margins,
    leaving space only for enabled bars and the progress line.
- **Page numbers** (**Settings → Reading → Page numbers**) chooses whether
  Contents, Reader Menu, Notes, Search and Return show *Screen pages* (default)
  or supplied *Book page* labels. Book labels keep Roman numerals, prefixes and
  ranges. Missing labels explicitly show **Screen p. N**. A Book page bar slot
  always shows Book metadata or that fallback; a Page / total slot stays numeric.
  Percent follows text before the presented page's start, so it can change slightly
  after reflow even when the same passage remains on screen. PDF/comic numeric
  navigation uses original document pages, independently of crop parts or columns.
- **Full page refresh** (**Settings → Display & interface → Full page refresh**) sets how
  often the whole screen flashes as you turn pages, which clears ghosting:
  *Every page*, *Every 6*, *Every 12* or *Never* (default). Chapter starts and
  images always flash, and when you flip pages quickly, the regular flashes
  wait until you stop. Dark mode has its own refresh settings, described under
  **Display** in section 11.
- **Text shaping** (**Settings → Reading**) takes effect the next time you
  open a book:
  - *Light* (default): even letter spacing, without ligatures. Books in
    Arabic, Hebrew, Indic, Thai and similar scripts are shaped with *Full*
    anyway, because they can't be read without it.
  - *Full*: ligatures (such as “fi”) and scripts such as Arabic and Indic, with
    full complex-script shaping.
  - *FreeType*: simpler shaping; spacing may be rougher.
- **Hanging punctuation** (**Settings → Reading**, on by default) lets
  punctuation at the end of a line sit in the margin. It also takes effect the
  next time you open a book.

---

## 5. Highlights, notes, bookmarks and export

Long-press one word and release to open its dictionary card. For a passage,
long-press and drag across the text. The passage action bar offers Search,
Extend, Note, Highlight, Dict, Wiki and Translate. It docks above or below the
page; in landscape it uses a side panel when that leaves the selection clear.
Drag either handle to adjust the range. A tap outside clears the selection
without turning the page or opening a link.

Extend provides Previous and Next buttons to continue a selection across pages.
Done returns to the passage actions. Cancel restores the range and page from
before Extend. Neither action saves a highlight.

Highlight saves the selection once. Selecting an identical saved range creates
no duplicate. A saved highlight uses a light gray fill; overlapping highlights
use one darker level. Existing underline, strikethrough and color metadata are
preserved, including when editing a note. Notes and passage actions do not add
style or color pickers. The dictionary card and Settings retain their existing
style choices. PDF and comic pages support bookmarks, but not text selection
or highlighting in this reader.

Tap a highlight to open its details. When several overlap, choose one from the
Highlight Picker. Reader Menu → Notes lists highlights and bookmarks in document
order. All, Highlights and Bookmarks filter the collection. Rows show available
location information, quotations and attached-note previews. The overflow menu beside Close offers Import and Export. Portrait filters sit at
the bottom; landscape filters sit in the right rail beside the collection. Body swipes follow the shared
Horizontal, Vertical or Both preference. Detail content uses its paging buttons.

Details provide Remove, Add note or Edit note, and Go to passage or Go to page.
Missing destinations disable Go to while the quotation and note remain available.
An actual jump offers Return to the reading origin. Remove asks before deleting
a highlight or a bookmark with a note. Delete note removes only the attached
note. The page corner and Reader Menu ribbon add or remove a bookmark; if several
bookmarks share the page, the ribbon keeps the existing all-on-page behavior.

The fullscreen note editor has an explicit Save button above the keyboard.
Return inserts a newline. Notes accept up to 4,000 Unicode characters, including
line breaks. Tap outside the keyboard to hide it, then tap the writing area to
resume. Sleep retains the draft. Closing a changed draft asks whether to discard
it. A new blank note cannot be saved; clearing an existing note asks before
removing its text. A note started from a selection creates its highlight only
when saving succeeds. Failed saves keep the draft and offer Retry saving; the
editor, selection and saved collection do not report success before that write
is acknowledged.

Import previews a KOReader metadata file before confirmation. New entries,
eligible legacy style updates and skipped entries are counted separately;
unresolved highlights can be imported without a destination, while unresolved
bookmarks are skipped. Edited or deleted imports are protected. This is one-way
import, with no writes to the KOReader sidecar.

Export writes a Markdown file in Verso's data directory under
`exports/<Title> (<id>).md`. The result shows the full output path. Entries retain
style/color information and available current-layout page labels. The Wi-Fi
transfer web app also provides highlight downloads for one book or all books.

---

## 6. Dictionaries, Wikipedia and Translate

The lookup card has three tabs: **Dictionary**, **Wikipedia** and
**Translate**. The Dictionary tab works offline; you can download free
dictionaries straight from Verso or add your own **StarDict** files.

### Installing dictionaries

This development build keeps network dictionary catalogs and pack jobs unavailable.
Get dictionaries explains the restriction. Your own StarDict files, local sets,
folders, word forms and rescans remain usable.

- **Get dictionaries:** open **Settings → Dictionaries & translation → Get
  dictionaries**, or go there from **Manage dictionaries**. It lists free packs
  (Wiktionary, WordNet, Webster's 1913 and Moby Thesaurus, plus Chinese–English
  (CC-CEDICT), Vietnamese–English and Thai–English), with your books'
  languages first. You can search for a language by its English or native name.
  Packs download in the background and pick up where they left off if
  interrupted. They unpack into `/mnt/us/verso/dictionaries/` and are ready the
  next time you look a word up.
- **Your own StarDict files:** Verso reads `.ifo`, `.idx` and `.dict` files
  (with an optional `.syn`), plain or gzipped, with plain-text, HTML, XDXF or
  Pango entries. Put unpacked dictionary folders in
  `/mnt/us/verso/data/dictionaries/`, or upload `.zip`, `.tar.gz` or `.tar.bz2`
  archives (or loose files) in the **Dictionaries** tab of the Wi-Fi transfer
  web app. Verso also uses KOReader's dictionaries in
  `/mnt/us/koreader/data/dict`. Add or remove folders in **Dictionaries →
  Folders**, and tap **Rescan** after copying files over USB.

### Sets, languages and word forms

Open **Settings → Dictionaries & translation → Dictionaries**, or **Manage
dictionaries** from any lookup, to turn dictionaries on and off and put them in
order. You can also create **sets** of dictionaries for particular languages
and assign language codes. Each set has independent switches and lookup order;
the installed files are shared. Turning a dictionary on appends it after the
enabled dictionaries. Default can be renamed, but cannot be deleted or assigned
languages. A new custom set starts with every known dictionary off. Deleting a
set keeps its dictionary files.

When you assign codes already owned by another set, Verso asks you to review
all transfers together. Cancel keeps the assignments. **Installed dictionaries**
shows actual resources and locations independently of these switches. Missing
files retain their preferences until you confirm **Forget dictionary**, which
removes those preferences from every set. **Folders** changes where Verso watches;
removing a folder does not delete files. **Rescan dictionaries** reconciles the
resources without resetting existing order or flags. **Word forms** has its own
entry under Dictionaries & translation.

To pick the set for a lookup, Verso tries these in
order: the set you chose for the book, the book's detected language, the
script of the word, and finally **Default**.

Verso matches inflected words (such as *ran* or *mice*) to their dictionary
headwords automatically:

- **English:** built-in rules, plus WordNet 3.0's list of irregular forms.
- **Russian:** the OpenCorpora pack from [Downloads](#downloads), which handles
  `ё`/`е` and stress marks.
- **Arabic and Hebrew:** vowel marks are ignored, so fully vocalized text
  matches plain dictionary entries.
- **German, Dutch, Scandinavian languages, Afrikaans and Finnish:** an
  unlisted compound such as *Lebensversicherung* is split into its parts,
  shown under "Parts of" in the card.
- **Other languages:** copy **Hunspell** `.aff` and `.dic` files, in UTF-8 or
  ISO-8859-1, into `/mnt/us/verso/data/hunspell/` or one subfolder below it.
  Name them by language, for example `de_DE.aff` and `de_DE.dic`. Each file
  can be up to 16 MiB.

### Using the lookup card

Tap the query or edit icon in the card header to edit it, then submit **Look up**.
Typing does not change the result. Tapping outside the editor discards its draft.
Translation passages wrap in the editor and keep their paragraph breaks.

The arrows beside the dictionary name switch matching dictionaries; the pager
below the definition changes pages within that definition. Tap the whole dictionary
name to choose a dictionary or set. Pickers show the current choice and return to
the lookup when you choose an option. Unavailable resources lead to the existing
dictionary management screens.

Tap a supported word in a definition to look it up in the same card. The curved
undo control or an outside tap returns one visit, retaining its dictionary, tab and
content position. History is limited to 24 visits and is discarded with the card.
An outside tap first dismisses a picker, editor or expanded pager; at the root it
closes lookup. These gestures do not turn the book's page.

The shared toolbar keeps Search, Extend, Note and Highlight attached to the original
book selection. Those actions remain visible but disabled for nested or edited queries. Lookup never
moves that selection or reflows the book to make room.

The card first opens expanded. The portrait size control switches between compact
and expanded cards; landscape uses a full-height side card. The existing
**Settings → Dictionaries & translation → Lookup position** choice starts at
**Fixed**, which places the card at the bottom in portrait and right in
landscape. **Adaptive** uses top or left when
that keeps the selection and handle targets clear. If neither edge is clear, the
default bottom or right placement remains. Orientation changes retain the lookup
context and original document range; active editing waits until the keyboard closes.
Swipes starting in paginated content or a picker page that collection, with the
same horizontal/vertical preference as other collection lists.

### Wikipedia and Translate

A new lookup request sends the word or passage to its provider. If it fails,
tap **Retry**. With Automatic Wi-Fi on, the request can activate the radio;
with it off, a joined connection is required. Showing a cached result creates
no demand. After Manual Off cancels a request, Retry starts a fresh request.

- **Wikipedia** opens the article when there's a clear match, and otherwise
  lists the results; **Other matches** switches between them. It searches in
  the book's language, or in English if that's unknown, and remembers the
  language you pick for each book. It takes up to 300 characters, while
  dictionaries take any length.
- **Translate** uses Google Translate, for up to 4,000 characters. It can use
  **DeepL** instead if you add a DeepL Free or Pro API key in **Settings →
  Dictionaries & translation → Translation provider & key**. Keys ending in `:fx` use DeepL Free. When DeepL
  doesn't support a language, or the key is empty, Verso uses Google instead,
  and the line under the translation says why. The **Provider** selector beside
  **From** and **To** switches the saved provider and translates again. The language
  controls show codes such as EN and VI; their pickers show full language names.
  Auto shows a detected code only after a service has detected it. Saving a
  DeepL key does not verify the connection. The first time, Translate asks which language to
  translate into; it detects the source language itself. Google may refuse some
  shared or VPN connections, saying it's busy.

Translation settings shows key presence and the Free/Pro tier without displaying
the saved key. Switching to Google retains the DeepL key and target language.
Add or Replace opens a blank, obscured draft with Save and Cancel. Cancel,
dismissal and sleep clear the draft. Remove asks for confirmation and keeps the
selected provider. Saved means stored; saving does not contact DeepL to verify
the key. Keys remain in the existing local settings storage; review the device
and Transfer access before sharing it. POSIX storage uses private file permissions where
supported; FAT storage does not provide the same protection. This is plaintext storage.
If a save outcome is unknown, restart before editing credentials again.

---

## 7. Wi-Fi transfer web app

Start it from the **Transfer** (`⇄`) icon on Home or Library, from **Top
Drawer → Connections → File transfer**, or from **Settings → Connections → File
transfer**. The standalone Transfer shortcut retains its current integration gate.

On a phone or computer on the same Wi-Fi network, scan the **QR code** on the
Kindle's screen to sign straight in, or open **`http://verso.local`** (or the
IP address shown) in a browser and enter the **4-digit pairing code**.

Verso turns Wi-Fi on if needed; if it turned Wi-Fi on itself, it turns it off
again afterwards (right away when Automatic Wi-Fi is off, or after 3 minutes
when it's on). Transfer stops when you tap **Done**, when the Kindle sleeps,
when you exit to connect over USB, or after 10 minutes without activity.

- **Books:** drag and drop EPUB, FB2, PDF, CBZ, CBT, Markdown or text files
  into a writable Library folder, or make a new one with **+ New folder**.
  The library folder with the most books is chosen for you to start with. A plain FB2 or a text file can
  be at most 64 MB, and a text file the Library would hide (see **Text files**
  above) is refused with the reason. You can also search books
  (accents don't matter), download them or delete them. Uploading the same name
  keeps both books, giving the new file a free numbered name.
- **Highlights:** download one book's saved highlights, bookmarks and notes as
  Markdown, or use **Download all (.zip)**. If some collections cannot be read,
  the download is named `verso-highlights-partial.zip` and the page reports how
  many books were exported and skipped. Source annotations stay unchanged.
  An archive that cannot be built is not offered as a download.
- **Dictionaries:** upload StarDict archives or loose files, and remove
  installed dictionaries. Verso rescans its dictionaries when you tap **Done**.
- **Files:** browse the folders available to this build, with available shortcuts to *Books*, *Fonts*,
  *Dictionaries*, *Exports*, *Sleep pictures*, *Reports* and *Everything*. You
  can upload, download, rename, move and delete files. Replacing an existing
  file requires **Replace**; rename and move never replace another file. System folders are
  hidden. App files and common jailbreak tools (KUAL, MRInstaller, usbnet and
  others) are read-only unless developer mode is on. Live application records
  stay read-only in Files even in developer mode. Fully exit Redesign before
  editing those records offline; Restart after a raw write cannot protect them
  from active reading and statistics writers.
  Files refuses replacing, moving or deleting Library-managed sources, their
  associated reading sidecars, and folders containing them. Use **Books** to
  delete an indexed book or the on-device Library to move it. Ordinary
  unrelated files and dictionary resources remain available. A folder used by an upload cannot be moved or deleted until that
  upload finishes or Transfer stops. Changed source identity requires a fresh
  selection. Deleting an ordinary library folder or a KOReader folder asks you
  to confirm twice.
- **Translate:** choose the service or remove a saved DeepL key. Enter new keys
  on the device. Computer key entry is unavailable because Transfer uses
  unencrypted HTTP; pairing does not protect content from network observers.
- **Sync:** inspect the saved profile and password presence. Edit the profile on
  the device; computer login entry is unavailable over HTTP. No saved key is shown.
- Settings archives, SSH trust files and raw logs cannot be retrieved through Files,
  including in Developer mode. All report downloads are currently unavailable;
  use USB for standard reports and optional reviewed additional context. Convenient
  authenticated report retrieval remains required; see [diagnostics](diagnostics.md).

The computer layout has a sidebar; on phones, open **Sections** to choose
among the six destinations. **Cancel current upload** stops the current request
and lets the remaining queue continue. Sending 100% of the bytes still requires
the device to finish processing before the page reports success.

If an upload says it was published but storage sync failed, the destination file
is kept and its durability is uncertain. New uploads pause for that Transfer
session. Inspect or download the destination before deciding whether another
upload is needed, then tap **Done** and reopen Transfer. A retry in the same
session is refused even after reloading the page. If the connection drops without
a result, inspect the destination before trying again.

---

## 8. Importing from KOReader

KOReader imports only go one way, from KOReader to Verso. Verso never changes
KOReader's files.

- **When you open a book** (on by default; **Settings → Reading → Check
  KOReader progress**): if KOReader has saved a newer reading position on a
  different page, Verso offers **Go there** or **Stay here**. Tapping outside
  the offer keeps your place and dismisses it; that tap does not turn the page
  or open the Reader Menu.
- **Library progress** (**Settings → Library & Home → Import KOReader reading
  progress**) checks available watched folders and the current text-file filter.
  Its preview separates Ready, Unchanged and Need attention, including unavailable
  scope. Import uses a verified matching book, compatible native location and
  reading time from KOReader history; a copied file's modification time is not
  evidence of newer reading. Books open in Reader, Finished, rereading or DNF
  remain protected. Only consented positions change: annotations, reading status,
  recent/opened times, pins and reading statistics stay as they were. Cancellation
  keeps completed writes. Wait for the preview or import result before going Back
  or exiting Verso. During import, **Cancel remaining books** stops after the current
  book. Retry prepares a fresh preview. Source files stay intact.
  Sidecars without sufficient identity, time or version evidence need attention.
  Changed EPUB, FB2 and text-file locations also need attention: Library import
  cannot safely verify their exact document locations. Their saved Verso positions
  stay intact. PDF and comic imports retain their native page mapping.
- **One book:** open it and choose **Reader Menu → Notes → Import from
  KOReader** to preview and import its highlights and bookmarks.

Importing is safe to run more than once: it won't duplicate anything already
imported, or bring back items you removed in Verso.

---

## 9. Syncing your reading position

Progress sync is Off by default. Open Settings → Reading → Progress sync, then
Server. Choose BookOrbit, KOReader or a custom server and save the profile.
Username and password edits stay in the draft until Save. A changed server or
account requires a new password. Saving stores the profile without testing it
or enabling Sync. Test connection also works while Off and uploads no progress.

Turn Sync On to use the saved profile. Previously opened books require a separate
historical-upload decision for the displayed account. Cancel keeps their positions
local; new reading can still sync while On. Checking and sending can independently
be Automatic or Manual. Sync now sends pending positions and checks the open book.
Off cancels requests and keeps unsent progress. Already completed uploads remain
on the server.

A redirect to another origin pauses before sending credentials there. Trust permits
future credential transmission to that exact origin for the saved account. Every
new host or port needs a separate decision. Cancel keeps it untrusted. Server →
Forget trusted redirects revokes saved destinations. Replacing or removing the
password also revokes them. Explicit HTTP servers display an unencrypted-connection
warning; Sync never silently downgrades an HTTPS connection.

A different remote position opens a decision or waits behind Reading position
available. The time labels say what each source reports; they do not prove reading
order. Stay here leaves both positions unchanged. Go there saves the new position
only after presenting it. A failed presentation offers Retry and keeps the original
place. Return is in the Reading Menu and keeps its origin through failed returns.

To send the local position you deliberately kept, leave the book open and choose
Settings → Reading → Progress sync → Sync now. If the open book conflicts with
the server, **Sync current position?** compares **This device** and **Server**.
**Cancel** keeps both positions and pending work. **Send** authorizes only the
reviewed book, position, account and observed server version. A changed position,
account or server record requires a fresh Sync now and confirmation. Automatic
sync never makes this choice for you. A pre-upload recheck cannot prevent every
concurrent server change because the protocol has no atomic compare-and-swap.

Work retained for an earlier account resumes only with that exact server/account.
Review retained data reads local queue information without connecting. Legacy data
with unknown ownership stays unassigned. To recover a position locally, turn Sync
Off, open its book, then choose Review retained data and Review retained positions
for the open book in Progress sync. Return to the Reader to choose Go there or Stay
here. The original queue remains intact; recovery neither enables Sync nor uploads
or reassigns it. Historical sync separately uses current saved local positions.

## 10. Updates, downloads and rollback

This development build disables official update and optional-module checks and
installation. Settings shows that restriction and preserves your preferences.
Downloads still shows locally recorded optional modules when their saved catalog
metadata is available. An unavailable catalog does not mean those modules are
uninstalled. The development-build restriction also prevents module removal.
Present but damaged or unsupported update records are kept for local recovery.
Verso does not treat them as a fresh installation. A failed notice acknowledgement
stays open so you can try OK again.

The release behavior below applies to builds with the native service available.
Closing an update offer means Later. Only byte downloads show a percentage;
verification and staging show their actual phase. Cancel waits for the worker to
acknowledge it and is unavailable once the staged record is being committed.
Downloaded or staged files are not confirmation of an installation. Verso saves
reading state before requesting a restart, and stays open if saving fails.

Verso checks for updates at `updates.verso-reader.app`, a mirror of the
GitHub Releases, over HTTPS. It checks when it starts and when the Kindle
wakes, at most every 6 hours, and only over Wi-Fi that is already on. You can
turn this off with **Settings → System & support → Updates → Check automatically**,
and check at any time with **Check for updates**.

With Automatic Wi-Fi, Verso also checks whenever Wi-Fi comes on for something
else. And if a day has passed since the last check when Verso starts or the
Kindle wakes, Verso turns Wi-Fi on itself to check. It does this at most once a
day, and not below 20% battery unless the Kindle is charging.

- **Safety checks:** every update is verified against Verso's built-in
  cryptographic signature (**minisign**) and SHA-256 checksums before anything
  is installed. Downloads need at least 20% battery (or a charger) and enough
  free space. They keep the Kindle awake while they run, and pick up where they
  left off if you retry.
- **Installing:** when an update is ready, the launcher replaces only the parts
  that changed. It keeps a journal as it goes, to recover interrupted file moves. This is not a guarantee against storage
  failure or power loss on every filesystem. It keeps the previous version in
  `/mnt/us/verso-redesign/update/previous/`
  and starts the new one on a 2-minute trial. If the new version crashes,
  hangs, or fails to start twice in a row across a power loss, the launcher
  **rolls back automatically** and tells you why.
- **If switching fails:** if the launcher can't finish switching versions at
  all (for example, because storage is full), Verso doesn't start. Instead,
  plain text on the screen says *Verso couldn't finish switching versions* for
  8 seconds, and a problem report is saved. Free some space or restart the
  Kindle and try again, or install Verso again from its zip or KPM package.
- **Release notes:** an update offer shows the release notes, split into pages
  when they're long (swipe, or use ‹ and ›). The first time Verso opens after
  an update, **What’s new** shows the notes for up to five versions since the
  one you had. **Settings → System & support → Updates → What’s new** shows the
  current version's notes again.
- **Go back:** **Settings → System & support → Updates → Go back** undoes the last
  application update when eligible previous files and launcher support exist.
  It does not restore an earlier copy of settings, annotations or reading data.
  After a module change, Go back is hidden until the next application update.
- **Highlight styles after going back:** if you go back to a version from
  before highlight styles and colours, its books show underlines,
  strikethroughs and coloured highlights as plain highlights. In a book
  with such a highlight, that version can't save new highlights, notes or
  bookmarks until you update again.

An earlier staged, trial or recovery operation is kept rather than replaced by a
new download. If cleanup cannot be confirmed, Verso explains that an update may
still be pending and asks you to review the staged files locally before restarting.
Other downloads and permanent reports are not part of that cleanup.

### Downloads

**Settings → System & support → Downloads** shows the native optional-module
inventory, with a separate **Check for downloads** action. Module changes retain
the native version and restart requirements. **Get dictionaries** opens the
shared pack catalog; dictionary packs do not share the optional-module restart
rule. Font and word-form entry points return to their caller.


When available, Downloads lists optional extras that updates then keep up to date:

- Russian word forms
- serif fonts: Charis, Source Serif 4, EB Garamond and Libron
- Atkinson Hyperlegible
- **Scripts** fonts for Thai, Armenian, Georgian, Khmer, Myanmar, Ethiopic,
  Sinhala, Gurmukhi and Odia. Arabic, Hebrew, Indic and CJK text already uses
  the Kindle's own fonts, in the interface, the lookup card and books.

When Verso is up to date, it also offers these downloads right where they're
needed:

- **More fonts…** at the end of the font list in Text;
- Russian word forms, shown as *Not installed* with their size, in
  **Dictionaries → Word forms**;
- **Download**, when a Russian lookup finds nothing.

**Install** and **Remove** restart Verso to Home, keeping your place in the
book, and use the same safety checks and rollback as an update. Installing a
download requires the latest version of Verso. Removing one doesn't need Wi-Fi;
its files are cleaned up at the next update or download.

After fonts change, books are laid out again: recent books in the background,
and others the next time you open them.

---

## 11. Settings, sleep screen and problem reports

**Settings** opens from Home, Library or the Top Drawer. Its six categories are
**Reading**, **Library & Home**, **Display & interface**, **Dictionaries &
translation**, **Connections**, and **System & support**. Close returns to the
caller, including the invoking Top Drawer. Back on a child page returns one level.
Lists use whole rows and shared pagination in either orientation.

**Search** finds setting names and related words, using the same available
controls as their pages. A result opens its owning page with the row marked;
Back keeps the query and result page. Reader Text, Format and Page layout editors
are accessed in the Reader and do not appear in Settings search.

**Reading controls** has Standard, Left-handed and Halves tap zones, a preview,
and the bookmark gesture. Page-button swapping appears only on devices with
page buttons. The centered top and bottom regions open their menus; other
eligible taps follow the preset. Turning off the corner gesture keeps saved
bookmarks and their Notes access.

**Highlight defaults** chooses Highlight, Underline or Strikethrough for future
highlights. Existing annotations keep their style. Color choices appear only on
color screens; choosing a style on grayscale preserves the stored color.

Text shaping and Hanging punctuation apply when you next open a book. Rotation
of the current book keeps its original typography snapshot. Page numbers changes
displayed references without moving the reading position or changing numeric jumps.

**Text files**, in Library & Home, starts with inclusion On and a 50 KB minimum.
Edits remain drafts until **Save & rescan**; Back discards them. The minimum is an
integer from 0 to 100,000 KB, inclusive, with 1 KB = 1,024 bytes. Zero removes only
the size cutoff. README, LICENSE-like names and My Clippings remain excluded.
Filtering removes listings, keeping files, identity, positions, notes and pins for
reappearance. A failed rescan keeps saved preferences and offers Retry.

Display preferences use the same native owners:

- **Display & interface** links to orientation, screen refresh, [Sleep screen](#sleep-screen),
  the interface font, **Dark mode**, [Top Drawer](#top-drawer) and keyboard layouts. Text sheets never
  flash in dark mode, which has its own page, with an on/off switch and these settings:
  - **Preset:** *Fewer flashes*, *Balanced* (default) or *Less ghosting*. *Less
    ghosting* gives cleaner page updates, with more flicker, on screens that
    support it. A preset sets the next three rows; if you change them yourself,
    the preset shows *Custom*.
  - **Full refresh:** *As light* (light cadence only, retaining separate chapter and picture policies), *Every
    6*, *Every 12*, *Every 24* or *Never*.
  - **Flash chapter starts** (off by default).
  - **Pictures and covers:** *No flash*, *Changed area* (default) or *Full
    flash*.
- **Interface font** (in Display & interface) replaces Inter, the font of
  buttons, labels, rows and the keyboard, with any font you can pick for
  reading, including the Kindle's reading fonts. Titles and the dictionary stay in
  Literata. The whole interface redraws at once, with one full refresh, and
  an open book keeps its page. Verso scales the font so its capitals are as
  tall as Inter's, so nothing moves. Letters the font lacks still draw, from
  Inter. If the font's file is gone, for example after you remove a font
  pack, Verso uses Inter and the row says so. It uses your font again when the
  file comes back. Thin fonts can be hard to read at small sizes on e-ink.
- **Screen refresh** controls light-mode cadence: Every page, Every 6, Every 12,
  or Never (default). Never disables only the page counter; chapters and pictures
  retain their native flash behavior. Page turn animation defaults Off and appears
  only on capable displays. It also needs a qualifying full-screen update with light
  rendering or engaged driver night mode. Rapid turns skip animation; software-flipped
  dark rendering cannot animate.
- **Orientation** offers four manual orientations. Every manual choice disables
  Auto-rotate, including the current orientation. Supported motion sensors expose
  Auto-rotate Off, Portrait, Landscape and All; Off retains the current orientation.
- **Keyboard layouts** exposes English, German, Danish, Norwegian, Swedish,
  Russian and Ukrainian. English alone is the default; the last enabled layout
  cannot be switched off. The globe appears with multiple enabled layouts.
- **Pagination swipe**, under Display & interface, offers Horizontal, Vertical
  or Both (default) for paginated lists and panels. Reader page turns, Calendar
  months and Web scrolling keep their own gestures.
- **Connections** groups Wi-Fi, supported Bluetooth and SSH under Radios &
  services, followed immediately by File transfer. Automatic Wi-Fi stays separate
  under Wi-Fi policy; the grouped Drawer exposes the same saved preference.
  SSH is the fork-owned Dropbear with `sftp-server`, on port 2222, using key-only
  login and explicitly provisioned keys in `/mnt/us/verso-redesign/ssh/authorized_keys`.
  The row shows its actual advertised endpoint. Turning Wi-Fi off stops dependent
  services first; turning it back on does not restart them.

**Developer mode:** tap the version line on **Updates & downloads** five times
to turn it on or off. It permits safe app-file edits in Wi-Fi transfer's Files
tab; raw reading state, annotations, statistics and other live records remain
read-only while Redesign runs. It also adds a **Developer** destination under System & support with **Keep awake**. Keep
awake stops idle sleep, the power button and the sleep cover from putting the
Kindle to sleep, until the Kindle restarts or you turn Keep awake or developer
mode off.

### About this Kindle

**Settings → System & support → About this Kindle** shows what the Kindle is and what it
is using now, so a problem report can carry real numbers. On a Kobo or a
Tolino, the page is called **About this Kobo** or **About this Tolino**. It
shows no firmware version there yet.

- **Device:** the model, the firmware version, the Verso version with its
  build, and the uptime since the Kindle last restarted (on older Kindles
  that is time awake, as their clock stops while asleep).
- **Resources:** **RAM free / total** is the memory still available to
  apps, then all the memory the Kindle has. **Verso RAM used** is how much
  of it Verso itself holds. **Storage free / total** is the space left for
  your books and files, then the size of that storage. The processor rows
  show how busy it is and how much of it Verso is using, and **Load** shows
  the load average. Where the kernel is too old to report available memory
  (the Paperwhite 2, Basic 1 and Voyage), Verso works out the free figure
  itself and marks it *(est.)*. Auto-refresh re-reads the memory, processor
  and load figures; storage is read when the page opens and when you tap
  **Refresh**.
- **Auto-refresh:** *Off* or *3s*. It starts Off every time the page opens,
  and again if you turn the screen. Verso does not remember it, because
  re-reading costs battery and a little screen wear, and the readings then
  include the cost of taking them. **Refresh** re-reads once.

The page shows no serial number, network details or account information, so
it is safe to photograph for a [problem report](#problem-reports).

An existing saved **About** tile in the [Top Drawer](#top-drawer) opens this page
over the screen you are on, such as an open book.

### Sleep screen

When the Kindle sleeps, it shows the cover of the book you're reading (or read
last), or the book's title. To use your own pictures, put PNG or JPEG files in
`/mnt/us/verso/sleep/`, without subfolders, over USB or through Wi-Fi
transfer's **Files → Sleep pictures**. Then open **Settings → Display & interface → Sleep
screen**:

- **Show:** *Book cover* (default), *Pictures*, or *Cover while reading*, which
  shows the cover if the Kindle goes to sleep in a book, and a picture
  otherwise.
- **Cover fit:** Fit (default) keeps the complete cover; Fill scales it
  proportionally and crops the center. It is independent of Picture fit.
- **Picture order:** *Shuffle* (default), which shows every picture once before any
  repeats, or *In order*, by file name.
- **Picture fit:** *Fill* (default), which crops a picture to fill the screen, or
  *Fit*, which shows the whole picture.
- **Background:** what shows through the transparent parts of a PNG, and in the
  bars around a fitted picture: *Transparent* (default, leaving the screen you
  were on visible behind it in light or dark mode), *White* or *Black*.

Only controls relevant to the selected mode are shown; hidden values are retained.
Pictures fall back to the book cover using its independent Cover fit when none
are ready. Preparing, Ready and skipped counts follow Background. A
picture is skipped when it is damaged, in another format, more than 8,192
pixels on a side, or larger than 25 megapixels (16 megapixels on Kindles with
512 MB of memory).

If your Kindle has a passcode, waking it shows the Kindle's own passcode
screen over its own lock screen, the same as without Verso. After you enter
the passcode, Verso comes back to the book or page you were on, usually within
a second.

### Problem reports

Use **Settings → System & support → Create problem report**, the existing Drawer
Report action, or **KUAL → Verso → Create problem report** if Verso cannot start.
Redesign writes `report-<date>-<time>.txt` under `/mnt/us/verso-redesign/reports/`;
unexpected exits also create `crash-*.txt`. Original Verso uses `/mnt/us/verso/reports/`.
Home shows **Crash report** in the clock area when an unseen local crash report
exists. Open it and choose **Close report** to acknowledge it; a failed
acknowledgement keeps the notice available for retry. **Later** leaves the notice
unread. Acknowledging never removes
the report. Creating a problem report is a separate action.

Copy a standard report over USB and attach it through your existing support workflow.
For a diagnostic copy over Wi-Fi, open **Wi-Fi transfer → Files → Reports**.
Each download projects recognized events from the selected problem/crash report;
legacy text, unknown explanations and optional attachments may be omitted.
The browser receives the complete copy before starting its download. Original
reports stay unchanged, including when preparation or downloading fails.
No additional raw-log/privacy-review step is required for an ordinary standard report.

Reports retain bounded ordered timestamps, session/performance information, actionable
storage/network/worker causes, crash/recovery and hardware diagnostics. Arbitrary log
payloads and private settings stay local. For exceptional cases, the optional
[USB/offline selected-context procedure](diagnostics.md) preserves unrecognized
explanations, panic and module/symbol details with local review, exact preview and
explicit export. It installs nothing and sends nothing automatically. Its path and
recovery limits matter: current/previous logs can rotate, runtime `/tmp` is not USB
storage, and missing historical evidence cannot be recreated.

Report generation preserves existing historical reports without automatic pruning;
frequent crashes/reports can consume space. See the [retention and retrieval
limits](diagnostics.md#storage-and-retrieval-limits). Unrecognized formats,
raw logs and optional diagnostic attachments still require USB/offline local
review. Reports outside the isolated fork remain a storage-discovery parity gate.

---

## 12. Known limitations

- **Text files and KOReader:** KOReader lays a `.txt` out as preformatted text, so
  its reading position can't be matched in Verso. Verso doesn't offer or import
  KOReader progress for text files. FB2 books are matched like EPUBs.
- **PDFs and comics:** PDFs don't support text selection, highlights or
  dictionary lookup. Comics and manga always turn pages left to right, so
  right-to-left manga isn't supported yet.
- **Right-to-left text files:** an Arabic or Hebrew `.txt` book must be saved
  as UTF-8 or UTF-16. Older Arabic and Hebrew encodings aren't recognised in
  text files.
- **Wi-Fi transfer** uses plain HTTP on your local network and is protected
  only by the pairing code, so use it only on networks you trust.

### Desktop writer ownership and direct Open

Only one Redesign application may use a data namespace at a time. A second
launch refuses startup until the first application has fully exited, including
its pending save and shutdown work. If storage cannot establish writer ownership,
startup also refuses. A leftover lock file does not mean a process is still alive.
Do not edit application JSON externally while Redesign is running.

Direct desktop Open requires a unique, available Library entry whose stored
fingerprint matches the selected regular source file, up to 128 MiB. Add or rescan the source through Library
before retrying if that check fails. Unmatched direct reading is temporarily
unavailable: the current Reader starts persistent owners as soon as it opens.
Refusal happens before those owners start, preserving saved reading state. Normal
Library reading and its existing edited-document identity rules remain available.

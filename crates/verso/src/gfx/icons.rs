//! SVG icons, rendered with resvg at whatever size is needed so they stay
//! crisp at 300 dpi. Icons are drawn as a coverage mask, so they can be any gray.

use std::collections::HashMap;

use resvg::{tiny_skia, usvg};

use super::Canvas;
use crate::geom::Rect;

/// Monochrome UI icons in `assets/icons/`.
#[allow(dead_code)] // some are for screens still to come (library, settings)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    // Frozen panel/keyboard glyphs, adopted without changing legacy icons.
    KeyboardBackspace,
    KeyboardEnter,
    KeyboardShift,
    KeyboardLeft,
    KeyboardRight,
    PanelAlert,
    /// Frozen reader-format glyphs, retained from the approved reference.
    ReaderFormat,
    ReaderView,
    LayoutReset,
    ProgressBottom,
    ProgressTop,
    ViewColumns,
    ViewWidth,
    ViewPage,
    ReaderPreviousChapter,
    ReaderNextChapter,
    ReaderChevron,
    TocCollapsed,
    TocExpanded,
    PanelArrowRight,

    ReaderNotes,
    ReaderLayout,
    ReaderContents,
    ReaderSearch,
    ReaderBookmark,
    ReaderBookmarkFilled,

    AlignLeft,
    AlignJustify,
    ParagraphIndent,
    ParagraphSpaced,
    ArrowLeft,
    ChevronLeft,
    ChevronRight,
    ChevronDown,
    ChevronUp,
    List,
    TextSize,
    Settings,
    Sun,
    Moon,
    Close,
    Plus,
    Check,
    Finished,
    RemoveFromHome,
    DidNotFinish,
    Unfinished,
    LibraryShelf,
    SettingsReading,
    SettingsMonitor,
    SettingsLanguages,
    SettingsConnections,
    SettingsWrench,
    BookOpen,
    Info,
    Menu,
    Exit,
    Folder,
    FolderPlus,
    Reread,
    FolderMinus,
    Pencil,
    SquareCheck,
    SelectAll,
    ClearAll,
    FolderInput,
    ClipboardPaste,
    Search,
    Trash,
    Battery,
    Battery10,
    Battery20,
    Battery30,
    Battery40,
    Battery50,
    Battery60,
    Battery70,
    Battery80,
    Battery90,
    Battery100,
    BatteryCharging,
    Globe,
    Wifi,
    Bluetooth,
    Transfer,
    Home,
    Refresh,
    Flame,
    Terminal,
    Portrait,
    Landscape,
    Expand,
    Collapse,
    Highlighter,
    /// The highlight styles (Lucide `underline` and `strikethrough`); a
    /// fill is `Highlighter`.
    Underline,
    Strikethrough,
    Extend,
    Bookmark,
    BookmarkFilled,
    /// The library sort button (Lucide `arrow-down-up`).
    Sort,
    /// The mark on a bookmarked page: a filled ribbon about 3.4 × 5.5 mm,
    /// flat at the top so it hangs from the screen edge.
    BookmarkRibbon,
    /// The Top Drawer's Sleep tile.
    Power,
    /// The Top Drawer's Report tile (Lucide `triangle-alert`).
    Report,
    /// Home's Reading stats card (Lucide `bar-chart-2`).
    BarChart,
    /// The image viewer's zoom steps (Lucide `minus` and `plus`).
    SelectionSearch,
    SelectionExtend,
    SelectionNote,
    SelectionHighlight,
    SelectionDictionary,
    SelectionWiki,
    SelectionTranslate,
    ViewerTrim,
    ViewerRestore,
    Overflow,
    ViewerFit,
    ViewerRotate,
    ZoomOut,
    ZoomIn,
    /// The image viewer's quarter turn (Lucide `rotate-cw-square`).
    Rotate,
    /// The image viewer's blank-margin trim (Lucide `crop`).
    Crop,
    /// Page layout: a page with top and bottom bars.
    Layout,
    /// Pin / unpin a book in Home's Recent books row (Lucide `pin` / `pin-off`).
    Pin,
    PinOff,
    /// The Top Drawer's Sync tile (Lucide `refresh-cw`).
    Sync,
    PaginationPrevious,
    PaginationNext,
    PaginationFirst,
    PaginationLast,
    PaginationReturn,
}

impl Icon {
    #[cfg(test)]
    pub const ALL: [Icon; 129] = [
        Icon::SettingsReading,
        Icon::SettingsMonitor,
        Icon::SettingsLanguages,
        Icon::SettingsConnections,
        Icon::SettingsWrench,
        Icon::PaginationPrevious,
        Icon::PaginationNext,
        Icon::PaginationFirst,
        Icon::PaginationLast,
        Icon::PaginationReturn,
        Icon::KeyboardBackspace,
        Icon::KeyboardEnter,
        Icon::KeyboardShift,
        Icon::KeyboardLeft,
        Icon::KeyboardRight,
        Icon::PanelAlert,
        Icon::ReaderFormat,
        Icon::ReaderView,
        Icon::LayoutReset,
        Icon::ProgressBottom,
        Icon::ProgressTop,
        Icon::ViewColumns,
        Icon::ViewWidth,
        Icon::ViewPage,
        Icon::ReaderPreviousChapter,
        Icon::ReaderNextChapter,
        Icon::ReaderChevron,
        Icon::TocCollapsed,
        Icon::TocExpanded,
        Icon::PanelArrowRight,
        Icon::ReaderNotes,
        Icon::ReaderLayout,
        Icon::ReaderContents,
        Icon::ReaderSearch,
        Icon::ReaderBookmark,
        Icon::ReaderBookmarkFilled,
        Icon::AlignLeft,
        Icon::AlignJustify,
        Icon::ParagraphIndent,
        Icon::ParagraphSpaced,
        Icon::ArrowLeft,
        Icon::ChevronLeft,
        Icon::ChevronRight,
        Icon::ChevronDown,
        Icon::ChevronUp,
        Icon::List,
        Icon::TextSize,
        Icon::Settings,
        Icon::Sun,
        Icon::Moon,
        Icon::Close,
        Icon::Plus,
        Icon::Check,
        Icon::Finished,
        Icon::RemoveFromHome,
        Icon::DidNotFinish,
        Icon::Unfinished,
        Icon::LibraryShelf,
        Icon::BookOpen,
        Icon::Info,
        Icon::Menu,
        Icon::Exit,
        Icon::Folder,
        Icon::FolderPlus,
        Icon::Reread,
        Icon::FolderMinus,
        Icon::Pencil,
        Icon::SquareCheck,
        Icon::SelectAll,
        Icon::ClearAll,
        Icon::FolderInput,
        Icon::ClipboardPaste,
        Icon::Search,
        Icon::Trash,
        Icon::Battery,
        Icon::Battery10,
        Icon::Battery20,
        Icon::Battery30,
        Icon::Battery40,
        Icon::Battery50,
        Icon::Battery60,
        Icon::Battery70,
        Icon::Battery80,
        Icon::Battery90,
        Icon::Battery100,
        Icon::BatteryCharging,
        Icon::Globe,
        Icon::Wifi,
        Icon::Bluetooth,
        Icon::Transfer,
        Icon::Home,
        Icon::Refresh,
        Icon::Flame,
        Icon::Terminal,
        Icon::Portrait,
        Icon::Landscape,
        Icon::Expand,
        Icon::Collapse,
        Icon::Highlighter,
        Icon::Underline,
        Icon::Strikethrough,
        Icon::Extend,
        Icon::Bookmark,
        Icon::BookmarkFilled,
        Icon::BookmarkRibbon,
        Icon::Sort,
        Icon::Power,
        Icon::Report,
        Icon::BarChart,
        Icon::SelectionSearch,
        Icon::SelectionExtend,
        Icon::SelectionNote,
        Icon::SelectionHighlight,
        Icon::SelectionDictionary,
        Icon::SelectionWiki,
        Icon::SelectionTranslate,
        Icon::ViewerTrim,
        Icon::ViewerRestore,
        Icon::Overflow,
        Icon::ViewerFit,
        Icon::ViewerRotate,
        Icon::ZoomOut,
        Icon::ZoomIn,
        Icon::Rotate,
        Icon::Crop,
        Icon::Layout,
        Icon::Pin,
        Icon::PinOff,
        Icon::Sync,
    ];

    /// Closest ten percent for the glyph only. Always keep the observed value for text.
    pub fn battery(reading: crate::platform::Battery) -> Self {
        if reading.charging {
            return Self::BatteryCharging;
        }
        const LEVELS: [Icon; 11] = [
            Icon::Battery,
            Icon::Battery10,
            Icon::Battery20,
            Icon::Battery30,
            Icon::Battery40,
            Icon::Battery50,
            Icon::Battery60,
            Icon::Battery70,
            Icon::Battery80,
            Icon::Battery90,
            Icon::Battery100,
        ];
        LEVELS[(usize::from(reading.percent.min(100)) + 5) / 10]
    }

    fn svg(self) -> &'static str {
        match self {
            Icon::KeyboardBackspace => include_str!("../../../../assets/icons/keyboard-backspace.svg"),
            Icon::KeyboardEnter => include_str!("../../../../assets/icons/keyboard-enter.svg"),
            Icon::KeyboardShift => include_str!("../../../../assets/icons/keyboard-shift.svg"),
            Icon::KeyboardLeft => include_str!("../../../../assets/icons/keyboard-left.svg"),
            Icon::KeyboardRight | Icon::PanelArrowRight => include_str!("../../../../assets/icons/keyboard-right.svg"),
            Icon::PanelAlert => include_str!("../../../../assets/icons/panel-alert.svg"),
            Icon::ReaderNotes => include_str!("../../../../assets/icons/reader-notes.svg"),
            Icon::ViewPage => include_str!("../../../../assets/icons/viewpage.svg"),
            Icon::ViewWidth => include_str!("../../../../assets/icons/viewwidth.svg"),
            Icon::ViewColumns => include_str!("../../../../assets/icons/viewcolumns.svg"),
            Icon::ProgressTop => include_str!("../../../../assets/icons/progresstop.svg"),
            Icon::ProgressBottom => include_str!("../../../../assets/icons/progressbottom.svg"),
            Icon::LayoutReset => include_str!("../../../../assets/icons/layout-reset.svg"),
            Icon::ReaderView => include_str!("../../../../assets/icons/reader-view.svg"),
            Icon::TocCollapsed => include_str!("../../../../assets/icons/toc-collapsed.svg"),
            Icon::TocExpanded => include_str!("../../../../assets/icons/toc-expanded.svg"),
            Icon::ReaderFormat => include_str!("../../../../assets/icons/reader-format.svg"),
            Icon::AlignLeft => include_str!("../../../../assets/icons/align-left.svg"),
            Icon::AlignJustify => include_str!("../../../../assets/icons/align-justify.svg"),
            Icon::ParagraphIndent => include_str!("../../../../assets/icons/paragraph-indent.svg"),
            Icon::ParagraphSpaced => include_str!("../../../../assets/icons/paragraph-spaced.svg"),

            Icon::ArrowLeft => include_str!("../../../../assets/icons/arrow-left.svg"),
            Icon::PaginationFirst => include_str!("../../../../assets/icons/pagination-first.svg"),
            Icon::PaginationLast => include_str!("../../../../assets/icons/pagination-last.svg"),
            Icon::PaginationReturn => include_str!("../../../../assets/icons/pagination-return.svg"),
            Icon::ChevronLeft | Icon::PaginationPrevious | Icon::ReaderPreviousChapter => {
                include_str!("../../../../assets/icons/chevron-left.svg")
            }
            Icon::ChevronRight | Icon::ReaderNextChapter | Icon::ReaderChevron | Icon::PaginationNext => {
                include_str!("../../../../assets/icons/chevron-right.svg")
            }
            Icon::ChevronDown => include_str!("../../../../assets/icons/chevron-down.svg"),
            Icon::ChevronUp => include_str!("../../../../assets/icons/chevron-up.svg"),
            Icon::List | Icon::ReaderContents => include_str!("../../../../assets/icons/list.svg"),
            Icon::TextSize => include_str!("../../../../assets/icons/a-large-small.svg"),
            Icon::Settings => include_str!("../../../../assets/icons/settings.svg"),
            Icon::Sun => include_str!("../../../../assets/icons/sun.svg"),
            Icon::Moon => include_str!("../../../../assets/icons/moon.svg"),
            Icon::Close => include_str!("../../../../assets/icons/x.svg"),
            Icon::Plus => include_str!("../../../../assets/icons/plus.svg"),
            Icon::Unfinished => include_str!("../../../../assets/icons/unfinished.svg"),
            Icon::DidNotFinish => include_str!("../../../../assets/icons/did-not-finish.svg"),
            Icon::RemoveFromHome => include_str!("../../../../assets/icons/remove-from-home.svg"),
            Icon::Finished => include_str!("../../../../assets/icons/finished.svg"),
            Icon::Check => include_str!("../../../../assets/icons/check.svg"),
            Icon::LibraryShelf => include_str!("../../../../assets/icons/library-shelf.svg"),
            Icon::BookOpen | Icon::SettingsReading | Icon::SelectionDictionary => {
                include_str!("../../../../assets/icons/book-open.svg")
            }
            Icon::Info => include_str!("../../../../assets/icons/info.svg"),
            Icon::Menu => include_str!("../../../../assets/icons/menu.svg"),
            Icon::Exit => include_str!("../../../../assets/icons/log-out.svg"),
            Icon::Search | Icon::ReaderSearch | Icon::SelectionSearch => {
                include_str!("../../../../assets/icons/search.svg")
            }
            Icon::Folder => include_str!("../../../../assets/icons/folder.svg"),
            Icon::FolderMinus => include_str!("../../../../assets/icons/folder-minus.svg"),
            Icon::Reread => include_str!("../../../../assets/icons/reread.svg"),
            Icon::FolderPlus => include_str!("../../../../assets/icons/folder-plus.svg"),
            Icon::SelectAll => include_str!("../../../../assets/icons/select-all.svg"),
            Icon::ClearAll => include_str!("../../../../assets/icons/clear-all.svg"),
            Icon::SquareCheck => include_str!("../../../../assets/icons/square-check.svg"),
            Icon::FolderInput => include_str!("../../../../assets/icons/folder-input.svg"),
            Icon::ClipboardPaste => include_str!("../../../../assets/icons/clipboard-paste.svg"),
            Icon::Pencil => include_str!("../../../../assets/icons/pencil.svg"),
            Icon::Trash => include_str!("../../../../assets/icons/trash-2.svg"),
            Icon::Battery => include_str!("../../../../assets/icons/battery.svg"),
            Icon::Battery10 => include_str!("../../../../assets/icons/battery-10.svg"),
            Icon::Battery20 => include_str!("../../../../assets/icons/battery-20.svg"),
            Icon::Battery30 => include_str!("../../../../assets/icons/battery-30.svg"),
            Icon::Battery40 => include_str!("../../../../assets/icons/battery-40.svg"),
            Icon::Battery50 => include_str!("../../../../assets/icons/battery-50.svg"),
            Icon::Battery60 => include_str!("../../../../assets/icons/battery-60.svg"),
            Icon::Battery70 => include_str!("../../../../assets/icons/battery-70.svg"),
            Icon::Battery80 => include_str!("../../../../assets/icons/battery-80.svg"),
            Icon::Battery90 => include_str!("../../../../assets/icons/battery-90.svg"),
            Icon::Battery100 => include_str!("../../../../assets/icons/battery-100.svg"),
            Icon::BatteryCharging => include_str!("../../../../assets/icons/battery-charging.svg"),
            Icon::Globe => include_str!("../../../../assets/icons/globe.svg"),
            Icon::Wifi => include_str!("../../../../assets/icons/wifi.svg"),
            Icon::Bluetooth => include_str!("../../../../assets/icons/bluetooth.svg"),
            Icon::Transfer => include_str!("../../../../assets/icons/arrow-left-right.svg"),
            Icon::Home => include_str!("../../../../assets/icons/house.svg"),
            Icon::Refresh => include_str!("../../../../assets/icons/rotate-cw.svg"),
            Icon::Flame => include_str!("../../../../assets/icons/flame.svg"),
            Icon::Terminal => include_str!("../../../../assets/icons/terminal.svg"),
            Icon::Portrait => include_str!("../../../../assets/icons/portrait.svg"),
            Icon::Landscape => include_str!("../../../../assets/icons/landscape.svg"),
            Icon::Expand => include_str!("../../../../assets/icons/maximize-2.svg"),
            Icon::Collapse => include_str!("../../../../assets/icons/minimize-2.svg"),
            Icon::Highlighter | Icon::SelectionHighlight => include_str!("../../../../assets/icons/highlighter.svg"),
            Icon::Underline => include_str!("../../../../assets/icons/underline.svg"),
            Icon::Strikethrough => include_str!("../../../../assets/icons/strikethrough.svg"),
            Icon::Extend => include_str!("../../../../assets/icons/move-horizontal.svg"),
            Icon::Bookmark | Icon::ReaderBookmark => include_str!("../../../../assets/icons/bookmark.svg"),
            Icon::BookmarkFilled | Icon::ReaderBookmarkFilled => {
                include_str!("../../../../assets/icons/bookmark-filled.svg")
            }
            Icon::BookmarkRibbon => include_str!("../../../../assets/icons/bookmark-ribbon.svg"),
            Icon::Sort => include_str!("../../../../assets/icons/arrow-down-up.svg"),
            Icon::Power => include_str!("../../../../assets/icons/power.svg"),
            Icon::Report => include_str!("../../../../assets/icons/triangle-alert.svg"),
            Icon::BarChart => include_str!("../../../../assets/icons/bar-chart-2.svg"),
            Icon::SelectionExtend => include_str!("../../../../assets/icons/selectionextend.svg"),
            Icon::SelectionNote => include_str!("../../../../assets/icons/selectionnote.svg"),
            Icon::SelectionWiki => include_str!("../../../../assets/icons/selectionwiki.svg"),
            Icon::ViewerTrim => include_str!("../../../../assets/icons/viewertrim.svg"),
            Icon::ViewerRestore => include_str!("../../../../assets/icons/viewerrestore.svg"),
            Icon::Overflow => include_str!("../../../../assets/icons/overflow.svg"),
            Icon::ViewerFit => include_str!("../../../../assets/icons/viewer-fit.svg"),
            Icon::ZoomOut => include_str!("../../../../assets/icons/minus.svg"),
            Icon::ZoomIn => include_str!("../../../../assets/icons/plus.svg"),
            Icon::ViewerRotate | Icon::Rotate => include_str!("../../../../assets/icons/rotate-cw-square.svg"),
            Icon::Crop => include_str!("../../../../assets/icons/crop.svg"),
            Icon::Layout | Icon::ReaderLayout => include_str!("../../../../assets/icons/layout.svg"),
            Icon::Pin => include_str!("../../../../assets/icons/pin.svg"),
            Icon::PinOff => include_str!("../../../../assets/icons/pin-off.svg"),
            Icon::SettingsMonitor => include_str!("../../../../assets/icons/settings-monitor.svg"),
            Icon::SettingsLanguages | Icon::SelectionTranslate => {
                include_str!("../../../../assets/icons/settings-languages.svg")
            }
            Icon::SettingsConnections => include_str!("../../../../assets/icons/settings-connections.svg"),
            Icon::SettingsWrench => include_str!("../../../../assets/icons/settings-wrench.svg"),
            Icon::Sync => include_str!("../../../../assets/icons/refresh-cw.svg"),
        }
    }
}

#[derive(Default)]
pub struct IconRenderer {
    /// Rendered masks by icon and size, so redraws are just a blit.
    masks: HashMap<(Icon, u32, u32), Vec<u8>>,
}

impl IconRenderer {
    /// Draws `icon` scaled to fit `rect`, centred.
    pub fn draw(&mut self, canvas: &mut Canvas, icon: Icon, rect: Rect, gray: u8) {
        if rect.is_empty() {
            return;
        }
        let (w, h) = (rect.w as u32, rect.h as u32);
        let mask = self.masks.entry((icon, w, h)).or_insert_with(|| render_mask(icon, w, h));
        canvas.blend_mask(rect.x, rect.y, w, h, mask, gray, rect);
    }
}

fn render_mask(icon: Icon, w: u32, h: u32) -> Vec<u8> {
    let tree = usvg::Tree::from_str(icon.svg(), &usvg::Options::default()).expect("bundled icon is valid SVG");
    let size = tree.size();
    let scale = (w as f32 / size.width()).min(h as f32 / size.height());
    let dx = (w as f32 - size.width() * scale) / 2.0;
    let dy = (h as f32 - size.height() * scale) / 2.0;
    let mut pixmap = tiny_skia::Pixmap::new(w, h).expect("icon size is non-zero");
    let transform = tiny_skia::Transform::from_translate(dx, dy).pre_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    pixmap.pixels().iter().map(|p| p.alpha()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_steps_are_distinct_and_charging_has_a_single_glyph() {
        use crate::platform::Battery;
        let mut previous = 0;
        for percent in 0..=100 {
            let icon = Icon::battery(Battery { percent, charging: false });
            let rounded = ((percent + 5) / 10) * 10;
            assert_eq!(icon, Icon::battery(Battery { percent: rounded, charging: false }));
            if percent % 10 == 0 {
                let ink: u32 = render_mask(icon, 24, 24).into_iter().map(u32::from).sum();
                assert!(ink > previous);
                previous = ink;
            }
            assert_eq!(Icon::battery(Battery { percent, charging: true }), Icon::BatteryCharging);
        }
    }

    #[test]
    fn shared_actions_have_one_glyph() {
        use Icon::*;
        for (canonical, other) in [
            (Rotate, ViewerRotate),
            (Search, ReaderSearch),
            (Search, SelectionSearch),
            (ChevronLeft, PaginationPrevious),
            (ChevronRight, ReaderNextChapter),
            (Bookmark, ReaderBookmark),
            (Layout, ReaderLayout),
            (Highlighter, SelectionHighlight),
        ] {
            assert_eq!(canonical.svg(), other.svg());
        }
        let Some(dir) = std::env::var_os("PPW5_LIST_QA") else { return };
        let review = [
            ArrowLeft,
            Close,
            LayoutReset,
            Home,
            Rotate,
            Refresh,
            Sync,
            PaginationReturn,
            PaginationFirst,
            PaginationPrevious,
            PaginationNext,
            PaginationLast,
            Search,
            Bookmark,
            Highlighter,
            Pencil,
            Folder,
            FolderPlus,
            FolderMinus,
            Finished,
            Unfinished,
            DidNotFinish,
            Reread,
            RemoveFromHome,
            Battery,
            Battery10,
            Battery20,
            Battery30,
            Battery40,
            Battery50,
            Battery60,
            Battery70,
            Battery80,
            Battery90,
            Battery100,
            BatteryCharging,
        ];
        let mut icons = IconRenderer::default();
        let mut canvas = Canvas::new(960, 240);
        canvas.fill(255);
        for (i, icon) in review.into_iter().enumerate() {
            let (x, y) = ((i % 12) as i32 * 80, (i / 12) as i32 * 80);
            icons.draw(&mut canvas, icon, Rect::new(x + 14, y + 14, 52, 52), 0);
        }
        crate::gfx::save_gray_png(&std::path::Path::new(&dir).join("icons.png"), 960, 240, canvas.gray_data()).unwrap();
    }

    #[test]
    fn icons_render() {
        for icon in Icon::ALL {
            let mask = render_mask(icon, 48, 48);
            assert!(mask.iter().any(|&a| a > 200), "{icon:?} is blank");
        }
    }
}

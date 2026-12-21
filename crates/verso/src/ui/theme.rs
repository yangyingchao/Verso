//! Shared native palette, typography roles and geometry. Redesigned UI opts
//! into a uniform frozen-reference viewport; mm remains a usability diagnostic.
//! Legacy physical fields/callers retain their metrics until their own migration.
//! Both paths use native fonts and keep document typography independent.

use crate::gfx::{Family, TextStyle, Weight};

// Grays, all exact steps of the panel's 16-level scale (multiples of 0x11),
// so they show without dithering.
/// Text, icons, borders, pressed fills.
pub const INK: u8 = 0x00;
/// Solid dark area fills (selected, pressed, "on"). The owner selected pure
/// black; panel-specific partial-refresh ghosting remains a physical check.
pub const INK_FILL: u8 = 0x00;
/// Secondary text: authors, values, labels.
pub const INK2: u8 = 0x55;
/// Disabled text, page counts.
pub const INK3: u8 = 0x99;
/// Dividers, slider tracks.
pub const LINE: u8 = 0xbb;
/// Subtle fills (e.g. keyboard function keys).
pub const FILL: u8 = 0xee;
/// Background.
pub const PAPER: u8 = 0xff;
/// The flat offset behind pop-up menus.
pub const SHADOW: u8 = 0x88;

/// Frozen UI palette mapped to the nearest exact 16-level panel gray.
/// Dark polarity is still applied by Writer, not by these tokens.
pub const LABEL: u8 = 0x00; // #000000
pub const SECONDARY: u8 = 0x66;
pub const DISABLED_TEXT: u8 = 0x88; // #8c8c8c
pub const DISABLED_BORDER: u8 = 0xcc;
pub const DIVIDER: u8 = 0xcc; // #d4d4d4
pub const RULE: u8 = 0xdd; // #e3e3e3
pub const ROW: u8 = 0xee; // #f2f2f2

/// Shared single-choice polarity: disabled takes precedence over selection.
/// Press feedback is transient and must not masquerade as a committed choice.
pub fn selection_colors(selected: bool, enabled: bool) -> (u8, u8) {
    if !enabled {
        (PAPER, DISABLED_TEXT)
    } else if selected {
        (INK_FILL, PAPER)
    } else {
        (PAPER, INK)
    }
}

/// Shared redesign roles, not document formatting settings. Context-specific
/// title fitting and dense-control exceptions remain with their screen owner.
#[derive(Clone, Copy, Debug)]
pub enum TypeRole {
    Metadata,
    Secondary,
    Body,
    Label,
    Value,
    Heading,
    ScreenTitle,
    BookTitle,
    Section,
}

/// Physical whitespace between related labels, controls, groups and sections.
#[derive(Clone, Copy, Debug)]
pub enum Space {
    Label,
    Related,
    Group,
    Section,
}

/// Every size in pixels for one screen density.
#[derive(Clone, Debug)]
pub struct Theme {
    pub dpi: f32,
    reference_scale: Option<f32>,

    /// 6.5 pt: footer, status, small values.
    pub caption: TextStyle,
    /// 7.5 pt: titles under covers, second lines in list rows.
    pub small: TextStyle,
    /// 8.5 pt: list rows, labels.
    pub body: TextStyle,
    /// Dictionary prose: 9 pt Literata; headwords: 11 pt SemiBold.
    pub dictionary_body: TextStyle,
    pub dictionary_headword: TextStyle,
    /// Per nesting level, capped at four levels by the lookup screen (2.5 mm).
    pub dictionary_indent: i32,
    /// 8.5 pt SemiBold: buttons.
    pub button: TextStyle,
    /// 10 pt SemiBold: section and sheet titles.
    pub heading: TextStyle,
    /// 13 pt Literata SemiBold: screen titles.
    pub title: TextStyle,
    /// 6.5 pt SemiBold, UPPERCASE, +8% letter spacing: section labels.
    pub section: TextStyle,

    /// Left and right edge of every screen except the reader page (5 mm).
    pub margin: i32,
    /// Minimum touch target (9 mm).
    pub target: i32,
    pub top_bar: i32,
    pub row: i32,
    /// A list row with a second line.
    pub row2: i32,
    pub button_h: i32,
    pub icon: i32,
    pub icon_small: i32,
    /// Dividers (0.25 mm).
    pub hairline: i32,
    /// Buttons, sheets, the top bar edge (0.35 mm).
    pub border: i32,
    pub radius: f32,
    pub radius_sheet: f32,
}

impl Theme {
    /// I2.1 font roles/weights/leading are retained. In an adopted viewport,
    /// frozen logical sizes replace physical minima; legacy roles keep points.
    pub fn text(&self, role: TypeRole) -> TextStyle {
        let (pt, weight, family, gray, tracking, leading) = match role {
            TypeRole::Metadata => (9.0, Weight::Regular, Family::Sans, SECONDARY, 0.0, 1.25),
            TypeRole::Secondary => (10.0, Weight::Regular, Family::Sans, SECONDARY, 0.0, 1.25),
            TypeRole::Body => (10.5, Weight::Regular, Family::Sans, INK, 0.0, 1.5),
            TypeRole::Label => (10.5, Weight::Medium, Family::Sans, LABEL, 0.0, 1.2),
            TypeRole::Value => (11.5, Weight::SemiBold, Family::Sans, INK, 0.0, 1.2),
            TypeRole::Heading => (13.0, Weight::SemiBold, Family::Sans, INK, -0.015, 1.2),
            TypeRole::ScreenTitle => (16.5, Weight::SemiBold, Family::Serif, INK, -0.015, 1.12),
            TypeRole::BookTitle => (23.0, Weight::SemiBold, Family::Serif, INK, -0.025, 1.12),
            TypeRole::Section => (9.0, Weight::Medium, Family::Sans, SECONDARY, 0.05, 1.15),
        };
        let size = if self.reference_scale.is_some() {
            self.px(match role {
                TypeRole::Metadata | TypeRole::Section => 11.0,
                TypeRole::Secondary => 12.0,
                TypeRole::Body | TypeRole::Label => 13.0,
                TypeRole::Value => 14.0,
                TypeRole::Heading => 16.0,
                TypeRole::ScreenTitle => 20.0,
                TypeRole::BookTitle => 28.0,
            }) as f32
        } else {
            self.pt(pt)
        };
        let style = TextStyle::new(size, weight, family).gray(gray).tracking(tracking).leading(leading);
        if matches!(role, TypeRole::Value) { style.tabular_numbers() } else { style }
    }

    /// Frozen design units; this fallback keeps standalone control callers at
    /// the PW5 optical reference. Hosts must opt in with their actual viewport.
    pub fn px_f32(&self, logical: f32) -> f32 {
        logical * self.reference_scale.unwrap_or(self.dpi / 300.0 * (1236.0 / 360.0))
    }
    pub fn px(&self, logical: f32) -> i32 {
        self.px_f32(logical).round() as i32
    }

    /// Scoped adoption, not a global rescale of existing product screens.
    pub fn with_reference(&self, viewport: crate::ui::layout::ReferenceViewport) -> Self {
        let mut t = self.clone();
        t.reference_scale = Some(viewport.scale);
        t.margin = t.px(16.0);
        t.target = t.px(44.0);
        t.icon = t.px(18.0);
        t.icon_small = t.px(14.0);
        t.hairline = t.px(1.0).max(1);
        t.border = t.px(1.25).max(1);
        t.radius = t.px_f32(3.0);
        t
    }
    pub fn control_target(&self) -> i32 {
        self.px(44.0)
    }
    pub fn control_height(&self) -> i32 {
        self.px(36.0)
    }
    pub fn control_radius(&self) -> f32 {
        self.px_f32(3.0)
    }

    pub fn space(&self, space: Space) -> i32 {
        if self.reference_scale.is_some() {
            self.px(match space {
                Space::Label => 4.0,
                Space::Related => 8.0,
                Space::Group => 12.0,
                Space::Section => 16.0,
            })
        } else {
            self.mm(match space {
                Space::Label => 1.0,
                Space::Related => 2.0,
                Space::Group => 3.0,
                Space::Section => 4.0,
            })
        }
    }

    pub fn for_dpi(dpi: u32) -> Self {
        let dpi = dpi as f32;
        let mm = |v: f32| (v * dpi / 25.4).round() as i32;
        let pt = |v: f32| (v * dpi / 72.0).round();
        let sans = |size: f32| TextStyle::new(pt(size), Weight::Regular, Family::Sans);
        Self {
            dpi,
            reference_scale: None,
            caption: sans(6.5),
            small: sans(7.5),
            body: sans(8.5),
            dictionary_body: TextStyle::new(pt(9.0), Weight::Regular, Family::Serif),
            dictionary_headword: TextStyle::new(pt(11.0), Weight::SemiBold, Family::Serif),
            dictionary_indent: mm(2.5),
            button: sans(8.5).weight(Weight::SemiBold),
            heading: sans(10.0).weight(Weight::SemiBold),
            title: TextStyle::new(pt(13.0), Weight::SemiBold, Family::Serif),
            section: sans(6.5).weight(Weight::SemiBold).gray(INK2).tracking(0.08),
            margin: mm(5.0),
            target: mm(9.0),
            top_bar: mm(13.0),
            row: mm(12.0),
            row2: mm(15.0),
            button_h: mm(10.0),
            icon: mm(5.0),
            icon_small: mm(3.5),
            hairline: mm(0.25).max(1),
            border: mm(0.35).max(1),
            radius: (1.5 * dpi / 25.4).round(),
            radius_sheet: (3.0 * dpi / 25.4).round(),
        }
    }

    /// Millimetres to pixels.
    pub fn mm(&self, v: f32) -> i32 {
        (v * self.dpi / 25.4).round() as i32
    }

    /// Typographic points to pixels.
    pub fn pt(&self, v: f32) -> f32 {
        (v * self.dpi / 72.0).round()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_at_300_dpi_match_the_design() {
        let t = Theme::for_dpi(300);
        assert_eq!(t.margin, 59);
        assert_eq!(t.target, 106);
        assert_eq!(t.top_bar, 154);
        assert_eq!(t.row, 142);
        assert_eq!(t.button_h, 118);
        assert_eq!(t.icon, 59);
        assert_eq!(t.hairline, 3);
        assert_eq!(t.border, 4);
        assert_eq!(t.caption.size, 27.0);
        assert_eq!(t.body.size, 35.0);
        assert_eq!(t.title.size, 54.0);
    }

    #[test]
    fn sizes_scale_with_dpi() {
        let t = Theme::for_dpi(167);
        assert_eq!(t.margin, 33);
        assert_eq!(t.target, 59);
        assert_eq!(t.hairline, 2);
        assert_eq!(t.body.size, 20.0);
        assert_eq!(t.mm(25.4), 167);
        // Hairlines never vanish on low-density screens.
        assert_eq!(Theme::for_dpi(60).hairline, 1);
        for dpi in [167, 300] {
            let t = Theme::for_dpi(dpi);
            // Width and orientation never enter the physical role mapping.
            let label = t.text(TypeRole::Label);
            let mm = label.size * 25.4 / dpi as f32;
            assert!((mm - 10.5 * 25.4 / 72.0).abs() <= 0.5 * 25.4 / dpi as f32);
            assert!(t.text(TypeRole::Metadata).size < label.size);
            assert!(label.size < t.text(TypeRole::Heading).size);
            assert!(t.space(Space::Label) < t.space(Space::Section));
        }
    }

    #[test]
    fn grays_are_on_the_16_level_scale() {
        for g in [
            INK,
            INK_FILL,
            INK2,
            INK3,
            LINE,
            FILL,
            PAPER,
            SHADOW,
            LABEL,
            SECONDARY,
            DISABLED_TEXT,
            DISABLED_BORDER,
            DIVIDER,
            RULE,
            ROW,
        ] {
            assert_eq!(g % 0x11, 0, "{g:#x}");
        }
    }
}

#[cfg(test)]
mod reference_tests {
    use super::*;
    use crate::geom::Rect;
    use crate::ui::layout::ReferenceViewport;
    #[test]
    fn canonical_geometry_depends_on_viewport_not_dpi_or_document_font_settings() {
        let v = ReferenceViewport::new(Rect::new(0, 0, 600, 800));
        let low = Theme::for_dpi(167).with_reference(v);
        let high = Theme::for_dpi(300).with_reference(v);
        assert_eq!(low.control_target(), high.control_target());
        assert_eq!(low.text(TypeRole::Label), high.text(TypeRole::Label));
        assert_ne!(low.mm(9.0), high.mm(9.0), "physical diagnostics still use real DPI");
        assert_eq!(
            Theme::for_dpi(300).text(TypeRole::Label).size,
            44.0,
            "legacy/I2.1 callers retain their accepted scale"
        );
        assert_eq!(low.text(TypeRole::Value).family, Family::Sans);
        assert!(low.text(TypeRole::Value).tabular);
    }
}

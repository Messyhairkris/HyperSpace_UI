//! HyperSpace's editor chrome: the baseline tokens of the Visual Design & Style Guide (section 5,
//! "Editor chrome baseline", 2026-12-17), mapped onto egui. These colour the editor only; a
//! stack's own colours are its own (the editor theme and project themes are separate systems).
//!
//! Tokens the guide names are marked "guide"; the rest are derived from them here and say so.
//! Replaces the ArtCraft theme borrowed for the prototype (see ATTRIBUTION.md).

use egui::{Color32, Stroke};

/// The chrome colours the editor uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// Side panels and dialogs' body (guide: panel surface).
    pub panel: Color32,
    /// The top bar and status bar.
    pub chrome: Color32,
    /// Around the card (guide: workspace background).
    pub canvas: Color32,
    /// Windows and menus (guide: raised surface).
    pub raised: Color32,
    /// Text boxes and wells.
    pub sunken: Color32,
    /// Buttons and other controls at rest.
    pub control: Color32,
    /// Guide: primary text.
    pub text: Color32,
    /// Guide: secondary text.
    pub text_muted: Color32,
    pub divider: Color32,
    pub border: Color32,
    /// Selection, focus and links (guide: selection accent).
    pub accent: Color32,
    pub accent_text: Color32,
    /// Calls to action (guide: action accent).
    pub action: Color32,
    /// The planning layer: non-photo blue, the pencil a camera does not see.
    pub plan: Color32,
    /// The logic layer. Not orange, which marks what is wrong.
    pub logic: Color32,
    /// A stack that works with this computer. Of no other meaning anywhere.
    pub tool: Color32,
    /// Writing on any of the three.
    pub band_text: Color32,
    pub hover: Color32,
    pub selected: Color32,
    pub focus: Color32,
}

const fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// The colour of a stack that works with this computer: a rose no other thing in the editor has.
pub(crate) const TOOL: Color32 = hex(0xE08BB0);

/// The editor's colours, dark or light.
pub fn palette(dark: bool) -> Palette {
    let accent = hex(0x4D91D1); // guide, both modes
    let action = hex(0xD17A43); // guide, both modes
    // Both modes, as they are told apart by colour wherever they show.
    let (plan, logic, band_text) = (hex(0xA4DDED), hex(0x7CCB8B), hex(0x14202B));
    if dark {
        Palette {
            panel: hex(0x202833),      // guide
            chrome: hex(0x1B222C),     // derived: between workspace and panel
            canvas: hex(0x171C24),     // guide: workspace background
            raised: hex(0x293442),     // guide
            sunken: hex(0x131820),     // derived: below the workspace
            control: hex(0x2E3A49),    // derived: one step above raised
            text: hex(0xE7EDF4),       // guide
            text_muted: hex(0xA4B0BD), // guide
            divider: hex(0x2F3A48),    // derived
            border: hex(0x3A4656),     // derived
            accent,
            accent_text: Color32::WHITE,
            action,
            plan,
            logic,
            tool: TOOL,
            band_text,
            hover: hex(0x354253),                                            // derived
            selected: Color32::from_rgba_unmultiplied(0x4D, 0x91, 0xD1, 90), // derived: the accent, translucent
            focus: accent,
        }
    } else {
        Palette {
            panel: hex(0xFFFFFF),      // guide
            chrome: hex(0xF8FAFC),     // derived: the raised surface
            canvas: hex(0xF4F6F8),     // guide: workspace background
            raised: hex(0xF8FAFC),     // guide
            sunken: hex(0xF3F6F9),     // derived; no darker, or secondary text drops below 4.5:1
            control: hex(0xF2F5F8),    // derived; the same limit (0xEDF1F5 measured 4.38:1)
            text: hex(0x202B38),       // guide
            text_muted: hex(0x657180), // guide
            divider: hex(0xDDE3EA),    // derived
            border: hex(0xCBD3DC),     // derived
            accent,
            accent_text: Color32::WHITE,
            action,
            plan,
            logic,
            tool: TOOL,
            band_text,
            hover: hex(0xE4EAF0),                                            // derived
            selected: Color32::from_rgba_unmultiplied(0x4D, 0x91, 0xD1, 60), // derived
            focus: accent,
        }
    }
}

/// `a` with a `share` of `b` in it (0 to 1), both opaque.
pub(crate) fn mix(a: Color32, b: Color32, share: f32) -> Color32 {
    let part = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * share).round() as u8;
    Color32::from_rgb(part(a.r(), b.r()), part(a.g(), b.g()), part(a.b(), b.b()))
}

/// Applies `p` to every egui style.
pub fn apply(ctx: &egui::Context, p: &Palette, dark: bool) {
    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        v.dark_mode = dark;
        v.override_text_color = Some(p.text);
        v.panel_fill = p.panel;
        v.window_fill = p.raised;
        v.window_stroke = Stroke::new(1.0, p.border);
        v.extreme_bg_color = p.sunken;
        v.faint_bg_color = p.chrome;
        v.hyperlink_color = p.accent;
        v.selection.bg_fill = p.selected;
        v.selection.stroke = Stroke::new(1.0, p.focus);
        v.widgets.noninteractive.bg_fill = p.panel;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.divider);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text_muted);
        // The box of a tick, the ring of a choice and the rail of a slider are nothing but this fill: as pale as a
        // button's, they could hardly be seen.
        v.widgets.inactive.bg_fill = mix(p.control, p.text_muted, 0.45);
        v.widgets.inactive.weak_bg_fill = p.control;
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);
        v.widgets.hovered.bg_fill = p.hover;
        v.widgets.hovered.weak_bg_fill = p.hover;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.border);
        v.widgets.active.bg_fill = p.accent;
        v.widgets.active.weak_bg_fill = p.accent;
        v.widgets.active.fg_stroke = Stroke::new(1.0, p.accent_text);
        // An open menu's button, and the title bar of the window in front.
        v.widgets.open.bg_fill = p.control;
        v.widgets.open.weak_bg_fill = p.control;
        v.widgets.open.fg_stroke = Stroke::new(1.0, p.text);
    });
}

/// WCAG 2 contrast ratio between two opaque colours (1 to 21).
pub fn contrast(a: Color32, b: Color32) -> f64 {
    fn channel(c: u8) -> f64 {
        let c = f64::from(c) / 255.0;
        if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    }
    let lum = |c: Color32| 0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b());
    let (la, lb) = (lum(a), lum(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::{apply, contrast, palette};

    #[test]
    fn a_box_to_tick_is_seen_while_it_is_empty() {
        for dark in [true, false] {
            let (ctx, p) = (egui::Context::default(), palette(dark));
            apply(&ctx, &p, dark);
            let v = ctx.style_of(egui::Theme::Dark).visuals.clone();
            for (under, name) in [(p.panel, "panel"), (p.raised, "window")] {
                let c = contrast(v.widgets.inactive.bg_fill, under);
                assert!(c >= 1.7, "dark {dark}, on a {name}: {c:.2}");
            }
            assert!(contrast(v.widgets.inactive.fg_stroke.color, v.widgets.inactive.bg_fill) >= 3.0, "the tick in it, dark {dark}");
        }
    }

    /// Every part of egui's own style that text sits on follows the palette, in both of its
    /// styles: one left out showed window titles white on white.
    #[test]
    fn no_widget_keeps_a_colour_of_eguis_own() {
        for dark in [true, false] {
            let (ctx, p) = (egui::Context::default(), palette(dark));
            apply(&ctx, &p, dark);
            for theme in [egui::Theme::Dark, egui::Theme::Light] {
                let v = ctx.style_of(theme).visuals.clone();
                for (fill, name) in [(v.widgets.open.weak_bg_fill, "open"), (v.widgets.inactive.weak_bg_fill, "inactive"), (v.window_fill, "window")]
                {
                    assert!(contrast(p.text, fill) >= 4.5, "{name}, dark {dark}, {theme:?}: {:.2}", contrast(p.text, fill));
                }
            }
        }
    }

    /// The guide asks to validate contrast before adopting its baseline: text on every surface it
    /// sits on reaches WCAG AA (4.5:1), in both modes.
    #[test]
    fn text_is_readable_on_every_surface_in_both_modes() {
        for dark in [true, false] {
            let p = palette(dark);
            for (surface, name) in
                [(p.panel, "panel"), (p.raised, "raised"), (p.canvas, "canvas"), (p.chrome, "chrome"), (p.control, "control"), (p.sunken, "sunken")]
            {
                let main = contrast(p.text, surface);
                assert!(main >= 7.0, "{} text on {name}: {main:.2}", if dark { "dark" } else { "light" });
                let muted = contrast(p.text_muted, surface);
                assert!(muted >= 4.5, "{} muted text on {name}: {muted:.2}", if dark { "dark" } else { "light" });
            }
            assert!(contrast(p.accent_text, p.accent) >= 3.0, "label on the accent");
        }
        assert!((contrast(egui::Color32::BLACK, egui::Color32::WHITE) - 21.0).abs() < 1e-9);
    }
}

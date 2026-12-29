//! Design tokens (the style guide's step 9, its section 5): named colours and numbers that
//! objects' styles take their values from, with modes such as light and dark.
//!
//! A token has a stable [`TokenId`], a readable hierarchical name (`color/surface/raised`,
//! `spacing/md`), a kind, and a value per mode: a colour, a number, or an alias of another token.
//! A widget binds a property (its fill, text colour, corner radius, Auto Layout gap and so on) to
//! a token by id, so renaming the token changes nothing.
//!
//! Bound properties hold the token's current value: [`Stack::apply_tokens`] writes them whenever
//! a token, the mode or a binding changes. So layout, drawing, the player and agents read plain
//! values, and the binding says where each came from.

use std::collections::BTreeMap;

use hs_geom::{Color, Insets};
use serde::{Deserialize, Serialize};

use crate::{Stack, TokenId, Widget};

/// What a token holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TokenKind {
    Color,
    /// A size in card units: spacing, radius, stroke width, font size.
    Number,
}

/// A token's value in one mode.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TokenValue {
    Color(Color),
    Number(f64),
    /// The value of another token: `{"alias": id}`.
    Alias {
        alias: TokenId,
    },
}

/// One design token.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Token {
    /// Hierarchical, `/` between the levels: `color/surface/raised`.
    pub name: String,
    pub kind: TokenKind,
    /// Its value in each mode; a mode it has none for takes the first mode's.
    pub values: BTreeMap<String, TokenValue>,
}

/// A token's value once aliases are followed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Resolved {
    Color(Color),
    Number(f64),
}

/// Why a token has no value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Broken {
    /// It, or a token it aliases, is not there.
    Missing,
    /// Its aliases come back round to it.
    Cycle,
    /// It names a mode nobody gave it a value for, and no first-mode value either.
    NoValue,
    /// An alias reaches a token of the other kind.
    WrongKind,
}

/// A stack's tokens and modes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Tokens {
    /// The modes, the first being the one a token falls back to.
    pub modes: Vec<String>,
    /// The mode in use.
    pub mode: String,
    pub tokens: BTreeMap<TokenId, Token>,
}

impl Default for Tokens {
    fn default() -> Tokens {
        Tokens { modes: vec!["light".into()], mode: "light".into(), tokens: BTreeMap::new() }
    }
}

/// The properties a widget can bind, the kind of token each takes, and what it writes.
pub const BINDABLE: [(&str, TokenKind); 8] = [
    ("fill", TokenKind::Color),
    ("stroke", TokenKind::Color),
    ("textColor", TokenKind::Color),
    ("strokeWidth", TokenKind::Number),
    ("cornerRadius", TokenKind::Number),
    ("fontSize", TokenKind::Number),
    ("gap", TokenKind::Number),
    ("padding", TokenKind::Number),
];

/// The kind of token `property` takes; `None` when it cannot be bound.
pub fn bindable(property: &str) -> Option<TokenKind> {
    BINDABLE.iter().find(|(p, _)| *p == property).map(|(_, k)| *k)
}

/// How deep aliases may go before a chain counts as a cycle.
const MAX_DEPTH: usize = 32;

impl Tokens {
    /// Whether there is nothing to keep (no tokens, the usual single mode).
    pub fn is_empty(&self) -> bool {
        self.tokens.is_empty() && *self == Tokens::default()
    }

    /// The token named `name`.
    pub fn by_name(&self, name: &str) -> Option<(TokenId, &Token)> {
        self.tokens.iter().find(|(_, t)| t.name == name).map(|(id, t)| (*id, t))
    }

    /// `id`'s value in the mode in use.
    pub fn resolve(&self, id: TokenId) -> Result<Resolved, Broken> {
        self.resolve_in(id, &self.mode)
    }

    /// `id`'s value in `mode`, aliases followed (each in the same mode).
    pub fn resolve_in(&self, id: TokenId, mode: &str) -> Result<Resolved, Broken> {
        let kind = self.tokens.get(&id).ok_or(Broken::Missing)?.kind;
        let mut at = id;
        for _ in 0..MAX_DEPTH {
            let token = self.tokens.get(&at).ok_or(Broken::Missing)?;
            if token.kind != kind {
                return Err(Broken::WrongKind);
            }
            let value = token.values.get(mode).or_else(|| self.modes.first().and_then(|m| token.values.get(m))).ok_or(Broken::NoValue)?;
            match (*value, kind) {
                (TokenValue::Color(c), TokenKind::Color) => return Ok(Resolved::Color(c)),
                (TokenValue::Number(n), TokenKind::Number) => return Ok(Resolved::Number(n)),
                (TokenValue::Alias { alias }, _) => at = alias,
                _ => return Err(Broken::WrongKind),
            }
        }
        Err(Broken::Cycle)
    }

    /// The tokens that alias `id`, directly.
    pub fn aliases_of(&self, id: TokenId) -> Vec<TokenId> {
        self.tokens.iter().filter(|(_, t)| t.values.values().any(|v| *v == TokenValue::Alias { alias: id })).map(|(other, _)| *other).collect()
    }
}

/// Writes the values of `w`'s bound tokens into its properties (an unresolvable token leaves its
/// property as it was), then does the same for its children.
pub fn apply(w: &mut Widget, tokens: &Tokens) {
    for (property, id) in w.tokens.clone() {
        if let Ok(value) = tokens.resolve(id) {
            write(w, &property, value);
        }
    }
    for c in &mut w.children {
        apply(c, tokens);
    }
}

/// `value` written into `w`'s `property` (one of [`BINDABLE`]).
fn write(w: &mut Widget, property: &str, value: Resolved) {
    let s = &mut w.style;
    match (property, value) {
        ("fill", Resolved::Color(c)) => s.fill = Some(c),
        ("stroke", Resolved::Color(c)) => s.stroke = Some(c),
        ("textColor", Resolved::Color(c)) => s.text_color = c,
        ("strokeWidth", Resolved::Number(n)) => s.stroke_width = n.max(0.0),
        ("cornerRadius", Resolved::Number(n)) => s.corner_radius = n.max(0.0),
        ("fontSize", Resolved::Number(n)) => s.font_size = n.max(1.0),
        ("gap", Resolved::Number(n)) => {
            if let Some(l) = &mut w.layout {
                l.gap = n.max(0.0);
            }
        }
        ("padding", Resolved::Number(n)) => {
            if let Some(l) = &mut w.layout {
                l.padding = Insets::uniform(n.max(0.0));
            }
        }
        _ => {}
    }
}

/// What `w`'s `property` holds now, as a token value would be.
pub fn read(w: &Widget, property: &str) -> Option<Resolved> {
    let s = &w.style;
    Some(match property {
        "fill" => Resolved::Color(s.fill?),
        "stroke" => Resolved::Color(s.stroke?),
        "textColor" => Resolved::Color(s.text_color),
        "strokeWidth" => Resolved::Number(s.stroke_width),
        "cornerRadius" => Resolved::Number(s.corner_radius),
        "fontSize" => Resolved::Number(s.font_size),
        "gap" => Resolved::Number(w.layout?.gap),
        "padding" => Resolved::Number(w.layout?.padding.top),
        _ => return None,
    })
}

/// Unbinds each property of `w` (not its children) whose value no longer matches its token: a
/// value set by hand wins over the token, as in other design tools.
pub fn detach_changed(w: &mut Widget, tokens: &Tokens) {
    let stale: Vec<String> = w
        .tokens
        .iter()
        .filter(|(property, id)| match (tokens.resolve(**id), read(w, property)) {
            (Ok(Resolved::Color(t)), Some(Resolved::Color(v))) => t != v,
            (Ok(Resolved::Number(t)), Some(Resolved::Number(v))) => (t - v).abs() >= 1e-9,
            // A broken token keeps its binding, so the audit can show it.
            (Err(_), _) => false,
            _ => true,
        })
        .map(|(property, _)| property.clone())
        .collect();
    for property in stale {
        w.tokens.remove(&property);
    }
}

/// The WCAG contrast ratio of two colours (1 to 21), their alpha ignored.
pub fn contrast(a: Color, b: Color) -> f64 {
    let lum = |c: Color| {
        let ch = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * ch(c.r) + 0.7152 * ch(c.g) + 0.0722 * ch(c.b)
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

impl Stack {
    /// Writes every bound property's token value, on every card and background.
    pub fn apply_tokens(&mut self) {
        let tokens = self.tokens.clone();
        for w in self.cards.iter_mut().flat_map(|c| c.widgets.iter_mut()).chain(self.backgrounds.iter_mut().flat_map(|b| b.widgets.iter_mut())) {
            apply(w, &tokens);
        }
    }

    /// How many bindings point at each token.
    pub fn token_uses(&self) -> BTreeMap<TokenId, usize> {
        let mut uses = BTreeMap::new();
        for w in self.cards.iter().flat_map(|c| c.widgets.iter()).chain(self.backgrounds.iter().flat_map(|b| b.widgets.iter())) {
            w.walk(&mut |w| {
                for id in w.tokens.values() {
                    *uses.entry(*id).or_insert(0) += 1;
                }
            });
        }
        uses
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use hs_geom::{Color, Rect};

    use super::{Broken, Resolved, Token, TokenKind, TokenValue, Tokens, apply, contrast, detach_changed};
    use crate::{TokenId, Widget, WidgetId, WidgetKind};

    fn color_token(name: &str, values: &[(&str, TokenValue)]) -> Token {
        Token { name: name.into(), kind: TokenKind::Color, values: values.iter().map(|(m, v)| (m.to_string(), *v)).collect() }
    }

    fn sample() -> Tokens {
        let (white, ink) = (Color::WHITE, Color::rgb(0x20, 0x2b, 0x38));
        let mut tokens = BTreeMap::new();
        tokens.insert(TokenId(1), color_token("color/surface", &[("light", TokenValue::Color(white)), ("dark", TokenValue::Color(ink))]));
        tokens.insert(TokenId(2), color_token("color/card", &[("light", TokenValue::Alias { alias: TokenId(1) })]));
        tokens.insert(TokenId(3), color_token("loop/a", &[("light", TokenValue::Alias { alias: TokenId(4) })]));
        tokens.insert(TokenId(4), color_token("loop/b", &[("light", TokenValue::Alias { alias: TokenId(3) })]));
        tokens.insert(TokenId(5), color_token("gone", &[("light", TokenValue::Alias { alias: TokenId(99) })]));
        tokens.insert(
            TokenId(6),
            Token { name: "radius/md".into(), kind: TokenKind::Number, values: [("light".to_string(), TokenValue::Number(8.0))].into() },
        );
        tokens.insert(TokenId(7), color_token("color/wrong", &[("light", TokenValue::Alias { alias: TokenId(6) })]));
        Tokens { modes: vec!["light".into(), "dark".into()], mode: "light".into(), tokens }
    }

    #[test]
    fn aliases_and_modes_resolve_and_broken_ones_say_why() {
        let mut t = sample();
        assert_eq!(t.resolve(TokenId(2)), Ok(Resolved::Color(Color::WHITE)), "an alias");
        t.mode = "dark".into();
        // The alias has no dark value of its own: it falls back to its light one, an alias,
        // followed in the dark mode.
        assert_eq!(t.resolve(TokenId(2)), Ok(Resolved::Color(Color::rgb(0x20, 0x2b, 0x38))));
        assert_eq!(t.resolve(TokenId(3)), Err(Broken::Cycle));
        assert_eq!(t.resolve(TokenId(5)), Err(Broken::Missing));
        assert_eq!(t.resolve(TokenId(7)), Err(Broken::WrongKind));
        assert_eq!(t.resolve(TokenId(42)), Err(Broken::Missing));
        assert_eq!(t.resolve(TokenId(6)), Ok(Resolved::Number(8.0)));
        assert_eq!(t.aliases_of(TokenId(1)), vec![TokenId(2)]);
    }

    #[test]
    fn bound_properties_take_token_values_and_a_hand_edit_detaches() {
        let t = sample();
        let mut w = Widget::new(WidgetId(10), WidgetKind::Rectangle, "Card", Rect::new(0.0, 0.0, 100.0, 50.0));
        w.tokens.insert("fill".into(), TokenId(2));
        w.tokens.insert("cornerRadius".into(), TokenId(6));
        w.tokens.insert("stroke".into(), TokenId(3));
        apply(&mut w, &t);
        assert_eq!((w.style.fill, w.style.corner_radius), (Some(Color::WHITE), 8.0));
        assert_eq!(w.style.stroke, None, "a broken token leaves the property alone");
        // Set by hand: the fill no longer matches its token and lets go; the radius stays bound.
        w.style.fill = Some(Color::BLACK);
        detach_changed(&mut w, &t);
        assert_eq!(w.tokens.keys().map(String::as_str).collect::<Vec<_>>(), vec!["cornerRadius", "stroke"]);
    }

    #[test]
    fn contrast_is_wcags() {
        assert!((contrast(Color::BLACK, Color::WHITE) - 21.0).abs() < 1e-9);
        assert!((contrast(Color::WHITE, Color::WHITE) - 1.0).abs() < 1e-9);
        // #767676 on white is the classic just-passing grey (4.54).
        assert!((contrast(Color::rgb(0x76, 0x76, 0x76), Color::WHITE) - 4.54).abs() < 0.01);
    }
}

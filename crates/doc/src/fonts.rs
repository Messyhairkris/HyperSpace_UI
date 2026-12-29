//! Fonts, as a person means them: a family by its name, how heavy, and slanted or not. A stack only holds that. Which
//! file it is gets found out where the stack runs: among the fonts it carries with it, or those of the computer.

use crate::{Stack, Style, Widget};

/// How heavy letters are, by the numbers fonts themselves use.
pub const WEIGHTS: [(u16, &str); 9] = [
    (100, "Thin"),
    (200, "Extra light"),
    (300, "Light"),
    (400, "Regular"),
    (500, "Medium"),
    (600, "Semibold"),
    (700, "Bold"),
    (800, "Extra bold"),
    (900, "Black"),
];
pub const REGULAR: u16 = 400;
pub const BOLD: u16 = 700;

/// What a weight is called: `Semibold` for 600, and for what is nearest to it.
pub fn weight_name(weight: u16) -> &'static str {
    WEIGHTS.iter().min_by_key(|(w, _)| w.abs_diff(weight)).map_or("Regular", |(_, name)| name)
}

/// One face of a font file: what it is called and what it can be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    pub family: String,
    /// Other names it goes by: `Sea Semibold` for the semibold of `Sea`, as older programs call it.
    pub also: Vec<String>,
    /// The lightest and the heaviest it can be drawn; the same number twice for most.
    pub weights: (u16, u16),
    pub italic: bool,
    /// Which face of its file it is: some files hold several.
    pub index: u32,
    /// What its maker says about using it, as far as it stands in the file.
    pub licence: String,
    /// Its maker marks it as not to be put into other files.
    pub restricted: bool,
}

/// The letters that are wanted.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pick {
    pub family: String,
    pub weight: u16,
    pub italic: bool,
}

impl Pick {
    /// The letters of `style` in `stack`; an empty family is the letters HyperSpace brings along.
    pub fn of(stack: &Stack, style: &Style) -> Pick {
        let family = if style.font.trim().is_empty() { &stack.font } else { &style.font };
        Pick { family: family.trim().to_string(), weight: style.font_weight, italic: style.italic }
    }

    /// The same letters, bold.
    #[must_use]
    pub fn bold(&self) -> Pick {
        Pick { weight: self.weight.max(BOLD), ..self.clone() }
    }
}

/// Which of `faces` comes nearest to `pick`: of its family, slanted if it may be, then by weight, where heavy
/// letters rather become heavier and light ones lighter, as in a browser. `None` when the family is not there.
pub fn nearest<'a>(faces: impl Iterator<Item = &'a Face> + Clone, pick: &Pick) -> Option<usize> {
    let far = |f: &Face| {
        let (low, high) = f.weights;
        let off = u32::from(pick.weight.clamp(low, high).abs_diff(pick.weight));
        let wrong_way = if pick.weight > 500 { high < pick.weight } else { low > pick.weight };
        (f.italic != pick.italic, off * 2 + u32::from(wrong_way && off > 0))
    };
    let best = |is: &dyn Fn(&Face) -> bool| faces.clone().enumerate().filter(|(_, f)| is(f)).min_by_key(|(_, f)| far(f)).map(|(i, _)| i);
    // By another of its names only when none is called so: letters and digits count, `segoeui` is `Segoe UI`.
    let plain = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let wanted = plain(&pick.family);
    best(&|f| f.family.eq_ignore_ascii_case(&pick.family))
        .or_else(|| best(&|f| plain(&f.family) == wanted || f.also.iter().any(|n| plain(n) == wanted)))
}

/// Calls `f` with every pick of the stack's objects, and the name of the object.
pub fn each_pick(stack: &Stack, f: &mut impl FnMut(Pick, &Widget)) {
    let widgets = stack.backgrounds.iter().map(|b| &b.widgets).chain(stack.cards.iter().map(|c| &c.widgets)).flatten();
    for top in widgets {
        top.walk(&mut |w| {
            let pick = Pick::of(stack, &w.style);
            if w.style.spans.iter().any(|s| s.bold) {
                f(pick.bold(), w);
            }
            f(pick, w);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{Face, Pick, nearest, weight_name};

    fn face(family: &str, weights: (u16, u16), italic: bool) -> Face {
        Face { family: family.into(), also: Vec::new(), weights, italic, index: 0, licence: String::new(), restricted: false }
    }

    #[test]
    fn the_nearest_face_is_found_as_a_browser_finds_it() {
        let faces = [
            face("Sea", (400, 400), false),
            face("Sea", (700, 700), false),
            face("Sea", (400, 400), true),
            face("Wave", (300, 900), false),
            face("Sea", (300, 300), false),
        ];
        let find = |family: &str, weight, italic| nearest(faces.iter(), &Pick { family: family.into(), weight, italic });
        assert_eq!(find("sea", 400, false), Some(0));
        assert_eq!((find("Sea", 600, false), find("Sea", 550, false), find("Sea", 900, false)), (Some(1), Some(1), Some(1)));
        assert_eq!((find("Sea", 350, false), find("Sea", 100, false)), (Some(4), Some(4)));
        assert_eq!(find("Sea", 700, true), Some(2), "slanted comes before heavy");
        assert_eq!(find("Wave", 640, true), Some(3), "one file with every weight");
        assert_eq!(find("Sand", 400, false), None);
        let named = [Face { also: vec!["Sea Shore Semibold".into()], ..face("Sea Shore", (600, 600), false) }];
        let find = |family: &str| nearest(named.iter(), &Pick { family: family.into(), weight: 400, italic: false });
        assert_eq!((find("seashore"), find("Sea-Shore Semibold"), find("Sea")), (Some(0), Some(0), None));
        assert_eq!((weight_name(400), weight_name(690), weight_name(1000)), ("Regular", "Bold", "Black"));
    }
}

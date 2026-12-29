//! The screen a stack is made for: a phone, a tablet, a computer, or a size of one's own. The size
//! itself is [`crate::Stack::card_size`], as every card has it; this says what the screen is called,
//! which edges its system keeps for itself, and what it is worked with, so that a tool, a person and
//! an agent all know what will not work there.

use serde::{Deserialize, Serialize};

use crate::{Insets, Rect, Size};

/// What a screen is worked with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Input {
    /// Fingers: no keyboard but the one that comes up for typing, and nothing hovers.
    Touch,
    #[default]
    Mouse,
}

impl Input {
    /// The least side of something to press: 24 with a mouse (WCAG 2.2, 2.5.8), 44 with a finger
    /// (Apple's guidelines; Android asks for 48, which its screens here say themselves).
    pub fn least(self) -> f64 {
        match self {
            Input::Touch => 44.0,
            Input::Mouse => 24.0,
        }
    }
}

/// The screen of a stack.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Screen {
    pub name: String,
    pub input: Input,
    /// The edges its system keeps for itself: the clock and the camera, the bar to swipe up from.
    #[serde(skip_serializing_if = "no_edges")]
    pub edges: Insets,
    /// The least side of something to press.
    pub least: f64,
}

fn no_edges(e: &Insets) -> bool {
    *e == Insets::default()
}

impl Screen {
    /// A screen of one's own.
    pub fn own(name: impl Into<String>, input: Input) -> Screen {
        Screen { name: name.into(), input, edges: Insets::default(), least: input.least() }
    }

    /// The part of a card of `size` that is the app's alone; `None` when that is all of it.
    pub fn free(&self, size: Size) -> Option<Rect> {
        (!no_edges(&self.edges)).then(|| self.edges.shrink(Rect::new(0.0, 0.0, size.width, size.height)))
    }
}

/// A screen people know by name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Known {
    pub name: &'static str,
    /// Phone, tablet or computer.
    pub group: &'static str,
    /// Upright, in points.
    pub size: (f64, f64),
    /// Kept by the system at the top and at the bottom, upright.
    pub bars: (f64, f64),
    pub input: Input,
    pub least: f64,
}

const fn touch(name: &'static str, group: &'static str, size: (f64, f64), bars: (f64, f64), least: f64) -> Known {
    Known { name, group, size, bars, input: Input::Touch, least }
}

const fn mouse(name: &'static str, size: (f64, f64)) -> Known {
    Known { name, group: "Computer", size, bars: (0.0, 0.0), input: Input::Mouse, least: 24.0 }
}

/// The screens to choose from. Apple's numbers are those of the model named; Android screens differ
/// from maker to maker, and these are common ones.
pub const KNOWN: [Known; 9] = [
    touch("iPhone 17", "Phone", (402.0, 874.0), (62.0, 34.0), 44.0),
    touch("iPhone SE", "Phone", (375.0, 667.0), (20.0, 0.0), 44.0),
    touch("Android phone", "Phone", (412.0, 915.0), (24.0, 24.0), 48.0),
    touch("iPad", "Tablet", (820.0, 1180.0), (24.0, 20.0), 44.0),
    touch("Android tablet", "Tablet", (800.0, 1280.0), (24.0, 24.0), 48.0),
    mouse("Laptop", (1366.0, 768.0)),
    mouse("Desktop", (1920.0, 1080.0)),
    mouse("Small window", (800.0, 600.0)),
    mouse("HyperCard, 1987", (512.0, 342.0)),
];

impl Known {
    /// The screen called `name`, in any case.
    pub fn named(name: &str) -> Option<&'static Known> {
        KNOWN.iter().find(|k| k.name.eq_ignore_ascii_case(name.trim()))
    }

    /// Its size and what it is like, upright or on its side. On a phone on its side what was kept at the top is
    /// kept at both ends: which end the camera is at depends on how it is held. A tablet turns its bar along.
    pub fn held(&self, on_its_side: bool) -> (Size, Screen) {
        let ((w, h), (top, bottom)) = (self.size, self.bars);
        let (size, edges) = if on_its_side && self.group == "Tablet" {
            (Size::new(h, w), Insets { top, right: 0.0, bottom, left: 0.0 })
        } else if on_its_side {
            (Size::new(h, w), Insets { top: 0.0, right: top, bottom, left: top })
        } else {
            (Size::new(w, h), Insets { top, right: 0.0, bottom, left: 0.0 })
        };
        (size, Screen { name: self.name.into(), input: self.input, edges, least: self.least })
    }
}

#[cfg(test)]
mod tests {
    use super::{Input, KNOWN, Known, Screen};
    use crate::{Rect, Size, Stack};

    #[test]
    fn a_phone_keeps_its_edges_upright_and_on_its_side() {
        let phone = Known::named("iphone 17").unwrap();
        let (size, screen) = phone.held(false);
        assert_eq!((size, screen.free(size)), (Size::new(402.0, 874.0), Some(Rect::new(0.0, 62.0, 402.0, 840.0))));
        let (size, screen) = phone.held(true);
        assert_eq!((size, screen.free(size)), (Size::new(874.0, 402.0), Some(Rect::new(62.0, 0.0, 812.0, 368.0))));
        let (size, screen) = Known::named("iPad").unwrap().held(true);
        assert_eq!((size, screen.free(size)), (Size::new(1180.0, 820.0), Some(Rect::new(0.0, 24.0, 1180.0, 800.0))));
        let (size, screen) = Known::named("Desktop").unwrap().held(false);
        assert_eq!((screen.input, screen.free(size)), (Input::Mouse, None));
        assert!(KNOWN.iter().all(|k| k.least >= k.input.least()));
    }

    #[test]
    fn a_stack_says_nothing_of_a_screen_it_has_not() {
        let mut s = Stack::new("t");
        assert!(!serde_json::to_string(&s).unwrap().contains("screen"));
        s.screen = Some(Screen::own("Kiosk", Input::Touch));
        let text = serde_json::to_string(&s).unwrap();
        assert!(text.contains(r#""screen":{"name":"Kiosk","input":"touch","least":44.0}"#), "{text}");
        assert_eq!(serde_json::from_str::<Stack>(&text).unwrap(), s);
    }
}

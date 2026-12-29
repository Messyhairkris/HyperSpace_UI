//! Taking parts of a library into a stack.
//!
//! A component's main is copied onto the card `Library: <name>`, or put in place of the one taken
//! earlier: its widgets keep the ids they have here, so instances follow the new look and keep what
//! each changed. Everything inside that names another object is pointed at the one here. What a
//! part is made of (its tokens, the components in it, its pictures and sounds) comes along when the
//! stack has none.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use hs_doc::components::{Component, mains, sync};
use hs_doc::library::{Library, Taken};
use hs_doc::tokens::TokenValue;
use hs_doc::{BackgroundId, CardId, ComponentId, Stack, TokenId, Widget, WidgetId};
use hs_format::StackFile;

use super::prints::{Side, media_used, of_bytes, relink};
use super::{Kind, Part, State, mark, parts};

/// What taking has done.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Taking {
    pub added: usize,
    pub updated: usize,
    pub tokens: usize,
    /// The card the library's components are on, when some are new.
    pub card: Option<CardId>,
    /// Parts not taken though the library has changed them, because they were changed here too.
    pub left: Vec<String>,
    /// Pictures and sounds that came along, and those this stack has its own of under that name.
    pub media: Vec<String>,
    pub own_media: Vec<String>,
}

/// Takes the parts `wanted` says of the library `lib` into `ours`, where it is called `name`, and
/// notes what they are. The caller says where the library's file is ([`Library::file`]).
pub fn take(ours: &mut StackFile, lib: &StackFile, name: &str, wanted: impl Fn(&Part) -> bool) -> Taking {
    let all = parts(ours, lib, name);
    let before = mains(&ours.stack);
    let mut known =
        ours.stack.libraries.iter().find(|l| l.name == name).cloned().unwrap_or_else(|| Library { name: name.into(), ..Library::default() });
    let chosen = with_needs(&all, &lib.stack, wanted);
    let is_chosen = |p: &Part| p.there.is_some_and(|there| chosen.contains(&(p.kind, there)));

    let mut done = Taking {
        left: all.iter().filter(|p| p.state == State::Changed && p.own.is_some() && !is_chosen(p)).map(|p| p.part.clone()).collect(),
        ..Taking::default()
    };
    let tokens = take_tokens(&mut ours.stack, &lib.stack, &known, &all, &chosen);
    done.tokens = chosen.iter().filter(|(k, _)| *k == Kind::Token).count();
    take_media(ours, lib, &chosen, &mut known, &mut done);
    let mut ids = Ids { tokens, ..Ids::default() };
    take_components(&mut ours.stack, &lib.stack, &known, &all, &chosen, &mut ids, &mut done);

    ours.stack.apply_tokens();
    sync(&mut ours.stack, &before);
    hs_doc::roles::apply_all(&mut ours.stack);

    remember(&mut known, lib, &all, &chosen, &ids);
    for p in all.iter().filter(|p| p.state == State::Gone) {
        // It is this stack's own from now on.
        if let (Kind::Component, Some(c)) = (p.kind, p.here.and_then(|h| ours.stack.components.get_mut(&ComponentId(h)))) {
            c.library = None;
        }
    }
    let side = Side::new(ours, Some(&known));
    let component: Vec<_> = known.components.iter().map(|t| side.component(ComponentId(t.here))).collect();
    let token: Vec<_> = known.tokens.iter().map(|t| side.token(TokenId(t.here))).collect();
    let just = |kind: Kind, t: &Taken| chosen.contains(&(kind, t.from));
    for (t, print) in known.components.iter_mut().zip(component).filter(|(t, _)| just(Kind::Component, t)) {
        t.ours = print.filter(|p| *p != t.theirs);
    }
    for (t, print) in known.tokens.iter_mut().zip(token).filter(|(t, _)| just(Kind::Token, t)) {
        t.ours = print.filter(|p| *p != t.theirs);
    }
    known.version = lib.stack.releases.last().map(|r| r.version);
    known.mark = mark(lib);
    match ours.stack.libraries.iter_mut().find(|l| l.name == name) {
        Some(l) => *l = known,
        None => ours.stack.libraries.push(known),
    }
    done
}

type Chosen = BTreeSet<(Kind, u64)>;

/// The parts wanted, and what they are made of that is not here.
fn with_needs(all: &[Part], lib: &Stack, wanted: impl Fn(&Part) -> bool) -> Chosen {
    let absent: Chosen = all.iter().filter(|p| p.here.is_none()).filter_map(|p| Some((p.kind, p.there?))).collect();
    let mut chosen = Chosen::new();
    let mut next: Vec<(Kind, u64)> = all.iter().filter(|p| p.state != State::Gone && wanted(p)).filter_map(|p| Some((p.kind, p.there?))).collect();
    while let Some(part) = next.pop() {
        if !chosen.insert(part) {
            continue;
        }
        let mut need = |part: (Kind, u64)| {
            if absent.contains(&part) {
                next.push(part);
            }
        };
        match part {
            (Kind::Token, id) => {
                for v in lib.tokens.tokens.get(&TokenId(id)).into_iter().flat_map(|t| t.values.values()) {
                    if let TokenValue::Alias { alias } = v {
                        need((Kind::Token, alias.0));
                    }
                }
            }
            (Kind::Component, id) => {
                let main = lib.components.get(&ComponentId(id)).and_then(|c| lib.find_widget(c.main));
                if let Some((_, main)) = main {
                    main.walk(&mut |w| {
                        w.instance_of.iter().for_each(|c| need((Kind::Component, c.0)));
                        let changed = w.overrides.values().filter_map(|o| o.tokens.as_ref()).flat_map(BTreeMap::values);
                        w.tokens.values().chain(changed).for_each(|t| need((Kind::Token, t.0)));
                    });
                }
            }
        }
    }
    chosen
}

/// Writes the chosen tokens and gives every token of the library that is here its id here.
fn take_tokens(st: &mut Stack, lib: &Stack, known: &Library, all: &[Part], chosen: &Chosen) -> BTreeMap<TokenId, TokenId> {
    let mut map = BTreeMap::new();
    for p in all.iter().filter(|p| p.kind == Kind::Token) {
        let Some(there) = p.there else { continue };
        let here = match p.here {
            Some(h) => h,
            None if chosen.contains(&(Kind::Token, there)) => st.alloc_id(),
            None => continue,
        };
        map.insert(TokenId(there), TokenId(here));
    }
    for m in &lib.tokens.modes {
        if !st.tokens.modes.contains(m) && chosen.iter().any(|(k, _)| *k == Kind::Token) {
            st.tokens.modes.push(m.clone());
        }
    }
    for there in chosen.iter().filter(|(k, _)| *k == Kind::Token).map(|(_, id)| TokenId(*id)) {
        let (Some(here), Some(t)) = (map.get(&there), lib.tokens.tokens.get(&there)) else { continue };
        let mut t = t.clone();
        for v in t.values.values_mut() {
            if let TokenValue::Alias { alias } = v
                && let Some(n) = map.get(alias)
            {
                *alias = *n;
            }
        }
        if let Some(old) = st.tokens.tokens.get(here) {
            let renamed = known.tokens.iter().any(|k| k.here == here.0 && k.name != old.name);
            if renamed || st.tokens.by_name(&t.name).is_some_and(|(id, _)| id != *here) {
                t.name.clone_from(&old.name);
            }
        }
        st.tokens.tokens.insert(*here, t);
    }
    map
}

/// Brings the chosen components' pictures and sounds. One this stack has of its own under the same
/// name stays; one that came from the library earlier and is as it came is brought up to date.
fn take_media(ours: &mut StackFile, lib: &StackFile, chosen: &Chosen, known: &mut Library, done: &mut Taking) {
    let mut names = BTreeSet::new();
    for (_, id) in chosen.iter().filter(|(k, _)| *k == Kind::Component) {
        let main = lib.stack.components.get(&ComponentId(*id)).and_then(|c| lib.stack.find_widget(c.main));
        names.extend(main.map(|(_, m)| media_used(m, &lib.media)).unwrap_or_default());
    }
    for name in names {
        let Some(bytes) = lib.media.get(name) else { continue };
        let print = of_bytes(bytes);
        let theirs = match ours.media.get(name) {
            None => true,
            Some(mine) if mine == bytes => {
                known.media.insert(name.into(), print);
                continue;
            }
            Some(mine) => known.media.get(name) == Some(&of_bytes(mine)),
        };
        if theirs {
            ours.media.insert(name.into(), bytes.clone());
            known.media.insert(name.into(), print);
            done.media.push(name.into());
        } else {
            done.own_media.push(name.into());
        }
    }
}

type Widgets = BTreeMap<WidgetId, WidgetId>;

/// What the library's tokens, components and the widgets of its mains are here.
#[derive(Default)]
struct Ids {
    tokens: BTreeMap<TokenId, TokenId>,
    components: BTreeMap<ComponentId, ComponentId>,
    widgets: Widgets,
}

fn take_components(st: &mut Stack, lib: &Stack, known: &Library, all: &[Part], chosen: &Chosen, ids: &mut Ids, done: &mut Taking) {
    struct New {
        here: ComponentId,
        component: Component,
        old: Option<Widget>,
        /// `None` when it comes inside another main that is taken too.
        main: Option<Widget>,
    }
    for p in all.iter().filter(|p| p.kind == Kind::Component) {
        let Some(there) = p.there else { continue };
        let here = match p.here {
            Some(h) => h,
            None if chosen.contains(&(Kind::Component, there)) => st.alloc_id(),
            None => continue,
        };
        ids.components.insert(ComponentId(there), ComponentId(here));
    }
    let taken = |there: &ComponentId| chosen.contains(&(Kind::Component, there.0));
    let mains: Vec<&Widget> = lib.components.iter().filter(|(id, _)| taken(id)).filter_map(|(_, c)| Some(lib.find_widget(c.main)?.1)).collect();

    // Every widget of every main gets its id here first: a main may hold instances of another.
    let mut new = Vec::new();
    for (there, here) in &ids.components {
        let Some((c, main)) = lib.components.get(there).and_then(|c| Some((c, lib.find_widget(c.main)?.1))) else { continue };
        let ours = st.components.get(here).cloned();
        let old = ours.as_ref().and_then(|o| st.find_widget(o.main)).map(|(_, w)| w.clone());
        let was = known.components.iter().find(|t| t.here == here.0).map(|t| &t.parts).filter(|p| !p.is_empty());
        let take = taken(there);
        match_ids(main, old.as_ref(), was, &mut ids.widgets, &mut || take.then(|| WidgetId(st.alloc_id())));
        if take {
            let mut component = Component { library: Some(known.name.clone()), ..c.clone() };
            if let Some(o) = ours.filter(|o| known.components.iter().any(|t| t.here == here.0 && t.name != o.name)) {
                component.name = o.name;
            }
            let inside = mains.iter().any(|m| m.id != main.id && m.find(main.id).is_some());
            new.push(New { here: *here, component, old, main: (!inside).then(|| main.clone()) });
        }
    }

    for n in &mut new {
        if let Some(main) = &mut n.main {
            main.walk_mut(&mut |w| settle(w, lib, ids));
        }
        if let Some(id) = ids.widgets.get(&n.component.main) {
            n.component.main = *id;
        }
        n.component.properties.retain_mut(|p| match ids.widgets.get(&p.part) {
            Some(id) => {
                p.part = *id;
                true
            }
            None => false,
        });
    }

    let mut place: Option<(CardId, Placer)> = None;
    for n in new {
        *(if n.old.is_some() { &mut done.updated } else { &mut done.added }) += 1;
        st.components.insert(n.here, n.component);
        let Some(mut main) = n.main else { continue };
        if let Some((target, origin)) = n.old.as_ref().and_then(|o| st.find_widget_mut(o.id).map(|t| (t, o.frame.origin()))) {
            main.frame = main.frame + (origin - main.frame.origin());
            main.walk_mut(&mut |w| w.plan = target.find(w.id).map(|o| o.plan.clone()).unwrap_or_default());
            *target = main;
            continue;
        }
        if place.is_none() {
            place = library_card(st, &known.name).map(|card| (card, Placer::new(st, card)));
        }
        if let Some((card, placer)) = &mut place {
            placer.put(&mut main);
            if let Some(c) = st.card_mut(*card) {
                c.widgets.push(main);
            }
        }
    }
    done.card = place.map(|(card, _)| card);
}

/// Points what `w`, a widget of one of `lib`'s mains, names at what it is here.
fn settle(w: &mut Widget, lib: &Stack, Ids { tokens, components, widgets }: &Ids) {
    let bound = |t: BTreeMap<String, TokenId>| t.into_iter().filter_map(|(k, t)| Some((k, *tokens.get(&t)?))).collect();
    if let Some(id) = widgets.get(&w.id) {
        w.id = *id;
    }
    // What they wrote while making it is theirs.
    w.plan = hs_doc::Plan::default();
    w.tokens = bound(std::mem::take(&mut w.tokens));
    w.instance_of = w.instance_of.and_then(|c| components.get(&c).copied());
    w.master = w.master.and_then(|m| widgets.get(&m).copied());
    w.overrides = std::mem::take(&mut w.overrides)
        .into_iter()
        .filter_map(|(part, mut o)| {
            o.tokens = o.tokens.map(bound);
            Some((*widgets.get(&part)?, o))
        })
        .collect();
    // What mirrors a part its component here does not have goes: the instance is made again from
    // the component it follows here.
    w.children.retain(|c| c.master.is_none_or(|m| widgets.contains_key(&m)));
    relink(&mut w.logic, lib, |id| widgets.get(&id).copied());
}

/// Gives `w`, a main of the library, and its parts their ids here, in `ids`: the ids their
/// counterparts in `old`, the main here, have. Which is whose counterpart is in `was` when the stack
/// remembers it; otherwise it is the one at the same place, of the same kind. `fresh` gives an id to
/// a widget that has none, or nothing when the main is not being taken.
fn match_ids(w: &Widget, old: Option<&Widget>, was: Option<&Widgets>, ids: &mut Widgets, fresh: &mut impl FnMut() -> Option<WidgetId>) {
    let mut free = BTreeMap::new();
    if let Some(old) = old {
        old.walk(&mut |o| {
            free.insert(o.id, o.kind);
        });
        // The main is the main, whatever the library has made of it.
        free.remove(&old.id);
        ids.insert(w.id, old.id);
    }
    fn go(
        w: &Widget,
        old: Option<&Widget>,
        was: Option<&Widgets>,
        free: &mut BTreeMap<WidgetId, hs_doc::WidgetKind>,
        ids: &mut Widgets,
        fresh: &mut impl FnMut() -> Option<WidgetId>,
    ) {
        if let Entry::Vacant(place) = ids.entry(w.id) {
            let found = match was {
                Some(was) => was.get(&w.id).copied(),
                None => old.map(|o| o.id),
            };
            let same = found.filter(|id| free.get(id) == Some(&w.kind));
            same.iter().for_each(|id| {
                free.remove(id);
            });
            if let Some(id) = same.or_else(&mut *fresh) {
                place.insert(id);
            }
        }
        for (i, c) in w.children.iter().enumerate() {
            go(c, old.and_then(|o| o.children.get(i)), was, free, ids, fresh);
        }
    }
    go(w, old, was, &mut free, ids, fresh);
}

/// Notes what each part is that was taken, or that the library and this stack have just the same.
fn remember(known: &mut Library, lib: &StackFile, all: &[Part], chosen: &Chosen, ids: &Ids) {
    let theirs = Side::new(lib, None);
    let note = |p: &Part, list: &mut Vec<Taken>, here: u64, theirs: Option<String>, parts: Widgets| {
        let Some((from, theirs)) = p.there.zip(theirs) else { return };
        // Taken once more after it was deleted here, it is another thing here.
        list.retain(|t| t.here == here || (t.from != from && t.name != p.name));
        let taken = Taken { name: p.name.clone(), from, here, theirs, ours: None, parts };
        match list.iter_mut().find(|t| t.here == here) {
            Some(t) => {
                let ours = t.ours.take();
                *t = Taken { ours, ..taken };
            }
            None => list.push(taken),
        }
    };
    for p in all {
        let Some(there) = p.there else {
            let list = if p.kind == Kind::Component { &mut known.components } else { &mut known.tokens };
            list.retain(|t| Some(t.here) != p.here);
            continue;
        };
        if !chosen.contains(&(p.kind, there)) && p.state != State::Same {
            continue;
        }
        match p.kind {
            Kind::Token => {
                if let Some(here) = ids.tokens.get(&TokenId(there)) {
                    note(p, &mut known.tokens, here.0, theirs.token(TokenId(there)), Widgets::new());
                }
            }
            Kind::Component => {
                let there = ComponentId(there);
                let main = lib.stack.components.get(&there).and_then(|c| lib.stack.find_widget(c.main));
                let (Some((_, main)), Some(here)) = (main, ids.components.get(&there)) else { continue };
                let mut parts = Widgets::new();
                main.walk(&mut |w| {
                    if let Some(id) = ids.widgets.get(&w.id) {
                        parts.insert(w.id, *id);
                    }
                });
                note(p, &mut known.components, here.0, theirs.component(there), parts);
            }
        }
    }
}

/// The card named `Library: name`, made at the end of the stack when there is none.
fn library_card(st: &mut Stack, name: &str) -> Option<CardId> {
    let title = format!("Library: {name}");
    if let Some(c) = st.cards.iter().find(|c| c.name == title) {
        return Some(c.id);
    }
    let last = st.cards.last()?;
    let (last, background): (CardId, BackgroundId) = (last.id, last.background);
    let id = st.add_card(Some(last), background)?;
    if let Some(c) = st.card_mut(id) {
        c.name = title;
    }
    Some(id)
}

/// Lays new mains out in rows on the library card, below whatever is already there.
struct Placer {
    x: f64,
    y: f64,
    row: f64,
    width: f64,
}

impl Placer {
    const MARGIN: f64 = 24.0;

    fn new(st: &Stack, card: CardId) -> Placer {
        let bottom = st.card(card).map_or(0.0, |c| c.widgets.iter().map(|w| w.frame.y1).fold(0.0, f64::max));
        Placer { x: Self::MARGIN, y: bottom + Self::MARGIN, row: 0.0, width: st.card_size.width }
    }

    fn put(&mut self, w: &mut Widget) {
        let (fw, fh) = (w.frame.width(), w.frame.height());
        if self.x > Self::MARGIN && self.x + fw > self.width - Self::MARGIN {
            self.x = Self::MARGIN;
            self.y += self.row + Self::MARGIN;
            self.row = 0.0;
        }
        w.frame = w.frame + hs_geom::Vec2::new(self.x - w.frame.x0, self.y - w.frame.y0);
        self.x += fw + Self::MARGIN;
        self.row = self.row.max(fh);
    }
}

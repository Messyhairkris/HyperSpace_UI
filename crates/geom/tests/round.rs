//! Arrows that go round what stands in the way.

use hs_geom::arrows::{Arrow, Rect, Route, Side, routes, routes_round};
use hs_geom::detour::{End, hits, way};

const STUB: f64 = 30.0;

/// Cards of 180 by 120 in rows of three, as the map puts them, and the room each keeps.
fn cards(n: usize) -> (Vec<Rect>, Vec<Rect>) {
    let card = |i: usize| {
        let (x, y) = ((i % 3) as f64 * 308.0, (i / 3) as f64 * 210.0);
        Rect { x0: x, y0: y, x1: x + 180.0, y1: y + 120.0 }
    };
    let boxes: Vec<Rect> = (0..n).map(card).collect();
    let rooms = boxes.iter().map(|b| Rect { y0: b.y0 - 20.0, y1: b.y1 + 38.0, ..*b }).collect();
    (boxes, rooms)
}

fn on_side(p: (f64, f64), side: Side, b: Rect) -> bool {
    let close = |a: f64, b: f64| (a - b).abs() < 1e-6;
    let (across, down) = (p.0 >= b.x0 && p.0 <= b.x1, p.1 >= b.y0 && p.1 <= b.y1);
    match side {
        Side::Left => close(p.0, b.x0) && down,
        Side::Right => close(p.0, b.x1) && down,
        Side::Top => close(p.1, b.y0) && across,
        Side::Bottom => close(p.1, b.y1) && across,
    }
}

/// Every line level or upright, from the side it says to the side it says, and through no card but its own.
fn proper(route: &Route, a: Arrow, boxes: &[Rect], rooms: &[Rect]) {
    let p = &route.points;
    assert!(on_side(p[0], route.leaves, boxes[a.from]), "{a:?} starts off its card: {route:?}");
    assert!(on_side(p[p.len() - 1], route.enters, boxes[a.to]), "{a:?} ends off its card: {route:?}");
    for l in p.windows(2) {
        assert!((l[0].0 - l[1].0).abs() < 1e-6 || (l[0].1 - l[1].1).abs() < 1e-6, "{a:?} goes aslant: {route:?}");
        for (i, r) in rooms.iter().enumerate() {
            assert!(i == a.from || i == a.to || !hits(l[0], l[1], *r), "{a:?} goes through card {i}: {route:?}");
        }
        for i in [a.from, a.to] {
            assert!(!hits(l[0], l[1], boxes[i]), "{a:?} goes through its own card: {route:?}");
        }
    }
}

#[test]
fn an_arrow_to_the_card_after_the_next_goes_round_the_one_between() {
    let (boxes, rooms) = cards(3);
    let a = Arrow { from: 0, to: 2 };
    let plain = routes(&boxes, &[a], STUB).remove(0).unwrap();
    assert!(plain.points.windows(2).any(|l| hits(l[0], l[1], boxes[1])), "the plain one goes through");
    let route = routes_round(&boxes, &rooms, &[a], STUB).remove(0).unwrap();
    proper(&route, a, &boxes, &rooms);
    // Its words are not on a card either.
    assert!(!boxes.iter().any(|b| hits(route.label, route.label, *b)), "{route:?}");
}

#[test]
fn an_arrow_with_nothing_in_its_way_is_as_it_was() {
    let (boxes, rooms) = cards(6);
    let all = [Arrow { from: 0, to: 1 }, Arrow { from: 1, to: 4 }, Arrow { from: 5, to: 4 }, Arrow { from: 3, to: 3 }];
    assert_eq!(routes_round(&boxes, &rooms, &all, STUB), routes(&boxes, &all, STUB));
}

#[test]
fn every_arrow_between_nine_cards_is_clear_of_the_others() {
    let (boxes, rooms) = cards(9);
    let all: Vec<Arrow> = (0..81).map(|i| Arrow { from: i / 9, to: i % 9 }).filter(|a| a.from != a.to).collect();
    for a in &all {
        proper(&routes_round(&boxes, &rooms, &[*a], STUB).remove(0).unwrap(), *a, &boxes, &rooms);
    }
    for (route, a) in routes_round(&boxes, &rooms, &all, STUB).iter().zip(&all) {
        proper(route.as_ref().unwrap(), *a, &boxes, &rooms);
    }
}

#[test]
fn arrows_that_go_round_one_card_keep_apart() {
    let (boxes, rooms) = cards(3);
    let all = [Arrow { from: 0, to: 2 }, Arrow { from: 0, to: 2 }];
    let both = routes_round(&boxes, &rooms, &all, STUB);
    assert_ne!(both[0].as_ref().unwrap().label, both[1].as_ref().unwrap().label);
}

#[test]
fn a_card_shut_in_is_reached_all_the_same() {
    // Around the first card are four that touch each other's corners.
    let r = |x0: f64, y0: f64, x1: f64, y1: f64| Rect { x0, y0, x1, y1 };
    let boxes = [
        r(0.0, 0.0, 10.0, 10.0),
        r(200.0, 0.0, 210.0, 10.0),
        r(-50.0, -60.0, 60.0, -40.0),
        r(-50.0, 40.0, 60.0, 60.0),
        r(-60.0, -60.0, -40.0, 60.0),
        r(40.0, -60.0, 60.0, 60.0),
    ];
    let a = Arrow { from: 0, to: 1 };
    let route = routes_round(&boxes, &boxes, &[a], 8.0).remove(0).unwrap();
    assert_eq!(Some(route), routes(&boxes, &[a], 8.0).remove(0), "straight through, as there is no way round");
}

#[test]
fn cards_that_are_not_there_have_no_arrow() {
    let (boxes, _) = cards(2);
    let nan = Rect { x0: f64::NAN, y0: 0.0, x1: 1.0, y1: 1.0 };
    let all = [Arrow { from: 0, to: 7 }, Arrow { from: 2, to: 0 }, Arrow { from: 0, to: 1 }];
    let with = [boxes[0], boxes[1], nan];
    // No rooms given: the boxes themselves.
    let out = routes_round(&with, &[], &all, f64::NAN);
    assert!(out[0].is_none() && out[1].is_none() && out[2].is_some());
    let end = End { at: (0.0, 60.0), side: Side::Left, room: nan };
    assert!(way(&[end], &[end], &[], 5.0).is_none());
}

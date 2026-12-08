// The Start page's pattern cards: level rows and action buttons on one line.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The pattern cards on Start wrap into as many columns as fit. Every card in a row is as tall as the
//! tallest (Quill's included, which has the longest text), and the buttons of a row are on one line,
//! at the bottom of their cards.

mod common;

use common::{app, shown_sized};
use lintel_core::geometry::Rect;
use lintel_core::id::{WidgetId, key_of};
use lintel_test::Harness;
use lintel_tokens::ThemeId;
use remix_app::app::{RemixBuilder, Screen};

/// A card's padding, `space-4`.
const PADDING: f64 = 16.0;

fn start(width: f64) -> Harness<RemixBuilder> {
	shown_sized(
		app(None, Screen::Start),
		ThemeId::Afterglow,
		"en-CA",
		width,
		1000.0,
	)
}

/// The boxes of the pattern cards, in order, found by their keys under whichever element holds them.
fn cards(ui: &mut Harness<RemixBuilder>) -> Vec<Rect> {
	let ids = ui.runtime().ids();
	let key = |n: usize| key_of(("pattern", n));
	let grid = ids
		.iter()
		.copied()
		.find(|id: &WidgetId| ui.runtime().rect_of(id.keyed(key(0))).is_some())
		.expect("the cards share a parent");
	(0..)
		.map_while(|n| ui.runtime().rect_of(grid.keyed(key(n))))
		.collect()
}

/// The bottom edge of the lowest button inside each card.
fn button_bottoms(ui: &mut Harness<RemixBuilder>, cards: &[Rect]) -> Vec<f64> {
	let update = ui.runtime().accessibility();
	cards
		.iter()
		.map(|card| {
			update
				.nodes
				.iter()
				.filter(|(_, node)| node.role() == accesskit::Role::Button)
				.filter_map(|(_, node)| node.bounds())
				.filter(|bounds| {
					bounds.y0 >= card.y0 && bounds.y1 <= card.y1 && bounds.x0 >= card.x0
				})
				.map(|bounds| bounds.y1)
				.fold(f64::MIN, f64::max)
		})
		.collect()
}

fn rows(cards: &[Rect]) -> Vec<Vec<usize>> {
	let mut rows: Vec<Vec<usize>> = Vec::new();
	for (n, card) in cards.iter().enumerate() {
		match rows.last_mut() {
			Some(row) if (cards[row[0]].y0 - card.y0).abs() < 0.5 => row.push(n),
			_ => rows.push(vec![n]),
		}
	}
	rows
}

fn assert_level(width: f64) -> usize {
	let mut ui = start(width);
	let cards = cards(&mut ui);
	assert!(
		cards.len() >= 6,
		"the page has its pattern cards: {}",
		cards.len()
	);
	let bottoms = button_bottoms(&mut ui, &cards);
	let rows = rows(&cards);
	for row in &rows {
		for n in row {
			assert!(
				(cards[*n].height() - cards[row[0]].height()).abs() < 0.5,
				"card {n} is as tall as card {}: {cards:?}",
				row[0]
			);
			assert!(
				(bottoms[*n] - bottoms[row[0]]).abs() < 0.5,
				"button {n} is on the line of button {}: {bottoms:?}",
				row[0]
			);
			assert!(
				(cards[*n].y1 - PADDING - bottoms[*n]).abs() < 1.0,
				"the button is at the bottom of card {n}: {:?} {}",
				cards[*n],
				bottoms[*n]
			);
		}
	}
	rows[0].len()
}

#[test]
fn the_cards_are_level_with_their_buttons_on_one_line_at_the_usual_width() {
	let columns = assert_level(1180.0);
	assert!(columns >= 3, "{columns} columns at 1180");
}

#[test]
fn the_cards_stay_level_when_the_window_is_narrower_and_wrap() {
	let wide = assert_level(1180.0);
	let narrow = assert_level(760.0);
	assert!(narrow < wide, "{narrow} columns at 760, {wide} at 1180");
}

// A fixed-column table: a header row, rows of cells and a role the accessibility tree reports.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A fixed-column table (RMX-37). Lintel's lists have one text column and a detail, so S4 and S7's tables are
//! built from Lintel's `row` and `column` with a header, a separator between rows and one root widget that
//! reports the role `Table` with the table's name. Cells are elements, so a cell may hold a button.

use accesskit::{Node, Role};
use lintel_core::element::Element;
use lintel_core::layout::{Align, Dim, Padding, Space, column, row};
use lintel_core::reference::{Label, LabelTone};
use lintel_core::widget::{Access, AccessCx, Widget};
use lintel_i18n::UiText;
use lintel_widgets::separator::Separator;

/// One column: its heading and how wide it is.
#[derive(Clone, Debug)]
pub struct Col {
	/// The heading.
	pub title: UiText,
	/// A fixed width in logical pixels, or `None` for a column that takes the rest.
	pub width: Option<f32>,
	/// Whether the column holds the row's buttons, which need no heading when the row is stacked.
	pub action: bool,
}

impl Col {
	/// A column of a fixed width.
	pub fn fixed(title: UiText, width: f32) -> Col {
		Col {
			title,
			width: Some(width),
			action: false,
		}
	}

	/// A column of buttons of a fixed width.
	pub fn action(title: UiText, width: f32) -> Col {
		Col {
			title,
			width: Some(width),
			action: true,
		}
	}

	/// A column that takes what the fixed ones leave.
	pub fn flexible(title: UiText) -> Col {
		Col {
			title,
			width: None,
			action: false,
		}
	}
}

thread_local! {
	static TEXT_SCALE: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

/// What a flexible column keeps at the least, before the table stacks its rows.
const FLEXIBLE_MIN: f32 = 150.0;

/// How wide the heading of a stacked row's line is.
const STACKED_TITLE: f32 = 120.0;

/// Whether `columns` do not fit the room: the table then stacks each row, one line to a cell, instead of running past the window.
fn stacked(columns: &[Col]) -> bool {
	let fixed: f32 = columns.iter().filter_map(|col| col.width).map(scaled).sum();
	let flexible = columns.iter().filter(|col| col.width.is_none()).count() as f32;
	let gaps = columns.len().saturating_sub(1) as f32 * 12.0;
	crate::ui::room() < fixed + flexible * scaled(FLEXIBLE_MIN) + gaps
}
/// Sets the text scale the next tables and status rows are laid out for; the window's view sets it each time it builds.
pub fn set_text_scale(scale: f32) {
	TEXT_SCALE.with(|cell| cell.set(scale.clamp(1.0, 2.0)));
}

/// A column width in logical pixels at the current text scale: a fixed width grows with large text, so a column's
/// words do not run into the next.
pub fn scaled(width: f32) -> f32 {
	width * TEXT_SCALE.with(std::cell::Cell::get)
}

struct TableRoot {
	label: UiText,
	rows: usize,
}

impl<Msg: 'static> Widget<Msg> for TableRoot {
	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Table);
		node.set_label(self.label.resolve());
		node.set_row_count(self.rows);
		Some(Access::new(node))
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

fn sized<Msg: 'static>(cell: Element<Msg>, width: Option<f32>) -> Element<Msg> {
	match width {
		// A fixed column gives way, proportionally, when the table is narrower than its columns: down to its longest word.
		Some(width) => cell.width(Dim::Px(scaled(width))).shrink(1.0),
		None => cell.grow(1.0).min_width(Dim::Px(0.0)),
	}
}

/// A text cell.
pub fn text<Msg: 'static>(value: impl Into<String>) -> Element<Msg> {
	Label::new(UiText::data(value)).into()
}

/// A muted text cell.
pub fn muted<Msg: 'static>(value: UiText) -> Element<Msg> {
	Label::new(value).tone(LabelTone::Muted).into()
}

/// A table named `label`: a header row from `columns`, then one row of cells for each of `rows`.
pub fn table<Msg: 'static>(
	label: UiText,
	columns: &[Col],
	rows: Vec<Vec<Element<Msg>>>,
) -> Element<Msg> {
	if stacked(columns) {
		return stacked_table(label, columns, rows);
	}
	let header = row(columns.iter().map(|col| {
		sized(
			Label::new(col.title.clone())
				.style("ui-sm")
				.tone(LabelTone::Muted)
				.into(),
			col.width,
		)
	}))
	.gap(Space::S3)
	.padding(Padding::symmetric(Space::S2, Space::S1));
	let count = rows.len();
	let mut children: Vec<Element<Msg>> = vec![header, Separator::horizontal().into()];
	for cells in rows {
		children.push(
			row(cells
				.into_iter()
				.zip(columns.iter())
				.map(|(cell, col)| sized(cell, col.width)))
			.gap(Space::S3)
			.align(Align::Center)
			.padding(Padding::symmetric(Space::S2, Space::S1)),
		);
		children.push(Separator::horizontal().into());
	}
	Element::new(TableRoot { label, rows: count })
		.child(column(children).align(Align::Stretch).grow(1.0))
}

/// The table with each row stacked: the first cell on a line of its own, then a muted heading and the cell for each of the
/// others, and the buttons last.
fn stacked_table<Msg: 'static>(
	label: UiText,
	columns: &[Col],
	rows: Vec<Vec<Element<Msg>>>,
) -> Element<Msg> {
	let count = rows.len();
	let mut children: Vec<Element<Msg>> = vec![Separator::horizontal().into()];
	for cells in rows {
		let mut lines: Vec<Element<Msg>> = Vec::new();
		let mut buttons: Vec<Element<Msg>> = Vec::new();
		for (index, (cell, col)) in cells.into_iter().zip(columns.iter()).enumerate() {
			if col.action {
				buttons.push(cell.align_self(Align::Start));
			} else if index == 0 {
				lines.push(cell);
			} else {
				lines.push(
					row([
						Element::from(
							Label::new(col.title.clone())
								.style("ui-sm")
								.tone(LabelTone::Muted),
						)
						.width(Dim::Px(scaled(STACKED_TITLE)))
						.shrink(0.0),
						cell.grow(1.0).min_width(Dim::Px(0.0)),
					])
					.gap(Space::S3)
					.align(Align::Start),
				);
			}
		}
		lines.extend(buttons);
		children.push(
			column(lines)
				.gap(Space::S1)
				.padding(Padding::symmetric(Space::S2, Space::S2))
				.align(Align::Stretch),
		);
		children.push(Separator::horizontal().into());
	}
	Element::new(TableRoot { label, rows: count })
		.child(column(children).align(Align::Stretch).grow(1.0))
		.min_width(Dim::Px(0.0))
}

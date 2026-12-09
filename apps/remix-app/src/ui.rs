// Small view helpers the screens and dialogs share.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Small view helpers: wrapped text, headings, a labelled row, and the widths the screens are drawn for.

use lintel_core::element::Element;
use lintel_core::layout::{Align, Dim, Space, column, row};
use lintel_core::reference::{Label, LabelTone};
use lintel_i18n::UiText;
use lintel_widgets::heading::Heading;

/// The content column's widest, in logical pixels (`docs/app-screens.md`).
pub const CONTENT_WIDTH: f32 = 960.0;

/// The width long text wraps at. The layout engine measures a label with no width on one line, so every label
/// that may run long (and every label can, in the longer pseudo-locale) is given one.
pub const TEXT_WIDTH: f32 = 640.0;

/// The width of the label column in a form row.
pub const LABEL_WIDTH: f32 = 150.0;

/// The width of a text field.
pub const FIELD_WIDTH: f32 = 340.0;

thread_local! {
	static ROOM: std::cell::Cell<f32> = const { std::cell::Cell::new(f32::MAX) };
}

/// Sets the width in logical pixels the next screen's content has; the window's view sets it each time it builds.
pub fn set_room(width: f32) {
	ROOM.with(|cell| cell.set(width));
}

/// The width in logical pixels the content has: what the window leaves beside the sidebar, at most [`CONTENT_WIDTH`].
pub fn room() -> f32 {
	ROOM.with(std::cell::Cell::get)
}

/// The room below which a form row puts its label above its control and a row of choices stands in a column.
pub const NARROW: f32 = 560.0;

/// Whether the content is narrow (see [`NARROW`]).
pub fn narrow() -> bool {
	room() < NARROW
}

/// The narrowest a control may be squeezed to when the window is narrow.
pub const CONTROL_MIN_WIDTH: f32 = 120.0;

/// `label` wrapped at [`TEXT_WIDTH`], or at the width the page has when that is less.
pub fn wrapped<Msg: 'static>(label: Label) -> Element<Msg> {
	flexible(label, TEXT_WIDTH)
}

/// `element` as wide as it wants up to `width`, narrower when its row or column is, so its words wrap instead of running past the
/// window's edge.
pub fn flexible<Msg: 'static>(element: impl Into<Element<Msg>>, width: f32) -> Element<Msg> {
	element.into().max_width(Dim::Px(width))
}

/// A paragraph of body text.
pub fn para<Msg: 'static>(text: UiText) -> Element<Msg> {
	wrapped(Label::new(text))
}

/// A line of secondary text.
pub fn note<Msg: 'static>(text: UiText) -> Element<Msg> {
	wrapped(Label::new(text).style("ui-sm").tone(LabelTone::Muted))
}

/// A line of secondary text that wraps at `width`, for a dialog narrower than a screen.
pub fn note_in<Msg: 'static>(text: UiText, width: f32) -> Element<Msg> {
	Element::from(Label::new(text).style("ui-sm").tone(LabelTone::Muted)).max_width(Dim::Px(width))
}

/// A screen's heading.
pub fn title<Msg: 'static>(text: UiText) -> Element<Msg> {
	Heading::title(text).into()
}

/// A section heading.
pub fn section<Msg: 'static>(text: UiText) -> Element<Msg> {
	Heading::section(text).into()
}

/// A form row: the label in a fixed column, then the control; in a narrow window the label is above the control.
pub fn field_row<Msg: 'static>(label: UiText, control: Element<Msg>) -> Element<Msg> {
	if narrow() {
		return column([
			Element::from(Label::new(label).tone(LabelTone::Secondary)),
			control
				.align_self(Align::Start)
				.max_width(Dim::Percent(100.0)),
		])
		.gap(Space::S1);
	}
	row([
		Element::from(Label::new(label).tone(LabelTone::Secondary))
			.width(Dim::Px(LABEL_WIDTH))
			.shrink(0.0),
		control,
	])
	.gap(Space::S3)
	.align(Align::Center)
}

/// A control `width` wide, narrower (down to [`CONTROL_MIN_WIDTH`]) when its row is.
pub fn sized<Msg: 'static>(control: impl Into<Element<Msg>>, width: f32) -> Element<Msg> {
	control
		.into()
		.width(Dim::Px(width))
		.min_width(Dim::Px(CONTROL_MIN_WIDTH.min(width)))
}

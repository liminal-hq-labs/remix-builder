// Small view helpers the screens and dialogs share.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Small view helpers: wrapped text, headings, a labelled row, and the widths the screens are drawn for.

use lintel_core::element::Element;
use lintel_core::layout::{Align, Dim, Space, row};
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

/// `label` wrapped at [`TEXT_WIDTH`].
pub fn wrapped<Msg: 'static>(label: Label) -> Element<Msg> {
	Element::from(label).width(Dim::Px(TEXT_WIDTH))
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
	Element::from(Label::new(text).style("ui-sm").tone(LabelTone::Muted)).width(Dim::Px(width))
}

/// A screen's heading.
pub fn title<Msg: 'static>(text: UiText) -> Element<Msg> {
	Heading::title(text).into()
}

/// A section heading.
pub fn section<Msg: 'static>(text: UiText) -> Element<Msg> {
	Heading::section(text).into()
}

/// A form row: the label in a fixed column, then the control.
pub fn field_row<Msg: 'static>(label: UiText, control: Element<Msg>) -> Element<Msg> {
	row([
		Element::from(Label::new(label).tone(LabelTone::Secondary))
			.width(Dim::Px(LABEL_WIDTH))
			.shrink(0.0),
		control,
	])
	.gap(Space::S3)
	.align(Align::Center)
}

/// A control `width` wide.
pub fn sized<Msg: 'static>(control: impl Into<Element<Msg>>, width: f32) -> Element<Msg> {
	control.into().width(Dim::Px(width))
}

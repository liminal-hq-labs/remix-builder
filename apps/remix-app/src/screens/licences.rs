// S7, Licences and sources: a placeholder until WP-RMX-11.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! S7 is WP-RMX-11's. Until it replaces this module the screen says so.

use lintel_core::element::Element;

use crate::app::{Msg, RemixBuilder};
use crate::i18n::{msg, ui};
use crate::ui::{para, title};

impl RemixBuilder {
	pub(crate) fn licences_view(&self) -> Element<Msg> {
		self.page(vec![
			title(ui(msg::NAV_LICENCES)),
			para(ui(msg::COMMON_NOT_BUILT_YET)),
		])
	}
}

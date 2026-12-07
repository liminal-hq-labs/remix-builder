// The QEMU driver and the test boot's checks.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The QEMU driver and the test boot's checks.

pub mod driver;
pub mod fatcheck;
pub mod hive;
pub mod monitor;
pub mod mtools;
pub mod ppm;
pub mod procinfo;
pub mod serial;
pub mod stages;
pub mod verify;

#[cfg(test)]
mod driver_tests;
#[cfg(test)]
mod stages_tests;
#[cfg(test)]
mod verify_tests;

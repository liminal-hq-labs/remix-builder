// What differs between hosts: tool discovery, processes, locks, the memory cap, signals and accelerators.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The host layer. Every host call here is a safe API (the workspace forbids `unsafe`).

pub mod accel;
pub mod locks;
pub mod memory;
pub mod process;
pub mod signals;
pub mod tools;

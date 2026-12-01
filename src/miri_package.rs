// =============================================================================
//    Copyright (c) 2025 - 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================
//! Configuration for a Miri-enabled Cargo package.

/// Configuration for running one Cargo package under Miri.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct MiriPackage {
    /// Cargo package name passed to `--package`.
    pub(crate) name: String,
    /// Optional Cargo test target and name filters.
    pub(crate) test_args: Vec<String>,
}

// =============================================================================
//    Copyright (c) 2025 - 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================
//! Verifier lockfile operation.

use clap::Subcommand;

/// Lockfile operations.
#[derive(Debug, Subcommand)]
pub(crate) enum LockCommand {
    /// Check that the lockfile is current.
    Check,
    /// Regenerate and check the lockfile.
    Sync,
}

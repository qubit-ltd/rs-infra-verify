// =============================================================================
//    Copyright (c) 2025 - 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================
//! Top-level verifier command.

use clap::Subcommand;

use crate::lock_command::LockCommand;
use crate::suite_arg::SuiteArg;

/// Top-level verification commands.
#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Check or regenerate the lockfile.
    Lock {
        /// Lockfile operation.
        #[command(subcommand)]
        command: LockCommand,
    },
    /// Run one verification suite or all suites.
    Run {
        /// Suite to execute.
        #[arg(long, value_enum)]
        suite: SuiteArg,
    },
}

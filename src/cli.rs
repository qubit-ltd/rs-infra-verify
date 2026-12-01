// =============================================================================
//    Copyright (c) 2025 - 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================
//! Command-line options for the verifier.

use std::path::PathBuf;

use clap::Parser;

use crate::command::Command;

/// Command-line options for the verification tool.
#[derive(Debug, Parser)]
#[command(name = "rs-infra-verify")]
pub(crate) struct Cli {
    /// Project directory to verify.
    #[arg(long, default_value = ".")]
    pub(crate) project: PathBuf,
    /// Verification command to execute.
    #[command(subcommand)]
    pub(crate) command: Command,
}

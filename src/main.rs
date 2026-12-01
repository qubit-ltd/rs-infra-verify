// =============================================================================
//    Copyright (c) 2025 - 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================
//! Command-line interface for `rs-infra-verify`.

use anyhow::Result;
use clap::Parser;
use qubit_infra_verify::Suite;
use qubit_infra_verify::lock_check;
use qubit_infra_verify::lock_sync;
use qubit_infra_verify::run_suite;

mod cli;
mod command;
mod lock_command;
mod suite_arg;

use crate::cli::Cli;
use crate::command::Command;
use crate::lock_command::LockCommand;
use crate::suite_arg::SuiteArg;

/// Parses command-line arguments and runs the selected operation.
///
/// Prints a completion message when the operation succeeds. If the project path
/// cannot be canonicalized or the selected library operation fails, prints the
/// error and exits the process with status code 1.
fn main() {
    let cli = Cli::parse();
    let operation = operation_name(&cli.command);
    match execute(cli) {
        Ok(()) => println!("✅ {operation} completed successfully."),
        Err(error) => {
            eprintln!("❌ {operation} failed: {error:#}");
            std::process::exit(1);
        }
    }
}

/// Executes a parsed command without adding user-facing completion messages.
///
/// # Parameters
///
/// - `cli`: Parsed project and operation.
fn execute(cli: Cli) -> Result<()> {
    let project = std::fs::canonicalize(cli.project)?;
    match cli.command {
        Command::Lock {
            command: LockCommand::Check,
        } => lock_check(&project),
        Command::Lock {
            command: LockCommand::Sync,
        } => lock_sync(&project),
        Command::Run { suite } => {
            if matches!(suite, SuiteArg::All) {
                for suite in Suite::all() {
                    run_suite(&project, *suite)?;
                }
                Ok(())
            } else {
                run_suite(&project, suite.into())
            }
        }
    }
}

/// Returns the operation label used in the final status message.
///
/// # Parameters
///
/// - `command`: Parsed operation.
fn operation_name(command: &Command) -> String {
    match command {
        Command::Lock {
            command: LockCommand::Check,
        } => "lock check".to_owned(),
        Command::Lock {
            command: LockCommand::Sync,
        } => "lock sync".to_owned(),
        Command::Run { suite } => format!("run --suite {}", suite_name(*suite)),
    }
}

/// Returns the command-line spelling of a suite.
///
/// # Parameters
///
/// - `suite`: Suite whose CLI spelling is requested.
fn suite_name(suite: SuiteArg) -> &'static str {
    match suite {
        SuiteArg::All => "all",
        SuiteArg::Lock => "lock",
        SuiteArg::Build => "build",
        SuiteArg::Test => "test",
        SuiteArg::Doc => "doc",
        SuiteArg::Package => "package",
        SuiteArg::Readme => "readme",
        SuiteArg::Clippy => "clippy",
        SuiteArg::FeatureMatrix => "feature-matrix",
        SuiteArg::Cross => "cross",
        SuiteArg::Platform => "platform",
        SuiteArg::Miri => "miri",
        SuiteArg::AddressSanitizer => "address-sanitizer",
        SuiteArg::Loom => "loom",
        SuiteArg::Fuzz => "fuzz",
        SuiteArg::Audit => "audit",
    }
}

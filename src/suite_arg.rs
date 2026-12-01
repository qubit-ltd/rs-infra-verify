// =============================================================================
//    Copyright (c) 2025 - 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================
//! Command-line spelling and mapping of verification suites.

use clap::ValueEnum;
use qubit_infra_verify::Suite;

/// Command-line names for supported verification suites.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum SuiteArg {
    /// Run every configured suite.
    All,
    /// Check the lockfile.
    Lock,
    /// Build all targets.
    Build,
    /// Run all tests.
    Test,
    /// Build documentation.
    Doc,
    /// Build and verify each publishable workspace package.
    Package,
    /// Check workspace README dependency versions.
    Readme,
    /// Run Clippy.
    Clippy,
    /// Check the feature matrix.
    FeatureMatrix,
    /// Run cross-platform tests.
    Cross,
    /// Run platform tests.
    Platform,
    /// Run Miri.
    Miri,
    /// Run AddressSanitizer.
    AddressSanitizer,
    /// Run Loom.
    Loom,
    /// Build and smoke-test every fuzz target.
    Fuzz,
    /// Run cargo-audit.
    Audit,
}

/// Converts a command-line suite name into the library suite type.
impl From<SuiteArg> for Suite {
    /// Converts a command-line suite into its library representation.
    ///
    /// # Parameters
    ///
    /// - `suite`: Command-line value other than `All`.
    ///
    /// # Returns
    ///
    /// The library suite corresponding to the command-line value.
    fn from(suite: SuiteArg) -> Self {
        match suite {
            SuiteArg::All => unreachable!("all is handled before conversion"),
            SuiteArg::Lock => Self::Lock,
            SuiteArg::Build => Self::Build,
            SuiteArg::Test => Self::Test,
            SuiteArg::Doc => Self::Doc,
            SuiteArg::Package => Self::Package,
            SuiteArg::Readme => Self::Readme,
            SuiteArg::Clippy => Self::Clippy,
            SuiteArg::FeatureMatrix => Self::FeatureMatrix,
            SuiteArg::Cross => Self::Cross,
            SuiteArg::Platform => Self::Platform,
            SuiteArg::Miri => Self::Miri,
            SuiteArg::AddressSanitizer => Self::AddressSanitizer,
            SuiteArg::Loom => Self::Loom,
            SuiteArg::Fuzz => Self::Fuzz,
            SuiteArg::Audit => Self::Audit,
        }
    }
}

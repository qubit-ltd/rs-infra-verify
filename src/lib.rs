// =============================================================================
//    Copyright (c) 2025 - 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================
//! Cargo project verification primitives.

mod defaults;
mod fuzz;
mod fuzz_mode;
#[cfg(target_os = "linux")]
mod fuzz_parallel;
mod loom;
mod metadata;
mod miri_package;
mod nightly;
mod package;
mod plan;
mod plan_entry;
mod plan_status;
mod readme;
mod runner;
mod sanitizer;
#[cfg(target_os = "linux")]
mod smoke_run;
mod suite;

pub use crate::plan::plan;
pub use crate::plan_entry::PlanEntry;
pub use crate::plan_status::PlanStatus;
pub use crate::runner::lock_check;
pub use crate::runner::lock_sync;
pub use crate::runner::run_suite;
pub use crate::suite::Suite;

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use tempfile::tempdir;

    use crate::plan::plan;
    use crate::plan_status::PlanStatus;
    use crate::suite::Suite;

    fn write_toolchain_defaults(project: &Path) {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR"));
        let build_toolchain =
            crate::defaults::toolchain(repository, "build_toolchain").expect("repository build toolchain");
        let nightly_toolchain =
            crate::defaults::toolchain(repository, "nightly_toolchain").expect("repository nightly toolchain");
        fs::create_dir_all(project.join(".infra/tools")).expect("defaults directory");
        fs::write(
            project.join(".infra/tools/defaults.toml"),
            format!("build_toolchain='{build_toolchain}'\nnightly_toolchain='{nightly_toolchain}'\n"),
        )
        .expect("defaults");
    }

    #[test]
    fn test_suite_enum_is_available_to_callers() {
        assert!(matches!(Suite::Test, Suite::Test));
    }

    #[test]
    fn test_every_legacy_capability_has_a_stable_suite_command() {
        assert_eq!(Suite::all().len(), 15);
        assert_eq!(
            Suite::Clippy.command(),
            &["clippy", "--locked", "--workspace", "--all-targets", "--all-features"]
        );
        assert_eq!(
            Suite::Cross.command(),
            &["cross", "test", "--locked", "--workspace", "--all-features"]
        );
        assert_eq!(Suite::Audit.command(), &["audit"]);
        assert_eq!(Suite::Package.command(), &["package", "--allow-dirty"]);
        for suite in [
            Suite::Build,
            Suite::Test,
            Suite::Doc,
            Suite::Clippy,
            Suite::FeatureMatrix,
            Suite::Cross,
            Suite::Platform,
            Suite::Miri,
            Suite::AddressSanitizer,
            Suite::Loom,
        ] {
            assert!(suite.command().contains(&"--locked"), "{}", suite.name());
        }
    }

    #[test]
    fn test_suite_does_not_execute_benchmark_targets() {
        assert_eq!(
            Suite::Test.command(),
            &["test", "--locked", "--workspace", "--all-features"]
        );
    }

    #[test]
    fn test_unconfigured_optional_capabilities_are_explicitly_skipped() {
        let project = tempdir().expect("temp project");
        fs::write(
            project.path().join("Cargo.toml"),
            "[package]\nname='fixture'\nversion='0.1.0'\nedition='2024'\n",
        )
        .expect("manifest");
        fs::create_dir(project.path().join("src")).expect("source directory");
        fs::write(project.path().join("src/lib.rs"), "").expect("library source");
        write_toolchain_defaults(project.path());

        let plan = plan(project.path(), None).expect("plan");
        let miri = plan
            .iter()
            .find(|entry| entry.suite == Suite::Miri)
            .expect("miri entry");
        assert!(matches!(miri.status, PlanStatus::Skipped(_)));
        assert!(miri.message().contains("not configured"));
    }

    #[test]
    fn test_configured_capability_is_not_silently_skipped() {
        let project = tempdir().expect("temp project");
        fs::write(
            project.path().join("Cargo.toml"),
            "[package]\nname='fixture'\nversion='0.1.0'\nedition='2024'\n\n[package.metadata.rs-infra]\nmiri=true\n",
        )
        .expect("manifest");
        fs::create_dir(project.path().join("src")).expect("source directory");
        fs::write(project.path().join("src/lib.rs"), "").expect("library source");
        write_toolchain_defaults(project.path());

        let plan = plan(project.path(), Some(Suite::Miri)).expect("plan");
        assert!(matches!(plan[0].status, PlanStatus::Ready));
        assert!(plan[0].command.iter().any(|arg| *arg == "miri"));
    }
}

// =============================================================================
//    Copyright (c) 2025 - 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================
use std::fs;
use std::path::Path;
use std::process::Command;
use std::process::Output;

use tempfile::tempdir;

/// Writes a minimal package for real, offline Cargo verification.
fn package(root: &Path, name: &str, extra: &str, source: &str) {
    fs::create_dir_all(root.join("src")).expect("source directory");
    fs::write(
        root.join("Cargo.toml"),
        format!("[package]\nname='{name}'\nversion='1.2.3'\nedition='2024'\n{extra}\n"),
    )
    .expect("manifest");
    fs::write(root.join("src/lib.rs"), source).expect("source");
}

/// Invokes the public CLI without network access.
fn verify(root: &Path, suite: &str) -> Output {
    defaults(root);
    Command::new(env!("CARGO_BIN_EXE_rs-infra-verify"))
        .args(["--project", root.to_str().expect("path"), "run", "--suite", suite])
        .env("CARGO_NET_OFFLINE", "true")
        .env("CARGO_TARGET_DIR", root.join("target"))
        .env("CARGO_BUILD_BUILD_DIR", root.join("target"))
        .output()
        .expect("CLI")
}

/// Invokes a lockfile command without network access.
fn verify_lock(root: &Path, operation: &str) -> Output {
    defaults(root);
    Command::new(env!("CARGO_BIN_EXE_rs-infra-verify"))
        .args(["--project", root.to_str().expect("path"), "lock", operation])
        .env("CARGO_NET_OFFLINE", "true")
        .output()
        .expect("CLI")
}

fn defaults(root: &Path) {
    let directory = root.join(".infra/tools");
    fs::create_dir_all(&directory).expect("defaults directory");
    fs::write(
        directory.join("defaults.toml"),
        "build_toolchain = '1.94.0'\nclippy_toolchain = 'nightly-2026-06-05'\nnightly_toolchain = 'nightly-2026-06-05'\n",
    )
    .expect("defaults");
}

#[test]
fn test_successful_operations_report_a_final_status() {
    let root = tempdir().expect("fixture");
    package(root.path(), "fixture", "", "");
    assert!(
        Command::new("cargo")
            .args(["generate-lockfile", "--offline"])
            .current_dir(root.path())
            .status()
            .expect("lockfile")
            .success()
    );
    let result = verify_lock(root.path(), "check");
    assert!(result.status.success(), "{result:?}");
    assert!(String::from_utf8_lossy(&result.stdout).contains("✅ lock check completed successfully."));
}

#[test]
fn test_package_rejects_source_that_only_listing_would_accept() {
    let root = tempdir().expect("fixture");
    package(
        root.path(),
        "broken-fixture",
        "",
        "compile_error!(\"package must compile\");",
    );
    let result = verify(root.path(), "package");
    assert!(!result.status.success());
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("package must compile"),
        "{result:?}"
    );
    let error = String::from_utf8_lossy(&result.stderr);
    let conclusion = error.lines().last().expect("failure conclusion");
    assert!(conclusion.starts_with("❌ run --suite package failed:"), "{error}");
}

#[test]
fn test_package_builds_publishable_members_with_local_dependencies() {
    let root = tempdir().expect("fixture");
    fs::write(
        root.path().join("Cargo.toml"),
        "[workspace]\nmembers=['app','sibling','private']\nresolver='3'\n",
    )
    .expect("workspace");
    package(
        &root.path().join("sibling"),
        "unpublished-local-fixture",
        "publish=false",
        "pub fn value() -> u8 { 1 }",
    );
    package(
        &root.path().join("private"),
        "private-fixture",
        "publish=[]",
        "compile_error!(\"must skip private\");",
    );
    package(
        &root.path().join("app"),
        "app-fixture",
        "[dependencies]\nunpublished-local-fixture={path='../sibling',version='1.2'}",
        "pub fn value() -> u8 { unpublished_local_fixture::value() }",
    );
    let result = verify(root.path(), "package");
    assert!(result.status.success(), "{result:?}");
    assert!(
        String::from_utf8_lossy(&result.stdout)
            .contains("✅ Cargo package verification passed for 1 workspace package(s)."),
        "{result:?}"
    );
    assert!(root.path().join("target/package/app-fixture-1.2.3.crate").is_file());
}

#[test]
fn test_readme_checks_all_workspace_names_and_both_languages() {
    let root = tempdir().expect("fixture");
    package(root.path(), "demo", "", "");
    fs::write(
        root.path().join("README.md"),
        "demo = \"1.2\" # correct\nother = \"9\"\n",
    )
    .expect("README");
    fs::write(
        root.path().join("README.zh_CN.md"),
        "demo = { version = \"2.0\", features = [] }\ndemo = { path = \".\" }\n",
    )
    .expect("Chinese README");
    let result = verify(root.path(), "readme");
    let error = String::from_utf8_lossy(&result.stderr);
    assert!(!result.status.success());
    assert!(
        error.contains("README.zh_CN.md:1") && error.contains("README.zh_CN.md:2"),
        "{error}"
    );
    fs::write(root.path().join("README.zh_CN.md"), "demo = { version = \"1.2\" }\n").expect("correct README");
    assert!(verify(root.path(), "readme").status.success());
}

#[test]
fn test_package_skips_workspace_without_publishable_members() {
    let root = tempdir().expect("fixture");
    package(
        root.path(),
        "private-fixture",
        "publish=false",
        "compile_error!(\"skip\");",
    );
    let result = verify(root.path(), "package");
    assert!(result.status.success(), "{result:?}");
    let output = String::from_utf8_lossy(&result.stdout);
    assert!(output.contains("✅ No publishable workspace packages"), "{output}");
}

#[test]
fn test_readme_uses_inherited_versions_custom_paths_and_cross_member_snippets() {
    let root = tempdir().expect("fixture");
    fs::write(
        root.path().join("Cargo.toml"),
        "[workspace]\nmembers=['first','second']\nresolver='3'\n[workspace.package]\nversion='2.4.9-beta.1'\n",
    )
    .expect("workspace");
    package(&root.path().join("first"), "first", "readme='../GUIDE.md'", "");
    package(&root.path().join("second"), "second", "", "");
    let path = root.path().join("second/Cargo.toml");
    fs::write(
        &path,
        fs::read_to_string(&path)
            .expect("manifest")
            .replace("version='1.2.3'", "version.workspace=true"),
    )
    .expect("inherited version");
    fs::write(
        root.path().join("GUIDE.md"),
        "first = \"1.2\"\nsecond = { version = \"2.4.9-beta.1\" } # inherited\n",
    )
    .expect("custom README");
    assert!(verify(root.path(), "readme").status.success());
    for invalid in ["2.4.9", "^2.4", "2.3", "2.4.9-beta.2"] {
        fs::write(root.path().join("GUIDE.md"), format!("second = \"{invalid}\"\n")).expect("incorrect README");
        let result = verify(root.path(), "readme");
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains(&format!(
            "GUIDE.md:1: version requirement \"{invalid}\" for second does not match package version \"2.4.9-beta.1\""
        )));
    }
}

#[test]
fn test_readme_skips_absent_files_and_unrelated_declarations() {
    let root = tempdir().expect("fixture");
    package(root.path(), "demo", "", "");
    let absent = verify(root.path(), "readme");
    assert!(absent.status.success());
    assert!(String::from_utf8_lossy(&absent.stdout).contains("No README files"));
    fs::write(root.path().join("README.md"), "demo-extra = \"9\"\n# demo = \"9\"\n").expect("README");
    let unrelated = verify(root.path(), "readme");
    assert!(unrelated.status.success());
    assert!(String::from_utf8_lossy(&unrelated.stdout).contains("No README dependency declarations"));
}

#[test]
fn test_readme_reports_invalid_utf8() {
    let root = tempdir().expect("fixture");
    package(root.path(), "demo", "", "");
    fs::write(root.path().join("README.md"), [255]).expect("invalid README");
    let result = verify(root.path(), "readme");
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("cannot read"));
}

/// Creates a virtual workspace with a renamed local Loom dependency.
fn loom_workspace(root: &Path, model_source: &str) {
    fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nmembers=['model','plain']\nexclude=['dependency']\nresolver='3'\n",
    )
    .expect("workspace");
    package(&root.join("dependency"), "loom", "", "");
    package(
        &root.join("plain"),
        "plain",
        "",
        "compile_error!(\"unselected package\");",
    );
    package(
        &root.join("model"),
        "model",
        "[dev-dependencies]\nmodel_checker={package='loom',path='../dependency'}",
        model_source,
    );
    assert!(
        Command::new("cargo")
            .args(["generate-lockfile", "--offline"])
            .current_dir(root)
            .status()
            .expect("fixture lockfile")
            .success()
    );
}

#[test]
fn test_loom_discovers_workspace_dependencies_and_runs_release_models() {
    let root = tempdir().expect("fixture");
    loom_workspace(
        root.path(),
        "#[cfg(all(loom, debug_assertions))]\ncompile_error!(\"must use release\");\n#[cfg(loom)]\n#[test]\nfn test_loom_model() {}\n",
    );
    defaults(root.path());
    let result = Command::new(env!("CARGO_BIN_EXE_rs-infra-verify"))
        .args([
            "--project",
            root.path().to_str().expect("path"),
            "run",
            "--suite",
            "loom",
        ])
        .env("CARGO_NET_OFFLINE", "true")
        .env("CARGO_TARGET_DIR", root.path().join("target"))
        .env("CARGO_BUILD_BUILD_DIR", root.path().join("target"))
        .env("CARGO_ENCODED_RUSTFLAGS", "")
        .output()
        .expect("CLI");
    assert!(result.status.success(), "{result:?}");
    let output = String::from_utf8_lossy(&result.stdout);
    assert!(
        output.contains("test_loom_model") && output.contains("running 1 test"),
        "{output}"
    );
    assert!(output.contains("✅ Loom model checks passed."), "{output}");
    assert!(
        output.contains("✅ run --suite loom completed successfully."),
        "{output}"
    );
    assert!(root.path().join("target/release").is_dir());
}

#[test]
fn test_loom_zero_models_and_failed_models_are_errors() {
    for source in [
        "#[test]\nfn unrelated() {}",
        "#[cfg(loom)]\n#[test]\nfn test_loom_failure() { panic!(\"model failed\"); }",
    ] {
        let root = tempdir().expect("fixture");
        loom_workspace(root.path(), source);
        let result = verify(root.path(), "loom");
        assert!(!result.status.success(), "{result:?}");
        assert!(String::from_utf8_lossy(&result.stderr).contains("model"), "{result:?}");
    }
}

#[test]
fn test_loom_ignores_comments_without_actual_dependency() {
    let root = tempdir().expect("fixture");
    package(
        root.path(),
        "plain",
        "# loom is deliberately absent",
        "compile_error!(\"must skip\");",
    );
    let result = verify(root.path(), "loom");
    assert!(result.status.success(), "{result:?}");
    assert!(String::from_utf8_lossy(&result.stdout).contains("skipped"));
}

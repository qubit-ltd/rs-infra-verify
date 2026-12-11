// =============================================================================
//    Copyright (c) 2025 - 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================
//! CLI subprocess contracts use a Cargo stand-in instead of installing nightly.
#![cfg(unix)]

use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use tempfile::TempDir;
use tempfile::tempdir;

/// Creates an opted-in project and a deterministic Cargo process stand-in.
fn fixture() -> TempDir {
    let root = tempdir().expect("fixture");
    fs::create_dir(root.path().join("src")).expect("src");
    fs::write(root.path().join("src/lib.rs"), "").expect("source");
    fs::write(
        root.path().join("Cargo.toml"),
        concat!(
            "[package]\nname='demo'\nversion='0.1.0'\nedition='2024'\n",
            "[package.metadata.rs-infra]\nmiri=true\nsanitizers=['address']\n",
        ),
    )
    .expect("manifest");
    fs::create_dir(root.path().join("fuzz")).expect("fuzz");
    fs::write(
        root.path().join("fuzz/Cargo.toml"),
        "[package.metadata]\ncargo-fuzz=true\n",
    )
    .expect("fuzz manifest");
    fs::create_dir(root.path().join("bin")).expect("bin");
    fs::create_dir_all(root.path().join(".infra/ci")).expect("CI directory");
    fs::write(root.path().join(".infra/ci/cargo-matrix.json"), "{}").expect("matrix marker");
    fs::write(root.path().join(".infra/ci/platform.toml"), "").expect("platform marker");
    fs::write(root.path().join(".infra/ci/cross.toml"), "").expect("cross marker");
    let cargo = root.path().join("bin/cargo");
    fs::write(
        &cargo,
        r#"#!/bin/sh
set -eu
printf '%s\n' "$*" >> "$COMMAND_LOG"
printf 'RUSTFLAGS=%s\nRUSTDOCFLAGS=%s\nRUSTUP_TOOLCHAIN=%s\n' "${RUSTFLAGS:-}" "${RUSTDOCFLAGS:-}" "${RUSTUP_TOOLCHAIN:-}" >> "$COMMAND_LOG.env"
if [ "$1" = metadata ]; then unset RUSTUP_TOOLCHAIN; exec "$REAL_CARGO" "$@"; fi
case " $* " in
  *" fuzz list "*)
    if [ "${FAIL_LIST:-0}" = 1 ]; then echo 'list failed' >&2; exit 1; fi
    printf '%s' "${FUZZ_TARGETS-alpha
beta
}"
    ;;
  *" fuzz build "*)
    if [ "${FAIL_BUILD:-0}" = 1 ]; then exit 1; fi
    ;;
  *" fuzz run "*)
    if [ "${FAIL_RUN:-0}" = 1 ]; then
      for arg in "$@"; do
        case "$arg" in -artifact_prefix=*) prefix=${arg#-artifact_prefix=}; printf crash > "${prefix}crash-fixture";; esac
      done
      exit 1
    fi
    ;;
  *" miri test "*) echo 'running 1 test';;
  *" loom -- --list "*) echo 'sample_loom: test';;
esac
"#,
    )
    .expect("Cargo stand-in");
    fs::set_permissions(cargo, fs::Permissions::from_mode(0o755)).expect("executable");
    let cross = root.path().join("bin/cross");
    fs::write(
        &cross,
        "#!/bin/sh\nset -eu\nprintf 'RUSTUP_TOOLCHAIN=%s\\n' \"${RUSTUP_TOOLCHAIN:-}\" >> \"$COMMAND_LOG.env\"\n",
    )
    .expect("cross stand-in");
    fs::set_permissions(cross, fs::Permissions::from_mode(0o755)).expect("executable");
    defaults(root.path(), ".infra/tools", "1.94.0", "nightly", "nightly");
    root
}

fn defaults(root: &Path, directory: &str, build: &str, clippy: &str, nightly: &str) {
    let path = root.join(directory).join("defaults.toml");
    fs::create_dir_all(path.parent().expect("defaults directory")).expect("defaults directory");
    fs::write(
        path,
        format!("build_toolchain = '{build}'\nclippy_toolchain = '{clippy}'\nnightly_toolchain = '{nightly}'\n"),
    )
    .expect("defaults");
}

/// Constructs a CLI command with child-only environment isolation.
fn cli(root: &Path, suite: &str) -> Command {
    let real_cargo = Command::new("rustup")
        .args(["which", "cargo"])
        .output()
        .expect("cargo path");
    assert!(real_cargo.status.success());
    let mut paths = vec![root.join("bin")];
    paths.extend(env::split_paths(&env::var_os("PATH").expect("PATH")));
    let mut command = Command::new(env!("CARGO_BIN_EXE_rs-infra-verify"));
    command
        .args(["--project", root.to_str().expect("path"), "run", "--suite", suite])
        .env("PATH", env::join_paths(paths).expect("PATH"))
        .env(
            "REAL_CARGO",
            String::from_utf8(real_cargo.stdout).expect("cargo path").trim(),
        )
        .env("COMMAND_LOG", root.join("commands.log"))
        .env_remove("RS_INFRA_NIGHTLY_TOOLCHAIN")
        .env_remove("RS_INFRA_FUZZ_SECONDS_PER_TARGET")
        .env_remove("RS_INFRA_FUZZ_MAX_LEN")
        .env_remove("RS_INFRA_FUZZ_MODE")
        .env_remove("RS_INFRA_FUZZ_JOBS")
        .env_remove("FAIL_BUILD")
        .env_remove("FAIL_LIST")
        .env_remove("FAIL_RUN")
        .env_remove("FUZZ_TARGETS");
    command
}

#[test]
fn test_miri_and_sanitizer_select_configured_nightly() {
    for suite in ["miri", "address-sanitizer"] {
        for toolchain in [None, Some("nightly-2026-06-05")] {
            let root = fixture();
            let mut command = cli(root.path(), suite);
            if let Some(toolchain) = toolchain {
                command.env("RS_INFRA_NIGHTLY_TOOLCHAIN", toolchain);
            }
            let result = command.output().expect("suite");
            assert!(result.status.success(), "{result:?}");
            let log = fs::read_to_string(root.path().join("commands.log")).expect("commands");
            let subcommand = if suite == "miri" { "miri test" } else { "test" };
            assert!(
                log.contains(&format!("+{} {subcommand}", toolchain.unwrap_or("nightly"))),
                "{log}"
            );
        }
    }
}

#[test]
fn test_nightly_suites_use_project_defaults_and_environment_override() {
    for suite in ["miri", "address-sanitizer", "fuzz"] {
        let root = fixture();
        defaults(
            root.path(),
            ".infra/tools",
            "stable-build",
            "nightly-clippy",
            "nightly-project",
        );
        let result = cli(root.path(), suite).output().expect("suite");
        assert!(result.status.success(), "{result:?}");
        let log = fs::read_to_string(root.path().join("commands.log")).expect("commands");
        assert!(log.contains("+nightly-project "), "{suite}: {log}");

        fs::write(root.path().join("commands.log"), "").expect("clear log");
        let result = cli(root.path(), suite)
            .env("RS_INFRA_NIGHTLY_TOOLCHAIN", "nightly-override")
            .output()
            .expect("override suite");
        assert!(result.status.success(), "{result:?}");
        let log = fs::read_to_string(root.path().join("commands.log")).expect("commands");
        assert!(log.contains("+nightly-override "), "{suite}: {log}");
    }
}

#[test]
fn test_stable_cargo_suites_use_their_project_toolchain() {
    for (suite, expected) in [
        ("build", "stable-build"),
        ("test", "stable-build"),
        ("doc", "stable-build"),
        ("clippy", "nightly-clippy"),
        ("audit", "stable-build"),
        ("lock", "stable-build"),
        ("feature-matrix", "stable-build"),
        ("platform", "stable-build"),
        ("cross", "stable-build"),
        ("package", "stable-build"),
    ] {
        let root = fixture();
        defaults(
            root.path(),
            ".infra/tools",
            "stable-build",
            "nightly-clippy",
            "nightly-project",
        );
        let result = cli(root.path(), suite).output().expect("suite");
        assert!(result.status.success(), "{suite}: {result:?}");
        let log = fs::read_to_string(root.path().join("commands.log.env")).expect("environment log");
        assert!(log.contains(&format!("RUSTUP_TOOLCHAIN={expected}")), "{suite}: {log}");
    }
}

#[test]
fn test_loom_and_metadata_use_build_toolchain() {
    let root = fixture();
    defaults(
        root.path(),
        ".infra/tools",
        "stable-build",
        "nightly-clippy",
        "nightly-project",
    );
    fs::create_dir_all(root.path().join("loom-stub/src")).expect("dependency source");
    fs::write(
        root.path().join("loom-stub/Cargo.toml"),
        "[package]\nname='loom'\nversion='0.1.0'\nedition='2024'\n",
    )
    .expect("dependency manifest");
    fs::write(root.path().join("loom-stub/src/lib.rs"), "").expect("dependency source");
    let manifest = root.path().join("Cargo.toml");
    let content = fs::read_to_string(&manifest).expect("manifest");
    fs::write(
        manifest,
        format!("{content}\n[dev-dependencies]\nloom={{path='loom-stub'}}\n"),
    )
    .expect("manifest");
    let result = cli(root.path(), "loom").output().expect("Loom suite");
    assert!(result.status.success(), "{result:?}");
    let log = fs::read_to_string(root.path().join("commands.log.env")).expect("environment log");
    assert!(log.matches("RUSTUP_TOOLCHAIN=stable-build").count() >= 3, "{log}");
}

#[test]
fn test_old_defaults_are_rejected_and_invalid_new_file_reports_its_path() {
    let root = fixture();
    let path = root.path().join(".infra/tools/defaults.toml");
    fs::remove_file(&path).expect("remove new fixture config");
    defaults(
        root.path(),
        ".infra/ci",
        "stable-old",
        "nightly-old-clippy",
        "nightly-old",
    );
    let result = cli(root.path(), "build").output().expect("old-only suite");
    assert!(!result.status.success(), "{result:?}");
    let error = String::from_utf8_lossy(&result.stderr);
    assert!(
        error.contains(".infra/tools/defaults.toml") && error.contains("update-infra.sh"),
        "{error}"
    );

    fs::write(&path, "build_toolchain = [invalid]\n").expect("invalid defaults");
    let result = cli(root.path(), "build").output().expect("invalid suite");
    assert!(!result.status.success());
    let error = String::from_utf8_lossy(&result.stderr);
    assert!(
        error.contains(".infra/tools/defaults.toml") && error.contains("build_toolchain"),
        "{error}"
    );

    fs::remove_file(&path).expect("remove invalid fixture config");
    std::os::unix::fs::symlink("missing.toml", &path).expect("broken defaults link");
    let result = cli(root.path(), "build").output().expect("broken link suite");
    assert!(!result.status.success());
    let error = String::from_utf8_lossy(&result.stderr);
    assert!(error.contains(".infra/tools/defaults.toml"), "{error}");
}

#[test]
fn test_missing_defaults_names_install_path() {
    let root = fixture();
    fs::remove_file(root.path().join(".infra/tools/defaults.toml")).expect("remove new fixture config");
    let result = cli(root.path(), "build").output().expect("missing defaults suite");
    assert!(!result.status.success());
    let error = String::from_utf8_lossy(&result.stderr);
    assert!(
        error.contains(".infra/tools/defaults.toml") && error.contains("update-infra.sh"),
        "{error}"
    );
}

#[test]
fn test_fuzz_runs_every_target_with_limits_and_artifact_directories() {
    for custom in [false, true] {
        let root = fixture();
        let mut command = cli(root.path(), "fuzz");
        if custom {
            command
                .env("RS_INFRA_NIGHTLY_TOOLCHAIN", "nightly-2026-06-05")
                .env("RS_INFRA_FUZZ_MODE", "smoke")
                .env("RS_INFRA_FUZZ_SECONDS_PER_TARGET", "2")
                .env("RS_INFRA_FUZZ_MAX_LEN", "128");
        }
        let result = command.output().expect("fuzz suite");
        assert!(result.status.success(), "{result:?}");
        let output = String::from_utf8_lossy(&result.stdout);
        assert!(output.contains("✅ Fuzz "), "{output}");
        assert!(
            output.contains("✅ run --suite fuzz completed successfully."),
            "{output}"
        );
        let log = fs::read_to_string(root.path().join("commands.log")).expect("commands");
        let nightly = if custom { "nightly-2026-06-05" } else { "nightly" };
        for target in ["alpha", "beta"] {
            let run = log
                .lines()
                .find(|line| line.contains(&format!("fuzz run {target} ")))
                .expect("target must execute");
            assert!(run.starts_with(&format!("+{nightly} fuzz run")), "{run}");
            assert!(run.contains(if custom {
                "-max_total_time=2"
            } else {
                "-max_total_time=10"
            }));
            assert!(run.contains(if custom { "-max_len=128" } else { "-max_len=4096" }));
            assert!(run.contains(&format!(
                "-artifact_prefix={}/fuzz/artifacts/{target}/",
                root.path().display()
            )));
            assert!(root.path().join("fuzz/artifacts").join(target).is_dir());
        }
    }
}

#[test]
fn test_fuzz_ignores_project_hook_and_preflight_scripts() {
    let root = fixture();
    let hooks = root.path().join(".infra/hooks");
    fs::create_dir_all(&hooks).expect("hook directory");
    let marker = root.path().join("project-script-ran");
    let script = format!("#!/bin/sh\nprintf ran > '{}'\n", marker.display());
    for name in ["project-ci-check.sh", "fuzz-preflight.sh"] {
        let path = hooks.join(name);
        fs::write(&path, &script).expect("upstream-owned script fixture");
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("executable script fixture");
    }
    fs::write(
        root.path().join(".infra/ci/local.toml"),
        "tasks = ['project-hook', 'fuzz']\n[local]\nhook = '.infra/hooks/project-ci-check.sh'\nfuzz_preflight = '.infra/hooks/fuzz-preflight.sh'\n",
    )
    .expect("legacy hook configuration fixture");

    let result = cli(root.path(), "fuzz").output().expect("fuzz suite");

    assert!(result.status.success(), "{result:?}");
    assert!(!marker.exists(), "the project hook or preflight script ran");
    let log = fs::read_to_string(root.path().join("commands.log")).expect("Cargo command log");
    assert!(log.contains("+nightly fuzz list"), "{log}");
    assert!(log.contains("+nightly fuzz run alpha"), "{log}");
    assert!(
        !log.contains("project-ci-check") && !log.contains("fuzz-preflight"),
        "{log}"
    );
}

#[test]
fn test_fuzz_failures_preserve_artifacts_and_propagate() {
    let root = fixture();
    let result = cli(root.path(), "fuzz").env("FAIL_RUN", "1").output().expect("fuzz");
    assert!(!result.status.success());
    let error = String::from_utf8_lossy(&result.stderr);
    let conclusion = error.lines().last().expect("failure conclusion");
    assert!(conclusion.starts_with("❌ run --suite fuzz failed:"), "{error}");
    assert!(root.path().join("fuzz/artifacts/alpha/crash-fixture").is_file());
    assert!(String::from_utf8_lossy(&result.stderr).contains("alpha"));
}

#[test]
fn test_fuzz_rejects_empty_targets_and_invalid_limits() {
    for (name, value) in [
        ("FUZZ_TARGETS", ""),
        ("RS_INFRA_FUZZ_SECONDS_PER_TARGET", "0"),
        ("RS_INFRA_FUZZ_MAX_LEN", "-1"),
        ("RS_INFRA_FUZZ_MAX_LEN", "abc"),
        ("FAIL_LIST", "1"),
    ] {
        let root = fixture();
        let result = cli(root.path(), "fuzz").env(name, value).output().expect("fuzz");
        assert!(!result.status.success(), "{name}={value}: {result:?}");
    }
}

#[test]
fn test_sanitizer_instruments_only_opted_in_workspace_packages() {
    let root = fixture();
    let manifest = root.path().join("Cargo.toml");
    let content = fs::read_to_string(&manifest).expect("manifest");
    fs::write(
        &manifest,
        format!("{content}\n[workspace]\nmembers=['enabled','disabled']\n"),
    )
    .expect("workspace");
    for name in ["enabled", "disabled"] {
        fs::create_dir_all(root.path().join(name).join("src")).expect("source dir");
        fs::write(root.path().join(name).join("src/lib.rs"), "").expect("source");
        let setting = if name == "enabled" { "['address']" } else { "[]" };
        fs::write(
            root.path().join(name).join("Cargo.toml"),
            format!(
                concat!(
                    "[package]\nname='{name}'\nversion='0.1.0'\nedition='2024'\n",
                    "[package.metadata.rs-ci]\nsanitizers={setting}\n",
                ),
                name = name,
                setting = setting
            ),
        )
        .expect("member");
    }
    let result = cli(root.path(), "address-sanitizer")
        .env("RUSTFLAGS", "--cfg existing")
        .env("RUSTDOCFLAGS", "--cfg docs")
        .output()
        .expect("sanitizer");
    assert!(result.status.success(), "{result:?}");
    let log = fs::read_to_string(root.path().join("commands.log")).expect("commands");
    assert!(
        log.contains("--package demo") && log.contains("--package enabled"),
        "{log}"
    );
    assert!(
        !log.contains("--package disabled") && !log.contains("--workspace"),
        "{log}"
    );
    let flags = fs::read_to_string(root.path().join("commands.log.env")).expect("flags");
    assert!(
        flags.contains("RUSTFLAGS=--cfg existing -Zsanitizer=address"),
        "{flags}"
    );
    assert!(flags.contains("RUSTDOCFLAGS=--cfg docs -Zsanitizer=address"), "{flags}");
}

#[test]
fn test_sanitizer_rejects_malformed_package_configuration() {
    for value in ["'address'", "[42]", "['address','address']", "['thread']"] {
        let root = fixture();
        let path = root.path().join("Cargo.toml");
        let content = fs::read_to_string(&path).expect("manifest");
        fs::write(
            &path,
            content.replace("sanitizers=['address']", &format!("sanitizers={value}")),
        )
        .expect("invalid config");
        let result = cli(root.path(), "address-sanitizer").output().expect("suite");
        assert!(!result.status.success(), "{value}: {result:?}");
        assert!(String::from_utf8_lossy(&result.stderr).contains("sanitizers"));
    }
}

#[test]
fn test_sanitizer_ignores_unrelated_manifest_text() {
    let root = fixture();
    let path = root.path().join("Cargo.toml");
    let content = fs::read_to_string(&path).expect("manifest");
    fs::write(
        &path,
        content.replace("sanitizers=['address']", "sanitizers=[] # address is not enabled"),
    )
    .expect("disabled config");
    let result = cli(root.path(), "address-sanitizer").output().expect("suite");
    assert!(result.status.success(), "{result:?}");
    assert!(String::from_utf8_lossy(&result.stdout).contains("skipped"));
    let log = fs::read_to_string(root.path().join("commands.log")).expect("commands");
    assert!(!log.contains("+nightly test"));
}

#[test]
fn test_fuzz_disabled_requires_no_cargo_or_nightly() {
    let root = fixture();
    let result = cli(root.path(), "fuzz")
        .env("RS_INFRA_FUZZ_MODE", "disabled")
        .env("RS_INFRA_NIGHTLY_TOOLCHAIN", "")
        .env("RS_INFRA_FUZZ_SECONDS_PER_TARGET", "invalid")
        .env("PATH", "")
        .output()
        .expect("disabled suite");
    assert!(result.status.success(), "{result:?}");
    assert!(String::from_utf8_lossy(&result.stdout).contains("disabled"));
    assert!(!root.path().join("commands.log").exists());
    assert!(!root.path().join("fuzz/artifacts").exists());
}

#[test]
fn test_fuzz_build_only_builds_every_target_without_smoke_side_effects() {
    let root = fixture();
    let result = cli(root.path(), "fuzz")
        .env("RS_INFRA_FUZZ_MODE", "build-only")
        .env("RS_INFRA_FUZZ_SECONDS_PER_TARGET", "invalid")
        .env("RS_INFRA_FUZZ_MAX_LEN", "invalid")
        .output()
        .expect("build suite");
    assert!(result.status.success(), "{result:?}");
    let log = fs::read_to_string(root.path().join("commands.log")).expect("commands");
    assert_eq!(
        log.lines().filter(|line| *line == "+nightly fuzz build").count(),
        1,
        "{log}"
    );
    assert!(!log.contains("fuzz run") && !log.contains(" install "), "{log}");
    assert!(!root.path().join("fuzz/artifacts").exists());
}

#[test]
fn test_fuzz_build_only_propagates_build_failure() {
    let root = fixture();
    let result = cli(root.path(), "fuzz")
        .env("RS_INFRA_FUZZ_MODE", "build-only")
        .env("FAIL_BUILD", "1")
        .output()
        .expect("build suite");
    assert!(!result.status.success(), "{result:?}");
    assert!(String::from_utf8_lossy(&result.stderr).contains("fuzz build failed"));
}

#[test]
fn test_fuzz_invalid_mode_fails_before_cargo() {
    let root = fixture();
    let result = cli(root.path(), "fuzz")
        .env("RS_INFRA_FUZZ_MODE", "unknown")
        .output()
        .expect("invalid suite");
    assert!(!result.status.success(), "{result:?}");
    assert!(String::from_utf8_lossy(&result.stderr).contains("RS_INFRA_FUZZ_MODE"));
    assert!(!root.path().join("commands.log").exists());
}

#[cfg(target_os = "linux")]
#[test]
fn test_parallel_fuzz_builds_once_and_preserves_crash_artifacts() {
    let root = fixture();
    let targets = root.path().join("fuzz/corpus/alpha");
    fs::create_dir_all(&targets).expect("source corpus");
    fs::write(targets.join("seed"), "seed").expect("seed");
    let build_root = root.path().join("target");
    fs::create_dir(&build_root).expect("target directory");
    let cargo = root.path().join("bin/cargo");
    let body = r#"#!/bin/sh
set -eu
printf '%s\n' "$*" >> "$COMMAND_LOG"
case " $* " in
    *" fuzz list "*) printf 'alpha\nbeta\n' ;;
    *" fuzz build "*)
        seen=
        host=
        for arg do
            case "$seen" in --target-dir) out=$arg;; --target) host=$arg;; esac
            seen=$arg
        done
        mkdir -p "$out/$host/release"
        cp "$PWD/bin/fuzzer" "$out/$host/release/alpha"
        cp "$PWD/bin/fuzzer" "$out/$host/release/beta"
        ;;
    *) exit 2 ;;
esac
"#;
    fs::write(cargo, body).expect("fake Cargo");
    let rustc = root.path().join("bin/rustc");
    fs::write(&rustc, "#!/bin/sh\ncase \"$2\" in -vV) printf 'host: x86_64-unknown-linux-gnu\\n';; *) printf '/fixture/lib\\n';; esac\n").expect("fake rustc");
    fs::set_permissions(&rustc, fs::Permissions::from_mode(0o755)).expect("executable rustc");
    let fuzzer = root.path().join("bin/fuzzer");
    fs::write(
        &fuzzer,
        r#"#!/bin/sh
set -eu
target=${0##*/}
[ "$PWD" = "$TEST_PROJECT" ]
case "$ASAN_OPTIONS" in *detect_odr_violation=0) ;; *) exit 5 ;; esac
case " $* " in *" -max_total_time=10 "*) ;; *) exit 6 ;; esac
case " $* " in *" -max_len=4096 "*) ;; *) exit 6 ;; esac
for arg do
    case "$arg" in
        -artifact_prefix=*) artifacts=${arg#-artifact_prefix=} ;;
        */infra-fuzz/smoke-*/"$target") printf 'new input' > "$arg/generated" ;;
    esac
done
printf 'started' > "$target.started"
for n in 1 2 3 4 5 6 7 8 9 10; do
    if test -f alpha.started && test -f beta.started; then break; fi
    sleep .1
done
test -f alpha.started && test -f beta.started
printf 'finished' > "$target.finished"
if test "$target" = alpha; then
    printf 'crash' > "${artifacts}crash-fixture"
    exit 7
fi
"#,
    )
    .expect("fake fuzzer");
    fs::set_permissions(&fuzzer, fs::Permissions::from_mode(0o755)).expect("executable fuzzer");
    let result = cli(root.path(), "fuzz")
        .env("CARGO_TARGET_DIR", &build_root)
        .env("TEST_PROJECT", root.path())
        .env("RS_INFRA_FUZZ_JOBS", "2")
        .output()
        .expect("fuzz CLI");
    let error = String::from_utf8_lossy(&result.stderr);
    assert!(!result.status.success());
    assert!(error.contains("fuzz smoke failed for target alpha"), "{error}");
    assert!(root.path().join("beta.finished").is_file(), "{error}");
    assert_eq!(fs::read_dir(targets).unwrap().count(), 1);
    let calls = fs::read_to_string(root.path().join("commands.log")).expect("Cargo calls");
    assert_eq!(calls.lines().filter(|line| line.contains("fuzz build")).count(), 1);
    assert!(!calls.contains("fuzz run"));
    let artifacts = root.path().join("fuzz/artifacts/alpha");
    let run = fs::read_dir(artifacts).unwrap().next().unwrap().unwrap().path();
    assert!(run.join("crash-fixture").is_file());
    assert!(run.join("fuzz.log").is_file());
}

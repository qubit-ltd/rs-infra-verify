// =============================================================================
//    Copyright (c) 2025 - 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================
//! Builds Linux fuzz binaries together and runs host smoke targets in bounded
//! slots.

use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::BufRead;
use std::io::BufReader;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::thread;
use std::time::Instant;

use anyhow::Context;
use anyhow::Result;
use anyhow::bail;
use anyhow::ensure;
use tempfile::Builder;

/// Builds all host fuzz targets once and joins every launched smoke process.
///
/// # Parameters
///
/// - `project`: Canonical project root.
/// - `nightly`: The Cargo and Rustc toolchain argument.
/// - `targets`: Validated unique cargo-fuzz binary names.
/// - `seconds`: Smoke time limit for each target.
/// - `max_len`: Input size limit for each target.
/// - `jobs`: Maximum concurrent host processes.
///
/// # Errors
///
/// Returns build, execution or artifact errors. Worker failures include the
/// target and its retained log/artifact location.
pub(crate) fn run(
    project: &Path,
    nightly: &str,
    targets: &[&str],
    seconds: u32,
    max_len: u32,
    jobs: usize,
) -> Result<()> {
    let host_info = command_output(Command::new("rustc").args([nightly, "-vV"]), "rustc host query")?;
    let host = host_info
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .filter(|host| {
            !host.is_empty()
                && host
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
        })
        .context("invalid rustc host triple in fuzz build")?;
    let build = target_root(project, nightly)?.join("infra-fuzz");
    fs::create_dir_all(&build).context("create fuzz build directory")?;
    let started = Instant::now();
    let status = Command::new("cargo")
        .args([nightly, "fuzz", "build", "--target", host, "--target-dir"])
        .arg(&build)
        .current_dir(project)
        .status()
        .context("failed to build fuzz targets")?;
    ensure!(status.success(), "fuzz build failed: {status}");
    println!("fuzz-build: completed in {:.2}s", started.elapsed().as_secs_f64());

    let binaries = build.join(host).join("release");
    for target in targets {
        ensure!(
            binaries.join(target).is_file(),
            "missing built fuzz target {target} in {}",
            binaries.display()
        );
    }
    let sysroot = command_output(
        Command::new("rustc").args([nightly, "--print", "target-libdir", "--target", host]),
        "rustc target library query",
    )?;
    let mut libraries = vec![binaries.join("deps"), PathBuf::from(sysroot.trim())];
    libraries.extend(
        env::split_paths(&env::var_os("LD_LIBRARY_PATH").unwrap_or_default())
            .filter(|path| !path.as_os_str().is_empty()),
    );
    let libraries = env::join_paths(libraries).context("join fuzz library paths")?;
    let mut asan = env::var("ASAN_OPTIONS").unwrap_or_default();
    if !asan.is_empty() {
        asan.push(':');
    }
    asan.push_str("detect_odr_violation=0");

    let scratch = Builder::new()
        .prefix("smoke-")
        .tempdir_in(&build)
        .context("create temporary fuzz corpus")?;
    let run_name = scratch.path().file_name().context("missing fuzz run name")?;
    let run = SmokeRun {
        project,
        binaries,
        scratch: scratch.path(),
        run_name,
        libraries,
        asan,
        seconds,
        max_len,
    };
    let workers = jobs.min(targets.len());
    let started = Instant::now();
    println!(
        "fuzz: using up to {workers} local slots for {} target(s)",
        targets.len()
    );
    let failures = thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|slot| {
                let run = &run;
                scope.spawn(move || {
                    targets
                        .iter()
                        .skip(slot)
                        .step_by(workers)
                        .filter_map(|target| {
                            run.run_target(target).err().map(|error| {
                                format!(
                                    "{error:#}. Reproduce a crash with cargo {nightly} fuzz run {target} <artifact>"
                                )
                            })
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        let mut failures = Vec::new();
        for handle in handles {
            failures.extend(handle.join().unwrap_or_else(|_| vec!["fuzz worker panicked".into()]));
        }
        failures
    });
    println!("fuzz-run: completed in {:.2}s", started.elapsed().as_secs_f64());
    ensure!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}

/// Paths and limits shared by the smoke workers in a single invocation.
struct SmokeRun<'a> {
    project: &'a Path,
    binaries: PathBuf,
    scratch: &'a Path,
    run_name: &'a std::ffi::OsStr,
    libraries: OsString,
    asan: String,
    seconds: u32,
    max_len: u32,
}

impl SmokeRun<'_> {
    /// Runs one fuzz binary with an isolated writable corpus and durable log.
    fn run_target(&self, target: &str) -> Result<()> {
        let artifact_dir = self.project.join("fuzz/artifacts").join(target).join(self.run_name);
        self.execute_target(target, &artifact_dir).with_context(|| {
            format!(
                "fuzz smoke failed for target {target}; log and crash artifacts in {}",
                artifact_dir.display()
            )
        })
    }

    /// Configures and waits for an individual smoke process.
    fn execute_target(&self, target: &str, artifacts: &Path) -> Result<()> {
        let corpus = self.scratch.join(target);
        fs::create_dir(&corpus).context("create writable fuzz corpus")?;
        fs::create_dir_all(artifacts).context("create fuzz artifact directory")?;
        let seeds = self.project.join("fuzz/corpus").join(target);
        let mut prefix = OsString::from("-artifact_prefix=");
        prefix.push(artifacts);
        prefix.push("/");
        let mut command = Command::new(self.binaries.join(target));
        command
            .current_dir(self.project)
            .env("ASAN_OPTIONS", &self.asan)
            .env("LD_LIBRARY_PATH", &self.libraries)
            .arg(format!("-max_total_time={}", self.seconds))
            .arg(format!("-max_len={}", self.max_len))
            .arg(prefix)
            .arg(&corpus);
        if seeds.is_dir() {
            command.arg(seeds);
        }
        let log = artifacts.join("fuzz.log");
        let output = fs::File::create(&log).context("create fuzz log")?;
        let output_copy = output.try_clone().context("duplicate fuzz log handle")?;
        let began = Instant::now();
        let status = command
            .stdout(output)
            .stderr(output_copy)
            .status()
            .context("launch fuzz binary")?;
        let summary = BufReader::new(fs::File::open(&log)?)
            .lines()
            .map_while(std::result::Result::ok)
            .filter(|line| line.starts_with("Done "))
            .last()
            .unwrap_or_default();
        println!(
            "fuzz-target: {target} completed in {:.2}s ({status}) {summary}",
            began.elapsed().as_secs_f64()
        );
        ensure!(status.success(), "{status}");
        Ok(())
    }
}

/// Gets the effective Cargo target root for the fuzz manifest.
fn target_root(project: &Path, nightly: &str) -> Result<PathBuf> {
    if let Some(path) = env::var_os("CARGO_TARGET_DIR") {
        return Ok(project.join(path));
    }
    let metadata = command_output(
        Command::new("cargo")
            .args([
                nightly,
                "metadata",
                "--no-deps",
                "--format-version",
                "1",
                "--manifest-path",
                "fuzz/Cargo.toml",
            ])
            .current_dir(project),
        "fuzz target directory query",
    )?;
    let metadata: serde_json::Value = serde_json::from_str(&metadata)?;
    let target = PathBuf::from(
        metadata["target_directory"]
            .as_str()
            .context("missing fuzz target directory")?,
    );
    if !target.is_absolute() {
        bail!("Cargo returned a relative fuzz target directory");
    }
    Ok(target)
}

/// Reads a successful tool query as UTF-8.
fn command_output(command: &mut Command, description: &str) -> Result<String> {
    let output = command.output().with_context(|| description.to_owned())?;
    ensure!(
        output.status.success(),
        "{description}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).with_context(|| description.to_owned())
}

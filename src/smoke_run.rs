// =============================================================================
//    Copyright (c) 2025 - 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================
//! Per-target execution and diagnostics for a prebuilt Linux smoke run.

use std::ffi::OsString;
use std::fs;
use std::io::BufRead;
use std::io::BufReader;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

use anyhow::Context;
use anyhow::Result;
use anyhow::ensure;

/// Paths and limits shared by the smoke workers in a single invocation.
pub(crate) struct SmokeRun<'a> {
    /// Project root used as the worker working directory.
    pub(crate) project: &'a Path,
    /// Directory of the built native fuzz executables.
    pub(crate) binaries: PathBuf,
    /// Temporary directory containing all writable per-target corpora.
    pub(crate) scratch: &'a Path,
    /// Unique name used for this run’s retained artifacts.
    pub(crate) run_name: &'a std::ffi::OsStr,
    /// Runtime dynamic library search path.
    pub(crate) libraries: OsString,
    /// AddressSanitizer options used by the smoke processes.
    pub(crate) asan: String,
    /// Time limit per smoke process.
    pub(crate) seconds: u32,
    /// Maximum input size accepted by libFuzzer.
    pub(crate) max_len: u32,
}

impl SmokeRun<'_> {
    /// Runs one fuzz binary with an isolated writable corpus and durable log.
    ///
    /// # Parameters
    ///
    /// - `target`: Name of the built fuzz target.
    ///
    /// # Errors
    ///
    /// Returns an error carrying the log and artifact path if setup or
    /// execution fails.
    pub(crate) fn run_target(&self, target: &str) -> Result<()> {
        let artifact_dir = self.project.join("fuzz/artifacts").join(target).join(self.run_name);
        self.execute_target(target, &artifact_dir).with_context(|| {
            format!(
                "fuzz smoke failed for target {target}; log and crash artifacts in {}",
                artifact_dir.display()
            )
        })
    }

    /// Configures and waits for an individual smoke process.
    ///
    /// # Parameters
    ///
    /// - `target`: Name of the built fuzz target.
    /// - `artifacts`: Per-target directory for the log and reproducing inputs.
    ///
    /// # Errors
    ///
    /// Returns a setup, launch or unsuccessful exit error.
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

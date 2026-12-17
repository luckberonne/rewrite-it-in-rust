#!/usr/bin/env node
// Runs the prebuilt cargo-riir binary that npm installed for this platform, as an optional
// dependency. Nothing is downloaded here.
"use strict";

const { spawnSync } = require("child_process");
const fs = require("fs");

const PACKAGES = {
  "linux x64": "cargo-riir-linux-x64",
  "linux arm64": "cargo-riir-linux-arm64",
  "darwin arm64": "cargo-riir-darwin-arm64",
  "win32 x64": "@luckb/cargo-riir-win32-x64",
};

function fail(message) {
  console.error(
    `cargo-riir: ${message}\n` +
      "Build it instead: cargo install --locked --git https://github.com/luckberonne/rewrite-it-in-rust cargo-riir",
  );
  process.exit(1);
}

const platform = `${process.platform} ${process.arch}`;
const pkg = PACKAGES[platform];
if (!pkg) {
  fail(
    `no prebuilt binary for ${platform}. There are binaries for Linux x64 and arm64 (glibc 2.34+), ` +
      "macOS on Apple Silicon and Windows x64.",
  );
}
const exe = process.platform === "win32" ? "cargo-riir.exe" : "cargo-riir";
let bin;
try {
  bin = require.resolve(`${pkg}/bin/${exe}`);
} catch {
  fail(
    `the ${pkg} package is missing. Reinstall without --no-optional or --omit=optional ` +
      "(on Linux with musl, such as Alpine, there is no prebuilt binary).",
  );
}
if (process.platform !== "win32") {
  try {
    fs.accessSync(bin, fs.constants.X_OK);
  } catch {
    try {
      fs.chmodSync(bin, 0o755);
    } catch {
      // Spawning will report it.
    }
  }
}

const result = spawnSync(bin, process.argv.slice(2), { stdio: "inherit", windowsHide: true });
if (result.error) {
  fail(result.error.message);
}
if (result.signal) {
  process.kill(process.pid, result.signal);
}
process.exit(result.status === null ? 1 : result.status);

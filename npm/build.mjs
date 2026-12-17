// Turns the archives of a GitHub release into npm packages: one per platform with the binary,
// and `cargo-riir`, which depends on all of them as optional dependencies and runs the one npm
// installed. Every archive is checked against SHA256SUMS first. The Windows package is scoped
// because npm's spam filter rejects the unscoped name.
//
//   gh release download v0.5.0 --repo luckberonne/rewrite-it-in-rust --dir assets
//   node npm/build.mjs v0.5.0 assets dist-npm
//   (cd dist-npm/cargo-riir-linux-x64 && npm publish) … and the main package last
//
// Prints the package directories, platform packages first: the order to publish in.

import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const TARGETS = [
  { target: "x86_64-unknown-linux-gnu", pkg: "cargo-riir-linux-x64", os: "linux", cpu: "x64", libc: "glibc" },
  { target: "aarch64-unknown-linux-gnu", pkg: "cargo-riir-linux-arm64", os: "linux", cpu: "arm64", libc: "glibc" },
  { target: "aarch64-apple-darwin", pkg: "cargo-riir-darwin-arm64", os: "darwin", cpu: "arm64" },
  { target: "x86_64-pc-windows-msvc", pkg: "@luckb/cargo-riir-win32-x64", os: "win32", cpu: "x64" },
];

const here = path.dirname(fileURLToPath(import.meta.url));

function die(message) {
  console.error(`npm/build.mjs: ${message}`);
  process.exit(1);
}

function extract(archive, into) {
  fs.mkdirSync(into, { recursive: true });
  // On Windows, Git Bash puts GNU tar first on PATH: it reads `D:\\...` as a remote host and
  // backslashes as escapes, and can't open zip. Windows' own tar.exe (bsdtar) does all three.
  const tar =
    process.platform === "win32"
      ? path.join(process.env.SystemRoot || "C:\\Windows", "System32", "tar.exe")
      : "tar";
  const cwd = path.dirname(archive);
  const file = path.basename(archive);
  const dest = (path.relative(cwd, into) || ".").split(path.sep).join("/");
  const run = (cmd, args) => execFileSync(cmd, args, { cwd, stdio: "inherit" });
  if (archive.endsWith(".zip") && process.platform !== "win32") {
    // GNU tar (Linux) can't read zip either; macOS tar can.
    try {
      run("unzip", ["-q", "-o", file, "-d", dest]);
    } catch {
      run(tar, ["-xf", file, "-C", dest]);
    }
  } else {
    run(tar, ["-xf", file, "-C", dest]);
  }
}

function main() {
  const [tag, assets, out] = process.argv.slice(2);
  if (!tag || !assets || !out || !/^v\d+\.\d+\.\d+/.test(tag)) {
    die("usage: node npm/build.mjs <vX.Y.Z> <release assets dir> <output dir>");
  }
  const version = tag.slice(1);
  const sums = new Map(
    fs
      .readFileSync(path.join(assets, "SHA256SUMS"), "utf8")
      .split("\n")
      .filter(Boolean)
      .map((line) => {
        const [hash, name] = line.trim().split(/\s+\*?/);
        return [name, hash];
      }),
  );
  const main = JSON.parse(fs.readFileSync(path.join(here, "cargo-riir", "package.json"), "utf8"));
  const readme = fs.readFileSync(path.join(here, "README.md"), "utf8");
  fs.rmSync(out, { recursive: true, force: true });
  const dirs = [];

  for (const t of TARGETS) {
    const windows = t.os === "win32";
    const base = `cargo-riir-${tag}-${t.target}`;
    const archive = `${base}${windows ? ".zip" : ".tar.gz"}`;
    const file = path.join(assets, archive);
    if (!fs.existsSync(file)) die(`missing ${archive} in ${assets}`);
    const want = sums.get(archive);
    if (!want) die(`${archive} is not in SHA256SUMS`);
    const got = createHash("sha256").update(fs.readFileSync(file)).digest("hex");
    if (got !== want) die(`${archive}: checksum ${got} does not match SHA256SUMS (${want})`);

    const scratch = path.join(out, ".extract", t.target);
    extract(file, scratch);
    const exe = windows ? "cargo-riir.exe" : "cargo-riir";
    const dir = path.join(out, t.pkg);
    fs.mkdirSync(path.join(dir, "bin"), { recursive: true });
    fs.copyFileSync(path.join(scratch, base, exe), path.join(dir, "bin", exe));
    if (!windows) fs.chmodSync(path.join(dir, "bin", exe), 0o755);
    const pkg = {
      name: t.pkg,
      version,
      description: `The cargo-riir binary for ${t.target}. Install cargo-riir instead: it picks this package when it fits.`,
      homepage: main.homepage,
      repository: main.repository,
      license: main.license,
      os: [t.os],
      cpu: [t.cpu],
      ...(t.libc ? { libc: [t.libc] } : {}),
      files: [`bin/${exe}`],
      preferUnplugged: true,
    };
    fs.writeFileSync(path.join(dir, "package.json"), `${JSON.stringify(pkg, null, 2)}\n`);
    fs.writeFileSync(
      path.join(dir, "README.md"),
      `# ${t.pkg}\n\nThe \`cargo-riir\` binary for \`${t.target}\`, from the [${tag} release](https://github.com/luckberonne/rewrite-it-in-rust/releases/tag/${tag}).\nInstall [\`cargo-riir\`](https://www.npmjs.com/package/cargo-riir) instead.\n`,
    );
    fs.copyFileSync(path.join(here, "..", "LICENSE"), path.join(dir, "LICENSE"));
    dirs.push(dir);
  }
  fs.rmSync(path.join(out, ".extract"), { recursive: true, force: true });

  const dir = path.join(out, "cargo-riir");
  fs.mkdirSync(path.join(dir, "bin"), { recursive: true });
  fs.copyFileSync(path.join(here, "cargo-riir", "bin", "cargo-riir.js"), path.join(dir, "bin", "cargo-riir.js"));
  fs.chmodSync(path.join(dir, "bin", "cargo-riir.js"), 0o755);
  main.version = version;
  for (const t of TARGETS) main.optionalDependencies[t.pkg] = version;
  fs.writeFileSync(path.join(dir, "package.json"), `${JSON.stringify(main, null, 2)}\n`);
  fs.writeFileSync(path.join(dir, "README.md"), readme);
  fs.copyFileSync(path.join(here, "..", "LICENSE"), path.join(dir, "LICENSE"));
  dirs.push(dir);

  console.log(dirs.join("\n"));
}

main();

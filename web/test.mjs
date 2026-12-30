// The scan of the page against the one of the terminal: the same report for the same files.
// node web/test.mjs riir-web.wasm cargo-riir FOLDER... (each one a git checkout, or inside of one)
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { lstatSync, readFileSync, realpathSync } from "node:fs";
import { basename, join } from "node:path";
import { need, ONE_BYTE, repoOf } from "./page/github.js";
import { folder, run } from "./page/wasi.js";

for (const [text, repo] of [
  ["jqlang/jq", "jqlang/jq"],
  [" https://github.com/jqlang/jq ", "jqlang/jq"],
  ["https://github.com/jqlang/jq.git", "jqlang/jq"],
  ["github.com/BurntSushi/ripgrep/tree/master/crates", "BurntSushi/ripgrep"],
  ["https://www.github.com/vercel/next.js?tab=readme#top", "vercel/next.js"],
  ["git@github.com:jqlang/jq.git", "jqlang/jq"],
  ["jq", null],
  ["https://gitlab.com/owner/name", null],
  ["owner/..", null],
  ["", null],
]) {
  assert.equal(repoOf(text), repo, text);
}

const [wasm, native, ...folders] = process.argv.slice(2);
assert(folders.length > 0, "usage: test.mjs riir-web.wasm cargo-riir FOLDER...");
const program = new WebAssembly.Module(readFileSync(wasm));
const read = { maxBuffer: 1 << 30, encoding: "utf8" };
for (const path of folders.map((f) => realpathSync(f))) {
  const name = basename(path);
  const files = execFileSync("git", ["-C", path, "ls-files", "-z"], read)
    .split("\0")
    .filter((f) => f && need(f) !== "none" && lstatSync(join(path, f)).isFile())
    .map((f) => [f, need(f) === "name" ? ONE_BYTE : new Uint8Array(readFileSync(join(path, f)))]);
  const { code, stdout, stderr } = run(program, name, folder(files), [`/${name}`]);
  assert.equal(code, 0, stderr);
  const { report, first, card } = JSON.parse(stdout);
  const expected = JSON.parse(execFileSync(native, ["scan", path, "--json"], read));
  expected.root = `/${name}`;
  assert.deepEqual(report, expected, name);
  assert(card.startsWith("<svg") && first.length <= 5);
  console.log(`${name}: ${files.length} files, same report`);
}

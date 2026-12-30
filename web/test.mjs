// The scan of the page against the one of the terminal: the same report for the same files.
// node web/test.mjs riir-web.wasm cargo-riir FOLDER... (each one a git checkout, or inside of one)
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { lstatSync, readFileSync, realpathSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { need, ONE_BYTE, repoOf } from "./page/github.js";
import { reason } from "./page/reasons.js";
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

// Every sentence of the verdict has its translations: `{}` stands for a value there.
const verdict = readFileSync(new URL("../src/verdict.rs", import.meta.url), "utf8");
const evaluate = verdict.slice(verdict.indexOf("pub fn evaluate"), verdict.indexOf("#[cfg(test)]"));
const sentences = [...evaluate.matchAll(/"((?:[^"\\]|\\.)*)"/g)]
  .map(([, text]) => text.replace(/\{\w*\}/g, "7"))
  .filter((text) => text.split(" ").length > 4);
assert(sentences.length >= 20, `only ${sentences.length} sentences found in src/verdict.rs`);
for (const text of sentences) {
  for (const lang of ["es", "zh-CN"]) assert.equal(reason(text, lang).lang, lang, text);
}
assert.equal(
  reason("Large (36,637 lines): incremental only, no big-bang rewrite", "es").text,
  "Es grande (36.637 líneas): solo por etapas, nunca todo de golpe",
);
assert.equal(reason("4.5% is already Rust: the migration has started", "es").text, "El 4,5% ya es Rust: la migración empezó");
assert.deepEqual(reason("Something new", "es"), { text: "Something new", lang: "en" });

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
  const { report, first, card, plan } = JSON.parse(stdout);
  const expected = JSON.parse(execFileSync(native, ["scan", path, "--json"], read));
  expected.root = `/${name}`;
  assert.deepEqual(report, expected, name);
  const read_plan = { ...read, cwd: dirname(path) };
  assert.equal(plan, execFileSync(realpathSync(native), ["plan", name], read_plan), `plan of ${name}`);
  assert(card.startsWith("<svg") && first.length <= 5);
  console.log(`${name}: ${files.length} files, same report and plan`);
}

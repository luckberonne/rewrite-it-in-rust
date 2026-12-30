// The scan of the page against the one of the terminal: the same report for the same files.
// node web/test.mjs riir-web.wasm cargo-riir FOLDER... (each one a git checkout, or inside of one)
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, lstatSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join } from "node:path";
import { crc32, deflateRawSync } from "node:zlib";
import { prepare } from "./examples.mjs";
import { download, listOf, need, ONE_BYTE, readyList, repoOf } from "./page/github.js";
import { reason } from "./page/reasons.js";
import { folder, run } from "./page/wasi.js";
import { unzip } from "./page/zip.js";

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

// The lists of the examples: made by the site's build, which does not fail when GitHub does, and
// read by the page without a call to GitHub's API.
{
  const site = mkdtempSync(join(tmpdir(), "riir-examples-"));
  writeFileSync(join(site, "index.html"), '<button data-repo="a/one"></button><button data-repo="a/two"></button>');
  const sha = "1".repeat(40);
  const tree = [
    { path: "src", type: "tree", mode: "040000" },
    { path: "src/a.py", type: "blob", mode: "100644", size: 2, url: "left out" },
    { path: "logo.png", type: "blob", mode: "100644", size: 9 },
  ];
  const at = Date.parse("2030-01-10T00:00:00Z");
  const github = async (url) => {
    if (url.includes("a/two")) return new Response("", { status: 403 });
    return Response.json({ sha, tree, truncated: false });
  };
  assert.deepEqual(await prepare(site, { ask: github, now: at, warn: () => {} }), ["a/one"]);
  const file = join(site, "assets", listOf("a/one"));
  assert(!existsSync(join(site, "assets", listOf("a/two"))));

  const real = globalThis.fetch;
  const asked = [];
  globalThis.fetch = async (url) => {
    asked.push(url);
    if (url.startsWith("https://raw.")) return new Response("x\n");
    return existsSync(url) ? new Response(readFileSync(url)) : new Response("", { status: 404 });
  };
  const assets = join(site, "assets/");
  const list = await readyList(assets, "a/one", at + 13 * 86_400_000);
  assert.equal(list.sha, sha);
  assert.equal(await readyList(assets, "a/one", at + 15 * 86_400_000), undefined, "too old");
  assert.equal(await readyList(assets, "a/two", at), undefined, "never made");
  asked.length = 0;
  const got = await download("a/one", () => {}, list);
  assert.deepEqual(asked, [`https://raw.githubusercontent.com/a/one/${sha}/src/a.py`]);
  assert.deepEqual([got.sha, got.files.map(([path]) => path)], [sha, ["logo.png", "src/a.py"]]);
  assert(!readFileSync(file, "utf8").includes("left out"));
  globalThis.fetch = real;
  rmSync(site, { recursive: true });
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

/** A ZIP of `[path, content, options]`, to make the ones that `git archive` does not. */
function zipOf(list, comment = "") {
  const parts = [];
  const directory = [];
  let at = 0;
  for (const [path, content, { method = 8, size, mode, locked } = {}] of list) {
    const name = Buffer.from(path);
    const data = Buffer.from(content);
    const packed = method === 8 ? deflateRawSync(data) : data;
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(name.length, 26);
    const entry = Buffer.alloc(46);
    entry.writeUInt32LE(0x02014b50, 0);
    entry.writeUInt16LE(mode ? 0x0314 : 0x0014, 4);
    entry.writeUInt16LE(locked ? 1 : 0, 8);
    entry.writeUInt16LE(method, 10);
    entry.writeUInt32LE(crc32(data), 16);
    entry.writeUInt32LE(packed.length, 20);
    entry.writeUInt32LE(size ?? data.length, 24);
    entry.writeUInt16LE(name.length, 28);
    entry.writeUInt32LE(((mode ?? 0) << 16) >>> 0, 38);
    entry.writeUInt32LE(at, 42);
    parts.push(local, name, packed);
    directory.push(entry, name);
    at += local.length + name.length + packed.length;
  }
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(list.length, 10);
  end.writeUInt32LE(Buffer.concat(directory).length, 12);
  end.writeUInt32LE(at, 16);
  end.writeUInt16LE(comment.length, 20);
  return new Blob([...parts, ...directory, end, comment]);
}

const text = async (file) => new TextDecoder().decode(await file.read());
const commit = "0123456789".repeat(4);
const github = await unzip(
  zipOf(
    [
      ["jq-master/", "", { method: 0 }],
      ["jq-master/src/a.c", "int a;\n"],
      ["jq-master/b.md", "b", { method: 0 }],
      ["jq-master/link", "src/a.c", { mode: 0o120777 }],
      ["jq-master/../out", "no"],
      ["__MACOSX/jq-master/._b.md", "no"],
    ],
    commit,
  ),
  "jq-master.zip",
);
assert.deepEqual([github.name, github.sha], ["jq", commit]);
assert.deepEqual(github.files.map((f) => f.path), ["src/a.c", "b.md"]);
assert.deepEqual([await text(github.files[0]), await text(github.files[1])], ["int a;\n", "b"]);
assert.equal((await unzip(zipOf([["Next.js-canary/a", "a"]]), "x.zip", "next.js")).name, "next.js");
// Without a folder around everything, the name is the one of the file.
const loose = await unzip(zipOf([["src/a.c", "a"], ["README", "r"]]), "mine.ZIP");
assert.deepEqual([loose.name, loose.sha, loose.files[0].path], ["mine", undefined, "src/a.c"]);
for (const bad of [new Blob(["not a zip, but long enough to be looked into"]), new Blob([]), zipOf([])]) {
  await assert.rejects(unzip(bad, "x.zip"), { kind: "zip" });
}
for (const options of [{ size: 3 }, { size: 9000 }, { locked: true }, { method: 12 }]) {
  const [file] = (await unzip(zipOf([["a/b", "x".repeat(100), options]]), "x.zip")).files;
  await assert.rejects(file.read(), { kind: "zip" }, JSON.stringify(options));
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
  const scanned = (tree) => {
    const { code, stdout, stderr } = run(program, name, folder(tree), [`/${name}`]);
    assert.equal(code, 0, stderr);
    return JSON.parse(stdout);
  };
  const answer = scanned(files);
  const { report, first, card, plan } = answer;
  const expected = JSON.parse(execFileSync(native, ["scan", path, "--json"], read));
  expected.root = `/${name}`;
  assert.deepEqual(report, expected, name);
  const read_plan = { ...read, cwd: dirname(path) };
  assert.equal(plan, execFileSync(realpathSync(native), ["plan", name], read_plan), `plan of ${name}`);
  assert(card.startsWith("<svg") && first.length <= 5);

  // The ZIP of GitHub is the one of `git archive`, with a folder around: of the files as they are
  // now, committed or not.
  const git = (args, options) => execFileSync("git", ["-C", path, ...args], options);
  const tree = git(["stash", "create"], read).trim() || "HEAD";
  const zip = git(["archive", "--format=zip", `--prefix=${name}-main/`, tree], { maxBuffer: 1 << 30 });
  const unzipped = await unzip(new Blob([zip]), `${name}.zip`, name);
  assert.equal(unzipped.name, name);
  const kept = unzipped.files.filter((f) => need(f.path) !== "none").sort((a, b) => (a.path < b.path ? -1 : 1));
  const inside = [];
  for (const f of kept) inside.push([f.path, need(f.path) === "name" ? ONE_BYTE : await f.read()]);
  assert.deepEqual(scanned(inside), answer, `ZIP of ${name}`);
  console.log(`${name}: ${files.length} files, same report and plan, from the folder and from a ZIP`);
}

// Run when the site is built: gets the list of files of each example of the page, so that trying one
// does not use up the visitor's requests to GitHub's API. A list that cannot be had is left out, and
// the page asks GitHub for it, as for any other repository.
// node web/examples.mjs SITE
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { pathToFileURL } from "node:url";
import { listOf } from "./page/github.js";

/** Writes the lists into the built `site`, and returns the examples that have one. */
export async function prepare(site, { ask = fetch, now = Date.now(), warn = console.warn } = {}) {
  const page = readFileSync(join(site, "index.html"), "utf8");
  const examples = [...page.matchAll(/data-repo="([^"]+)"/g)].map(([, repo]) => repo);
  // In GitHub Actions, its token has a much higher limit than an address shared with others.
  const token = process.env.GITHUB_TOKEN;
  const headers = token ? { authorization: `Bearer ${token}` } : {};
  const done = [];
  for (const repo of examples) {
    try {
      const url = `https://api.github.com/repos/${repo}/git/trees/HEAD?recursive=1`;
      const answer = await ask(url, { headers, signal: AbortSignal.timeout(30_000) });
      if (!answer.ok) throw new Error(`GitHub answered ${answer.status}`);
      const { sha, tree, truncated } = await answer.json();
      if (truncated) throw new Error("the list is cut short");
      const blobs = tree
        .filter((f) => f.type === "blob")
        .map(({ path, type, mode, size }) => ({ path, type, mode, size }));
      const file = join(site, "assets", listOf(repo));
      mkdirSync(dirname(file), { recursive: true });
      writeFileSync(file, JSON.stringify({ date: new Date(now).toISOString(), sha, tree: blobs }));
      done.push(repo);
    } catch (e) {
      // `::warning::` shows in the summary of the run.
      warn(`::warning::no list for ${repo}: ${e.message}`);
    }
  }
  return done;
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const done = await prepare(process.argv[2] ?? "site/dist");
  console.log(`lists of files ready: ${done.join(", ") || "none"}`);
}

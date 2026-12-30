// The files of a public GitHub repository, straight from GitHub: one call to its API for the list
// (60 an hour without an account), and the files from raw.githubusercontent.com. The site has the
// lists of its examples ready (web/examples.mjs): those make no call to the API.

/** Past this, a clone and a terminal are faster than a request per file. */
const MOST_FILES = 3000;
const MOST_BYTES = 60_000_000;
const AT_ONCE = 40;
/** A ready list older than this is not used: the site may have stopped being rebuilt. */
const MOST_DAYS = 14;

/** `scan` only looks at the names of these, so one byte stands for each. */
const BINARY =
  /\.(png|jpe?g|gif|webp|avif|ico|icns|bmp|tiff?|psd|woff2?|ttf|otf|eot|mp[34]|m4[av]|mov|avi|webm|ogg|wav|flac|pdf|zip|gz|tgz|bz2|xz|zst|7z|rar|jar|exe|dll|so|dylib|wasm)$/i;
export const ONE_BYTE = new Uint8Array(1);

/** `kind` says which message of the page fits: `missing`, `limit`, `big` or `failed`. */
export class Refused extends Error {
  constructor(kind, message = kind) {
    super(message);
    this.kind = kind;
  }
}

/** `owner/name` from what people paste: a link to any page of the repository, or its short name. */
export function repoOf(text) {
  const path = text
    .trim()
    .replace(/^(?:git\+)?(?:https?:\/\/|ssh:\/\/)?(?:git@)?(?:www\.)?github\.com[/:]/i, "");
  const found = /^([a-z\d](?:[a-z\d-]*[a-z\d])?)\/([\w.-]+?)(?:\.git)?(?:[/?#].*)?$/i.exec(path);
  return found && !/^\.+$/.test(found[2]) ? `${found[1]}/${found[2]}` : null;
}

async function get(url) {
  const answer = await fetch(url);
  if (answer.ok) return answer;
  if (answer.status === 403 || answer.status === 429) {
    const refused = new Refused("limit");
    // When its count of the API starts again, in seconds. Not there for the other limits.
    if (answer.headers.get("x-ratelimit-remaining") === "0") {
      refused.until = Number(answer.headers.get("x-ratelimit-reset")) * 1000 || undefined;
    }
    throw refused;
  }
  if (answer.status === 404) throw new Refused("missing");
  throw new Refused("failed", `GitHub answered ${answer.status}`);
}

/** Hidden files and folders are not scanned, except those that say what to leave out. */
const hidden = (path) =>
  path.split("/").some((part) => part.startsWith(".")) && !/(^|\/)\.(git)?ignore$/.test(path);

/** What the scan needs of a file: `"none"`, its `"name"` or its `"bytes"`. */
export const need = (path) => (hidden(path) ? "none" : BINARY.test(path) ? "name" : "bytes");

/** Where the ready list of an example is, inside the assets of the site. */
export const listOf = (repo) => `examples/${repo.replace("/", "__")}.json`;

/** The ready list of an example, if it is there and recent: `{date, sha, tree}`. */
export async function readyList(assets, repo, now = Date.now()) {
  try {
    const answer = await fetch(assets + listOf(repo));
    if (!answer.ok) return undefined;
    const list = await answer.json();
    return now - Date.parse(list.date) < MOST_DAYS * 86_400_000 ? list : undefined;
  } catch {
    // GitHub is asked instead.
    return undefined;
  }
}

/** GitHub's answer for the files of the default branch. */
const ask = async (repo) =>
  (await get(`https://api.github.com/repos/${repo}/git/trees/HEAD?recursive=1`)).json();

export async function download(repo, onProgress = () => {}, ready = undefined) {
  const { sha, tree, truncated } = ready ?? (await ask(repo));
  // No links or submodules: `scan` does not follow them.
  const wanted = tree.filter((f) => f.type === "blob" && f.mode !== "120000");
  const needed = wanted.filter((f) => need(f.path) === "bytes");
  const bytes = needed.reduce((sum, f) => sum + f.size, 0);
  if (truncated || needed.length > MOST_FILES || bytes > MOST_BYTES) throw new Refused("big");

  const files = wanted.filter((f) => need(f.path) === "name").map((f) => [f.path, ONE_BYTE]);
  let next = 0;
  let done = 0;
  const work = async () => {
    while (next < needed.length) {
      const { path } = needed[next++];
      const url = path.split("/").map(encodeURIComponent).join("/");
      const file = await get(`https://raw.githubusercontent.com/${repo}/${sha}/${url}`);
      files.push([path, new Uint8Array(await file.arrayBuffer())]);
      onProgress(++done, needed.length);
    }
  };
  try {
    await Promise.all(Array.from({ length: AT_ONCE }, work));
  } catch (e) {
    // The others stop too.
    next = needed.length;
    throw e;
  }
  // The order of the downloads must not show in the report.
  files.sort(([a], [b]) => (a < b ? -1 : 1));
  return { sha, files };
}

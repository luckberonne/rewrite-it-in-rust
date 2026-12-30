// The files of a .zip that the person picked, read here: what GitHub gives in "Download ZIP" asks
// nothing of its API. Only what such a file needs: stored or deflated entries, no password, no ZIP64.

/** `kind` says which message of the page fits: `zip` (not one that can be read) or `big_zip`. */
export class BadZip extends Error {
  constructor(kind = "zip") {
    super(kind);
    this.kind = kind;
  }
}

const bytesOf = async (blob, from, to) => new Uint8Array(await blob.slice(from, to).arrayBuffer());
const viewOf = (bytes) => new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);

/** Inflates up to `size` bytes: an entry that gives more than it says is stopped there. */
async function inflate(blob, size) {
  const reader = blob.stream().pipeThrough(new DecompressionStream("deflate-raw")).getReader();
  const out = new Uint8Array(size);
  let at = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    if (at + value.length > size) {
      await reader.cancel();
      throw new BadZip();
    }
    out.set(value, at);
    at += value.length;
  }
  if (at !== size) throw new BadZip();
  return out;
}

/** The entries that the central directory lists, without folders or links. */
async function entries(blob) {
  // It ends with a record of 22 bytes and a comment of at most 65,535.
  const from = Math.max(0, blob.size - 22 - 0xffff);
  const tail = await bytesOf(blob, from, blob.size);
  const end = viewOf(tail);
  let at = tail.length - 22;
  while (at >= 0 && !(end.getUint32(at, true) === 0x06054b50 && at + 22 + end.getUint16(at + 20, true) === tail.length)) at--;
  if (at < 0) throw new BadZip();
  const count = end.getUint16(at + 10, true);
  const length = end.getUint32(at + 12, true);
  const start = end.getUint32(at + 16, true);
  if (count === 0xffff || length === 0xffffffff || start === 0xffffffff) throw new BadZip("big_zip");
  // `git archive`, and so GitHub, writes the commit in the comment.
  const comment = new TextDecoder().decode(tail.subarray(at + 22));

  const directory = await bytesOf(blob, start, start + length);
  const view = viewOf(directory);
  const found = [];
  for (let i = 0, here = 0; i < count; i++) {
    if (here + 46 > directory.length || view.getUint32(here, true) !== 0x02014b50) throw new BadZip();
    const unix = view.getUint8(here + 5) === 3;
    const locked = view.getUint16(here + 8, true) & 1;
    const method = view.getUint16(here + 10, true);
    const packed = view.getUint32(here + 20, true);
    const size = view.getUint32(here + 24, true);
    const nameLength = view.getUint16(here + 28, true);
    const mode = view.getUint32(here + 38, true) >>> 16;
    const header = view.getUint32(here + 42, true);
    const path = new TextDecoder().decode(directory.subarray(here + 46, here + 46 + nameLength));
    here += 46 + nameLength + view.getUint16(here + 30, true) + view.getUint16(here + 32, true);
    // Folders, what macOS adds, and links: `scan` does not follow them.
    if (path.endsWith("/") || path.startsWith("__MACOSX/") || (unix && (mode & 0o170000) === 0o120000)) continue;
    // Names that would leave the folder.
    if (path.split("/").some((part) => part === "" || part === "." || part === "..")) continue;

    const read = async () => {
      if (locked || (method !== 0 && method !== 8) || packed === 0xffffffff) throw new BadZip();
      const local = viewOf(await bytesOf(blob, header, header + 30));
      if (local.byteLength < 30 || local.getUint32(0, true) !== 0x04034b50) throw new BadZip();
      const data = header + 30 + local.getUint16(26, true) + local.getUint16(28, true);
      const body = blob.slice(data, data + packed);
      if (method === 8) return inflate(body, size);
      return new Uint8Array(await body.arrayBuffer());
    };
    found.push({ path, size, read });
  }
  return { comment, found };
}

/**
 * The name of the project, the commit when the file says it, and its files as `{path, size, read}`.
 * `expected` is the name of the repository that the person was asking for, if any.
 */
export async function unzip(blob, filename, expected) {
  const { comment, found } = await entries(blob);
  if (!found.length) throw new BadZip();
  const sha = /^[\da-f]{40}$/.test(comment) ? comment : undefined;
  // One folder around everything, as GitHub does: `name-branch/`.
  const top = found[0].path.split("/")[0];
  const wrapped = found.every((f) => f.path.startsWith(`${top}/`));
  let name = wrapped ? top : filename.replace(/\.zip$/i, "");
  // As the folder of a clone is called.
  if (expected && name.toLowerCase().startsWith(`${expected.toLowerCase()}-`)) name = expected;
  else if (sha) name = name.replace(/-(?:main|master|HEAD|[\da-f]{40})$/, "");
  const files = wrapped ? found.map((f) => ({ ...f, path: f.path.slice(top.length + 1) })) : found;
  return { name, sha, files };
}

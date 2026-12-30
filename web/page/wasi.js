// The part of WASI preview 1 that `riir-web` uses, over a folder held in memory. Read only.
const OK = 0, BADF = 8, INVAL = 28, NOENT = 44, NOTDIR = 54, ROFS = 69;
const CHAR = 2, DIR = 3, FILE = 4;

class Exit extends Error {
  constructor(code) {
    super(`exit ${code}`);
    this.code = code;
  }
}

/** A tree of Maps (folders) and Uint8Arrays (files) from `[path, bytes]` pairs. */
export function folder(files) {
  const root = new Map();
  for (const [path, bytes] of files) {
    const parts = path.split("/");
    const name = parts.pop();
    let dir = root;
    for (const part of parts) {
      if (!dir.has(part)) dir.set(part, new Map());
      dir = dir.get(part);
    }
    dir.set(name, bytes);
  }
  return root;
}

/** Runs a program with `/name` as its only folder. Gives its exit code and what it wrote. */
export function run(module, name, root, args) {
  const text = new TextEncoder();
  const written = { 1: [], 2: [] };
  const inodes = new Map();
  const open = new Map([
    [0, { type: CHAR }],
    [1, { type: CHAR }],
    [2, { type: CHAR }],
    [3, { type: DIR, node: root }],
  ]);
  let next = 4;
  let memory;
  const view = () => new DataView(memory.buffer);
  const bytes = (at, len) => new Uint8Array(memory.buffer, at, len);
  const u32 = (at, n) => view().setUint32(at, n, true);
  const u64 = (at, n) => view().setBigUint64(at, BigInt(n), true);
  const typeOf = (node) => (node instanceof Map ? DIR : FILE);
  const inode = (node) => {
    if (!inodes.has(node)) inodes.set(node, inodes.size + 1);
    return inodes.get(node);
  };

  const find = (fd, at, len) => {
    const from = open.get(fd);
    if (!from) return { error: BADF };
    if (from.type !== DIR) return { error: NOTDIR };
    const above = [from.node];
    for (const part of new TextDecoder().decode(bytes(at, len)).split("/")) {
      const here = above.at(-1);
      if (!(here instanceof Map)) return { error: NOTDIR };
      if (part === "" || part === ".") continue;
      if (part === "..") {
        if (above.length === 1) return { error: NOENT };
        above.pop();
        continue;
      }
      if (!here.has(part)) return { error: NOENT };
      above.push(here.get(part));
    }
    return { node: above.at(-1) };
  };

  const stat = (at, type, node) => {
    bytes(at, 64).fill(0);
    u64(at + 8, node ? inode(node) : 0);
    view().setUint8(at + 16, type);
    u64(at + 24, 1);
    u64(at + 32, type === FILE ? node.length : 0);
    return OK;
  };

  const list = (items, pointers, buffer) => {
    for (const item of items) {
      u32(pointers, buffer);
      pointers += 4;
      bytes(buffer, item.length).set(item);
      buffer += item.length;
    }
    return OK;
  };
  const argv = ["riir-web", ...args].map((a) => text.encode(`${a}\0`));
  const preopen = text.encode(`/${name}`);

  const wasi = {
    args_sizes_get(count, size) {
      u32(count, argv.length);
      u32(size, argv.reduce((sum, a) => sum + a.length, 0));
      return OK;
    },
    args_get: (pointers, buffer) => list(argv, pointers, buffer),
    environ_sizes_get(count, size) {
      u32(count, 0);
      u32(size, 0);
      return OK;
    },
    environ_get: () => OK,
    random_get(at, len) {
      for (let i = 0; i < len; i += 65536) {
        const part = crypto.getRandomValues(new Uint8Array(Math.min(65536, len - i)));
        bytes(at + i, part.length).set(part);
      }
      return OK;
    },
    clock_time_get(_id, _precision, at) {
      u64(at, Date.now() * 1_000_000);
      return OK;
    },
    fd_close: (fd) => (open.delete(fd) ? OK : BADF),
    fd_fdstat_get(fd, at) {
      const file = open.get(fd);
      if (!file) return BADF;
      bytes(at, 24).fill(0);
      view().setUint8(at, file.type);
      view().setBigUint64(at + 8, 0xffffffffffffffffn, true);
      view().setBigUint64(at + 16, 0xffffffffffffffffn, true);
      return OK;
    },
    fd_filestat_get(fd, at) {
      const file = open.get(fd);
      return file ? stat(at, file.type, file.node) : BADF;
    },
    fd_prestat_get(fd, at) {
      if (fd !== 3) return BADF;
      u32(at, 0);
      u32(at + 4, preopen.length);
      return OK;
    },
    fd_prestat_dir_name(fd, at, len) {
      if (fd !== 3) return BADF;
      bytes(at, len).set(preopen.subarray(0, len));
      return OK;
    },
    fd_read(fd, vectors, count, done) {
      const file = open.get(fd);
      if (!file || file.type === DIR) return BADF;
      let total = 0;
      for (let i = 0; file.type === FILE && i < count; i++) {
        const at = view().getUint32(vectors + i * 8, true);
        const len = view().getUint32(vectors + i * 8 + 4, true);
        const part = file.node.subarray(file.at, file.at + len);
        bytes(at, part.length).set(part);
        file.at += part.length;
        total += part.length;
      }
      u32(done, total);
      return OK;
    },
    fd_readdir(fd, at, len, cookie, done) {
      const dir = open.get(fd);
      if (dir?.type !== DIR) return BADF;
      // One order for every call on this folder: a cookie is a position in it.
      dir.entries ??= [[".", dir.node], ["..", dir.node], ...dir.node];
      let used = 0;
      for (let i = Number(cookie); i < dir.entries.length && used < len; i++) {
        const [entryName, node] = dir.entries[i];
        const label = text.encode(entryName);
        const entry = new Uint8Array(24 + label.length);
        const head = new DataView(entry.buffer);
        head.setBigUint64(0, BigInt(i + 1), true);
        head.setBigUint64(8, BigInt(inode(node)), true);
        head.setUint32(16, label.length, true);
        head.setUint8(20, typeOf(node));
        entry.set(label, 24);
        // The last entry may be cut: a full buffer says that there is more.
        const part = entry.subarray(0, len - used);
        bytes(at + used, part.length).set(part);
        used += part.length;
      }
      u32(done, used);
      return OK;
    },
    fd_seek(fd, offset, whence, at) {
      const file = open.get(fd);
      if (file?.type !== FILE) return BADF;
      const to = [0, file.at, file.node.length][whence] + Number(offset);
      if (!(to >= 0)) return INVAL;
      file.at = to;
      u64(at, to);
      return OK;
    },
    fd_write(fd, vectors, count, done) {
      if (!written[fd]) return BADF;
      let total = 0;
      for (let i = 0; i < count; i++) {
        const at = view().getUint32(vectors + i * 8, true);
        const len = view().getUint32(vectors + i * 8 + 4, true);
        written[fd].push(bytes(at, len).slice());
        total += len;
      }
      u32(done, total);
      return OK;
    },
    path_filestat_get(fd, _flags, path, len, at) {
      const { error, node } = find(fd, path, len);
      return error ?? stat(at, typeOf(node), node);
    },
    path_open(fd, _dirflags, path, len, flags, _rights, _inheriting, _fdflags, at) {
      const { error, node } = find(fd, path, len);
      if (error) return error;
      // Create, exclusive or truncate.
      if (flags & 0b1101) return ROFS;
      if (flags & 0b10 && typeOf(node) !== DIR) return NOTDIR;
      open.set(next, { type: typeOf(node), node, at: 0 });
      u32(at, next++);
      return OK;
    },
    // Nothing here is a link.
    path_readlink: (fd, path, len) => find(fd, path, len).error ?? INVAL,
    proc_exit(code) {
      throw new Exit(code);
    },
  };

  const instance = new WebAssembly.Instance(module, { wasi_snapshot_preview1: wasi });
  memory = instance.exports.memory;
  let code = 0;
  try {
    instance.exports._start();
  } catch (e) {
    if (!(e instanceof Exit)) throw e;
    code = e.code;
  }
  const all = (parts) => {
    const decoder = new TextDecoder();
    return parts.map((p) => decoder.decode(p, { stream: true })).join("") + decoder.decode();
  };
  return { code, stdout: all(written[1]), stderr: all(written[2]) };
}

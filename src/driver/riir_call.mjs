// Call one function of a JavaScript module and print what it gives, for `cargo riir diff`.
//
// Printed by `cargo riir driver javascript`. Keep it in the project (drivers/riir_call.mjs). The same
// file runs the original and the port, so both are judged in the same way:
//
//     [diff]
//     old = "node drivers/riir_call.mjs slug"
//     new = "node drivers/riir_call.mjs target/release/libfast_slug.so --without slug"
//
//     [[diff.case]]
//     name = "slugify"
//     stdin = "corpus/a.txt"
//     args = "slugify --args '[{\"sep\": \"_\"}]'"
//
// The function gets the input as its first argument. It prints the value with its types (-0 is not 0,
// undefined is not null), what it throws with its message, and the arguments if the call changed them.
// A promise is awaited. An object of a class is the name of the class and its public properties;
// those that start with _ or # are not shown. A value of a kind that it does not know stops it with
// SIGABRT, so that it never passes for a match.

import childProcess from "node:child_process";
import fs from "node:fs";
import nodeModule from "node:module";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { parseArgs, types } from "node:util";
import workerThreads from "node:worker_threads";

const HELP = `usage: riir_call.mjs MODULE FUNCTION [options]

Call a function of a module with the input on stdin.

  MODULE          a file, an installed package, or a library that Cargo built
                  (target/release/libfast_slug.so)
  FUNCTION        its name in the module; "Class.method" works, "default" is the default export and
                  "." the module itself (module.exports = function)
  --new           FUNCTION is a class: make an object of it, and show it or use --then
  --bytes         the input is a Buffer, not text
  --lines         one call for each line of the input
  --json          the input is JSON: a list of arguments, or {"args": []}
  --no-input      do not read stdin
  --args JSON     list of arguments, after the input
  --then WHAT     apply to the value before printing it: String, Number, Array, JSON, or a method
                  without arguments (.toArray). Repeatable
  --attributes    show an object that can be iterated, or one of the runtime, by its properties alone
  --without WHAT  stop if this package, file or folder is imported or read, or if a program or a
                  worker starts: a port must not call the original. Repeatable`;

const MOST_LINES = 5_000_000;
const MOST_DEPTH = 1_000;

/** Wrong setup, or a value that cannot be compared. */
class Wrong extends Error {}
/** The input is no call: both sides refuse it alike. */
class NotACall extends Error {}

// The library can replace these.
const { abort, exit } = process;
const { writeSync } = fs;
const has = (o, k) => Object.prototype.hasOwnProperty.call(o, k);

function write(fd, data) {
  let left = Buffer.from(data);
  while (left.length) {
    try {
      left = left.subarray(writeSync(fd, left));
    } catch (e) {
      if (e.code !== "EAGAIN") throw e;
    }
  }
}

/** Not an answer, and two of these must not pass for a match: a crash never does. */
function stop(why) {
  try {
    write(2, `riir_call.mjs: ${why}\n`);
  } catch {
    // Closed.
  }
  abort.call(process);
}

const BUILTIN = new Map();
for (const [prefix, holder] of [["", globalThis], ["Intl.", Intl], ["WebAssembly.", globalThis.WebAssembly],
  ["Temporal.", globalThis.Temporal]]) {
  for (const n of holder ? Object.getOwnPropertyNames(holder) : []) {
    // Some of the globals warn when they are read.
    const { value, get } = Object.getOwnPropertyDescriptor(holder, n);
    let found = value;
    if (get && /^[A-Z]/.test(n)) {
      try {
        found = holder[n];
      } catch {
        // Not there without a flag.
      }
    }
    if (typeof found === "function" && found.prototype) BUILTIN.set(found.prototype, prefix + n);
  }
}
// Those that have no name of their own.
for (const o of [[][Symbol.iterator](), (function* () {})(), (async function* () {})()]) {
  for (let p = Object.getPrototypeOf(o); p && p !== Object.prototype; p = Object.getPrototypeOf(p)) {
    if (!BUILTIN.has(p)) BUILTIN.set(p, "Iterator");
  }
}

function key(k) {
  return typeof k === "symbol" ? `[${symbol(k)}]` : JSON.stringify(k);
}

function symbol(s) {
  const shared = Symbol.keyFor(s);
  if (shared !== undefined) return `Symbol.for(${JSON.stringify(shared)})`;
  return s.description === undefined ? "Symbol()" : `Symbol(${JSON.stringify(s.description)})`;
}

function number(n) {
  return Object.is(n, -0) ? "-0" : String(n);
}

/** The name of the class of an object, and "" for a plain one. */
function kindOf(v) {
  const proto = Object.getPrototypeOf(v);
  if (proto === null) return "null-prototype";
  if (proto === Object.prototype) return "";
  if (BUILTIN.has(proto)) return BUILTIN.get(proto);
  const made = Object.getOwnPropertyDescriptor(proto, "constructor")?.value;
  return typeof made === "function" ? made.name || "(a class without a name)" : "(an object with its own prototype)";
}

/** The first class of the runtime among those of an object. */
function builtinOf(v) {
  for (let p = Object.getPrototypeOf(v); p; p = Object.getPrototypeOf(p)) {
    if (BUILTIN.has(p)) return BUILTIN.get(p);
  }
  return "Object";
}

/** The public properties of an object of a class and of the class, methods apart: a class made in
    Rust has getters where one in JavaScript has fields. */
function properties(v, skip = [], runtime = false) {
  const names = new Set(Reflect.ownKeys(v));
  for (let p = Object.getPrototypeOf(v); p && p !== Object.prototype; p = Object.getPrototypeOf(p)) {
    if (BUILTIN.has(p) && !runtime) break;
    for (const n of Reflect.ownKeys(p)) {
      const { get, value } = Object.getOwnPropertyDescriptor(p, n);
      if (n !== "constructor" && typeof n === "string" && (get || (value !== undefined && typeof value !== "function"))) {
        names.add(n);
      }
    }
  }
  const strings = [];
  const symbols = [];
  for (const n of names) {
    if (typeof n === "symbol") symbols.push(n);
    else if (!n.startsWith("_") && !skip.includes(n)) strings.push(n);
  }
  return [...strings.sort(), ...symbols];
}

/** Writes a value so that two different ones do not look the same. What it does not know how to show
    in full is `Wrong`. */
class Printer {
  out = [];
  inside = [];

  constructor(partial = false) {
    this.partial = partial;
  }

  line(depth, ...parts) {
    if (this.out.length >= MOST_LINES) {
      throw new Wrong(`the value takes more than ${MOST_LINES} lines: choose a part of it with --then`);
    }
    this.out.push("  ".repeat(depth) + parts.join(""));
  }

  show(v, depth = 0, before = "", after = "") {
    switch (typeof v) {
      case "string":
        return this.line(depth, before, JSON.stringify(v), after);
      case "number":
        return this.line(depth, before, number(v), after);
      case "bigint":
        return this.line(depth, before, `${v}n`, after);
      case "symbol":
        return this.line(depth, before, symbol(v), after);
      case "undefined":
      case "boolean":
        return this.line(depth, before, String(v), after);
      case "function":
        throw new Wrong(`it gives a function, \`${v.name}\`, which cannot be compared`);
    }
    if (v === null) return this.line(depth, before, "null", after);
    const level = this.inside.indexOf(v);
    if (level >= 0) return this.line(depth, before, `<the value ${this.inside.length - level} level(s) up>`, after);
    if (this.inside.length >= MOST_DEPTH) throw new Wrong("it gives a value nested too deep to print");
    this.inside.push(v);
    this.object(v, depth, before, after);
    this.inside.pop();
  }

  object(v, depth, before, after) {
    if (types.isProxy(v)) throw new Wrong("it gives a Proxy, which can answer anything: use --then");
    const kind = kindOf(v);
    const name = kind && `${kind} `;
    if (types.isNativeError(v) || v instanceof Error) return this.error(v, depth, `${before}error `, after);
    if (Array.isArray(v)) {
      this.line(depth, before, kind === "Array" ? "" : name, "[");
      let holes = 0;
      for (let i = 0; i <= v.length; i++) {
        if (i < v.length && !has(v, i)) {
          holes++;
          continue;
        }
        if (holes) this.line(depth + 1, `<${holes} empty>,`);
        holes = 0;
        if (i < v.length) this.show(v[i], depth + 1, "", ",");
      }
      // Such as those of a match of a regular expression.
      const more = properties(v, ["length"]).filter((n) => typeof n === "symbol" || !isIndex(n, v.length));
      this.each(v, more, depth + 1);
      return this.line(depth, "]", after);
    }
    if (types.isMap(v)) {
      this.line(depth, before, name, "{");
      for (const [k, x] of Map.prototype.entries.call(v)) {
        this.show(k, depth + 1, "key ", ":");
        this.show(x, depth + 1, "", ",");
      }
      return this.close(v, depth, "}", after);
    }
    if (types.isSet(v)) {
      // In its order: a program can see it.
      this.line(depth, before, name, "{");
      for (const x of Set.prototype.values.call(v)) this.show(x, depth + 1, "", ",");
      return this.close(v, depth, "}", after);
    }
    if (types.isDate(v)) {
      const time = Date.prototype.getTime.call(v);
      return this.closed(v, depth, before + name + (Number.isNaN(time) ? "invalid" : new Date(time).toISOString()), after);
    }
    if (types.isRegExp(v)) {
      return this.closed(v, depth, `${before}${name}/${v.source}/${v.flags} at ${v.lastIndex}`, after, ["lastIndex"]);
    }
    if (types.isBoxedPrimitive(v)) {
      const plain = v.valueOf();
      if (typeof plain === "object") throw new Wrong(`it gives a \`${kind}\` that hides its value`);
      this.line(depth, before, name, "(an object) {");
      this.show(plain, depth + 1, "", ",");
      const skip = typeof plain === "string" ? ["length", ...Array(plain.length).keys()].map(String) : [];
      return this.close(v, depth, "}", after, skip);
    }
    if (types.isAnyArrayBuffer(v)) {
      return this.closed(v, depth, `${before}${name}<${Buffer.from(v).toString("hex")}>`, after);
    }
    if (types.isDataView(v) || types.isUint8Array(v)) {
      const hex = Buffer.from(v.buffer, v.byteOffset, v.byteLength).toString("hex");
      return this.typed(v, depth, `${before}${name}<${hex}>`, after);
    }
    if (types.isTypedArray(v)) {
      const all = Array.from(v, (n) => (typeof n === "bigint" ? `${n}n` : number(n)));
      return this.typed(v, depth, `${before}${name}[${all.join(", ")}]`, after);
    }
    if (types.isPromise(v)) throw new Wrong("it gives a promise inside another value: use --then or a function that awaits it");
    if (types.isArgumentsObject(v) || types.isExternal(v) || types.isModuleNamespaceObject(v)) {
      throw new Wrong("it gives an object of the runtime that cannot be compared: use --then");
    }
    if (typeof v[Symbol.iterator] === "function" && typeof v.next === "function") {
      return this.iterator(v, depth, before, after);
    }
    if (kind === "" || kind === "null-prototype") {
      // In the order of the object: a program can see it.
      this.line(depth, before, name, "{");
      this.each(v, Reflect.ownKeys(v), depth + 1, true);
      return this.line(depth, "}", after);
    }
    this.fields(v, kind, depth, before, after);
  }

  /** What a subclass of a known kind adds to it. */
  close(v, depth, end, after, skip = []) {
    this.each(v, properties(v, skip), depth + 1);
    this.line(depth, end, after);
  }

  closed(v, depth, shown, after, skip = []) {
    if (!properties(v, skip).length) return this.line(depth, shown, after);
    this.line(depth, shown, " {");
    this.close(v, depth, "}", after, skip);
  }

  typed(v, depth, shown, after) {
    // The keys of a typed array are its items.
    const more = properties(v).filter((n) => typeof n === "symbol" || !isIndex(n, v.length));
    if (!more.length) return this.line(depth, shown, after);
    this.line(depth, shown, " {");
    this.each(v, more, depth + 1);
    this.line(depth, "}", after);
  }

  each(v, names, depth, quoted = false) {
    for (const n of names) {
      const label = quoted || typeof n === "symbol" ? key(n) : n;
      // Hidden from Object.keys and JSON, where a class made in Rust has a getter.
      const hidden = quoted && !Object.prototype.propertyIsEnumerable.call(v, n) ? "hidden " : "";
      let x;
      try {
        x = v[n];
      } catch (e) {
        this.thrown(e, depth, `${hidden}${label} throws `, ",");
        continue;
      }
      this.show(x, depth, `${hidden}${label}${quoted ? ": " : " = "}`, ",");
    }
  }

  thrown(e, depth, before, after = "") {
    this.show(e, depth, before, after);
  }

  error(e, depth, before, after) {
    const kind = kindOf(e);
    const base = builtinOf(e);
    this.line(depth, before, kind, kind === base ? "" : ` (a ${base})`, ": ", JSON.stringify(String(e.message)), after);
    if (typeof e.message !== "string") this.show(e.message, depth + 1, "message = ", ",");
    const skip = ["stack", "message", "name"];
    if (e.name !== base) this.show(e.name, depth + 1, "name = ", ",");
    // What napi-rs puts in every error, and no code of the original has.
    if (e.code === "GenericFailure") skip.push("code");
    this.each(e, properties(e, skip), depth + 1);
  }

  iterator(v, depth, before, after) {
    // Every kind of iterator is one here: a generator cannot come out of Rust.
    this.line(depth, before, "iterator [");
    for (;;) {
      let step;
      try {
        step = v.next();
      } catch (e) {
        this.thrown(e, depth + 1, "throws ");
        break;
      }
      if (step === null || typeof step !== "object") throw new Wrong("it gives an iterator whose next() gives no object");
      if (step.done) {
        if (step.value !== undefined) this.show(step.value, depth + 1, "and at the end ", ",");
        break;
      }
      this.show(step.value, depth + 1, "", ",");
    }
    this.close(v, depth, "]", after);
  }

  fields(v, kind, depth, before, after) {
    const builtin = builtinOf(v);
    const runtime = builtin !== "Object";
    if (!this.partial) {
      if (runtime && builtin !== "URL") {
        throw new Wrong(`it gives a \`${kind}\`, which may hold more than its properties: add --then, or --attributes if they say it all`);
      }
      if (typeof v[Symbol.iterator] === "function" || typeof v[Symbol.asyncIterator] === "function") {
        throw new Wrong(`it gives a \`${kind}\`, which can be iterated: add --then (Array, .method), or --attributes if its properties say it all`);
      }
    }
    // The link and its parts say the same, and searchParams is one of them.
    const names = properties(v, builtin === "URL" ? ["searchParams"] : [], runtime);
    if (!names.length) {
      throw new Wrong(`it gives a \`${kind}\`, which has no public property to compare: turn it into something plain with --then (String, Array, JSON, .method)`);
    }
    this.line(depth, before, kind, " {");
    this.each(v, names, depth + 1);
    this.line(depth, "}", after);
  }
}

function isIndex(n, length) {
  return /^(0|[1-9]\d*)$/.test(n) && Number(n) < length;
}

function written(show, partial = false) {
  const printer = new Printer(partial);
  try {
    show(printer);
    return printer.out.join("\n");
  } catch (e) {
    if (e instanceof Wrong) throw e;
    throw new Wrong(`cannot show the value: ${e}`);
  }
}

const THEN = {
  String,
  Number,
  Array(v) {
    if (typeof v?.[Symbol.iterator] !== "function") throw new TypeError("it cannot be iterated");
    return Array.from(v);
  },
  JSON(v) {
    const shown = JSON.stringify(v);
    if (shown === undefined) throw new TypeError("it is nothing in JSON");
    return shown;
  },
};

function then(value, steps) {
  for (const step of steps) {
    if (!step.startsWith(".") && !has(THEN, step)) {
      throw new Wrong(`--then ${step}: neither a \`.method\` nor one of ${Object.keys(THEN).join(", ")}`);
    }
    try {
      value = step.startsWith(".") ? value[step.slice(1)]() : THEN[step](value);
    } catch (e) {
      throw new Wrong(`--then ${step} fails: ${e}`);
    }
    // What an object without a text of its own gives.
    if (typeof value === "string" && /^\[object [^\]]*\]$/.test(value)) {
      throw new Wrong(`--then ${step} gives "${value}", which says nothing of the value`);
    }
  }
  return value;
}

async function call(target, args, o) {
  const plain = args.every((x) => x === null || typeof x !== "object");
  const given = () => (plain ? "" : written((p) => p.show(args)));
  const before = given();
  let shown;
  let promise = false;
  let value;
  let failed = false;
  try {
    value = target.call(...args);
    promise = types.isPromise(value) || (value !== null && typeof value === "object" && typeof value.then === "function");
    if (promise) value = await value;
  } catch (e) {
    failed = true;
    value = e;
  }
  if (target.old?.(failed, value)) throw new Wrong(`\`${target.name}\` is a class: add --new to make an object of it`);
  if (failed) {
    shown = written((p) => p.show(value, 0, promise ? "a promise that throws " : "throws "));
  } else {
    value = then(value, o.then);
    shown = written((p) => p.show(value, 0, promise ? "a promise that returns " : "returns "), o.attributes);
  }
  const after = given();
  return after === before ? shown : `${shown}\nand changed its arguments to ${after}`;
}

/** Where a package is installed for this project. */
function installed(name) {
  const found = [];
  if (/^[./]/.test(name) || path.isAbsolute(name)) return found;
  for (const start of [process.cwd(), path.dirname(fileURLToPath(import.meta.url))]) {
    for (let folder = start; ; folder = path.dirname(folder)) {
      const place = path.join(folder, "node_modules", name);
      if (fs.existsSync(place)) found.push(fs.realpathSync(place));
      if (folder === path.dirname(folder)) break;
    }
  }
  if (found.length && fs.existsSync(name)) {
    throw new Wrong(`\`${name}\` is an installed package and also a file or a folder here: write ./${name} for the second`);
  }
  return found;
}

/** The files and folders of a package, a file or a folder. */
function placesOf(what) {
  const places = installed(what);
  if (!places.length && fs.existsSync(what)) places.push(fs.realpathSync(what));
  if (!places.length) {
    throw new Wrong(`--without ${what}: there is no such package, file or folder here, so nothing can be kept out`);
  }
  return places;
}

/** Stop as soon as one of these is imported or read, or a program or a worker starts, which could
    run it. */
function keepOut(what, module) {
  if (!what.length) return;
  if (!nodeModule.registerHooks) {
    throw new Wrong(`--without needs Node.js 22.15 or later, and this is ${process.version}`);
  }
  const places = what.flatMap(placesOf);
  // Another copy of the package, such as the one that the port has among its own.
  const copies = what.filter((w) => installed(w).length).map((w) => path.join(path.sep, "node_modules", w));
  const { realpathSync } = fs;
  const real = realpathSync.native;
  const kept = (file) => {
    if (file instanceof URL || (typeof file === "string" && file.startsWith("file:"))) {
      try {
        file = fileURLToPath(file);
      } catch {
        return false;
      }
    }
    if (Buffer.isBuffer(file)) file = file.toString();
    if (typeof file !== "string") return false;
    try {
      file = real(file);
    } catch {
      file = path.resolve(file);
    }
    return places.some((p) => file === p || file.startsWith(p + path.sep))
      || copies.some((c) => file.endsWith(c) || file.includes(c + path.sep));
  };
  if (kept(module)) {
    throw new Wrong(`--without: \`${module}\` is in what has to be kept out, so the port cannot be told apart`);
  }
  nodeModule.registerHooks({
    resolve(specifier, context, next) {
      const found = next(specifier, context);
      // The url of what comes with Node.js is not a path.
      if (/^(file:|[/\\]|[A-Za-z]:[/\\])/.test(found.url) && kept(found.url)) stop(`\`${specifier}\` was imported: this side runs the original`);
      return found;
    },
  });
  const watch = (holder, names) => {
    for (const n of names) {
      const real = holder[n];
      if (typeof real !== "function") continue;
      const look = (args) => {
        if (args.slice(0, 2).some(kept)) stop(`\`${args[0]}\` was read: this side runs the original`);
      };
      // The rest of the function stays as it was: some libraries extend these.
      holder[n] = new Proxy(real, {
        apply(target, self, args) {
          look(args);
          return Reflect.apply(target, self, args);
        },
        construct(target, args, made) {
          look(args);
          return Reflect.construct(target, args, made);
        },
      });
    }
  };
  const reads = ["open", "readFile", "copyFile", "cp", "link", "symlink", "rename"];
  watch(fs, [...reads, ...reads.map((n) => `${n}Sync`), "createReadStream", "ReadStream", "openAsBlob"]);
  watch(fs.promises, reads);
  const started = (n) => function () {
    stop(`a program or a worker was started (${n}): it could run the original`);
  };
  for (const n of ["spawn", "exec", "execFile", "fork", "spawnSync", "execSync", "execFileSync"]) {
    childProcess[n] = started(n);
  }
  childProcess.ChildProcess.prototype.spawn = started("spawn");
  workerThreads.Worker = started("Worker");
  nodeModule.syncBuiltinESMExports();
}

async function load(module) {
  if (/\.(so|dylib|dll|node)$/.test(module)) {
    const made = { exports: {} };
    process.dlopen(made, path.resolve(module));
    return { default: made.exports };
  }
  // Also a part of a package (`slug/lib`), or the project by its own name.
  const bare = !/^[./]/.test(module) && !path.isAbsolute(module);
  if (installed(module).length || nodeModule.isBuiltin(module) || (bare && !fs.existsSync(module))) {
    try {
      return await import(module);
    } catch (e) {
      if (e.code !== "ERR_PACKAGE_PATH_NOT_EXPORTED") throw e;
      // Only for `require`.
      return import(pathToFileURL(nodeModule.createRequire(import.meta.url).resolve(module)).href);
    }
  }
  let file = path.resolve(module);
  if (fs.statSync(file, { throwIfNoEntry: false })?.isDirectory()) file = entryOf(file);
  return import(pathToFileURL(file).href);
}

/** What `import` takes of the `exports` of a package.json. */
function imported(exports) {
  if (exports === null || typeof exports !== "object") return exports;
  for (const [when, what] of Object.entries(exports)) {
    if (["node-addons", "node", "import", "module-sync", "default"].includes(when)) {
      const found = imported(what);
      if (typeof found === "string") return found;
    }
  }
}

/** The entry point of a folder, which its package.json or index.js gives. */
function entryOf(folder) {
  const about = path.join(folder, "package.json");
  if (fs.existsSync(about)) {
    const { name, exports } = JSON.parse(fs.readFileSync(about, "utf8"));
    const main = imported(exports?.["."] ?? exports);
    if (typeof main === "string") return path.join(folder, main);
    // Only for `require`: a package finds itself by its name.
    if (name && exports) return nodeModule.createRequire(about).resolve(name);
  }
  return nodeModule.createRequire(import.meta.url).resolve(folder);
}

async function find(module, name, make) {
  let all;
  try {
    all = await load(module);
  } catch (e) {
    throw new Wrong(`cannot import \`${module}\`: ${e}`);
  }
  // What a CommonJS module exports is its default here, and TypeScript puts another one inside.
  let main = all.default;
  const inner = main?.__esModule && main.default !== undefined;
  const steps = name.split(".");
  let holder;
  let last;
  if (name === "." || name === "default") {
    holder = undefined;
    main = inner ? main.default : main;
  } else {
    // With its own `this`, which the names that Node.js finds in a CommonJS module lose.
    if (inner && steps[0] === "default") main = main.default;
    if (steps[0] === "default") steps.shift(), (holder = main);
    else holder = has(all, steps[0]) && main?.[steps[0]] !== all[steps[0]] ? all : main;
    last = steps.pop();
    for (const step of steps) holder = holder?.[step];
  }
  const found = last === undefined ? main : holder?.[last];
  if (typeof found !== "function") throw new Wrong(`\`${name}\` of \`${module}\` is not a function, or is not there`);
  if (make) return { call: (...args) => Reflect.construct(found, args) };
  // Called as a function it only throws, whatever the input.
  if (/^class\b/.test(Function.prototype.toString.call(found))) {
    throw new Wrong(`\`${name}\` of \`${module}\` is a class: add --new to make an object of it`);
  }
  // One written before `class`, or compiled to that: the same whatever the input.
  const methods = Reflect.ownKeys(found.prototype ?? {}).length > 1;
  const old = (failed, value) => (failed ? /^Cannot call a class as a function/.test(value?.message) : methods && value === undefined);
  return { old, name, call: (...args) => (holder === all ? found(...args) : found.apply(holder, args)) };
}

function calls(o) {
  const list = (from, what) => {
    let given;
    try {
      given = JSON.parse(from);
    } catch (e) {
      throw new what(`not JSON: ${e.message}`);
    }
    return given;
  };
  const more = list(o.args, Wrong);
  if (!Array.isArray(more)) throw new Wrong("--args is a JSON list");
  if (o["no-input"]) return [more];
  const data = fs.readFileSync(0);
  if (o.bytes) return [[data, ...more]];
  // The conversion replaces what is not UTF-8, on both sides.
  const text = data.toString("utf8");
  if (o.json) {
    let given = list(text, NotACall);
    if (Array.isArray(given)) given = { args: given };
    if (given === null || typeof given !== "object" || Object.keys(given).join() !== "args" || !Array.isArray(given.args)) {
      throw new NotACall('the input is neither a list nor {"args": []}');
    }
    return [[...given.args, ...more]];
  }
  if (o.lines) {
    const lines = text.split("\n");
    if (lines.at(-1) === "") lines.pop();
    return lines.map((line) => [line, ...JSON.parse(o.args)]);
  }
  return [[text, ...more]];
}

function options() {
  const flag = { type: "boolean", default: false };
  const many = { type: "string", multiple: true, default: [] };
  try {
    const { values, positionals } = parseArgs({
      allowPositionals: true,
      options: {
        bytes: flag, lines: flag, json: flag, "no-input": flag, new: flag, attributes: flag, help: flag,
        args: { type: "string", default: "[]" }, then: many, without: many,
      },
    });
    if (values.help) {
      write(1, `${HELP}\n`);
      finished = true;
      exit.call(process, 0);
    }
    if (positionals.length !== 2) throw new Error("it takes a module and a function");
    if (["bytes", "lines", "json", "no-input"].filter((n) => values[n]).length > 1) {
      throw new Error("--bytes, --lines, --json and --no-input exclude each other");
    }
    return { ...values, module: positionals[0], function: positionals[1] };
  } catch (e) {
    throw new Wrong(`${e.message}\n${HELP}`);
  }
}

// A promise that never settles ends the program without an error, and process.exit without an answer.
let finished = false;
process.on("exit", () => {
  if (!finished) stop("the program ended before the function gave an answer");
});
try {
  const o = options();
  const all = calls(o);
  keepOut(o.without, o.module);
  const target = await find(o.module, o.function, o.new);
  for (const args of all) write(1, `${await call(target, args, o)}\n`);
  finished = true;
} catch (e) {
  if (!(e instanceof NotACall)) stop(e instanceof Wrong ? e.message : `it failed: ${e?.stack ?? e}`);
  write(2, `riir_call.mjs: ${e.message}\n`);
  finished = true;
  process.exitCode = 2;
}

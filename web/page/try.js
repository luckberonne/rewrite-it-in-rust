// "Try it on a repository": downloads it, runs the scan here and shows what it says. Names of files
// and modules come from other people's repositories, so everything goes in as text, never as HTML.
import { download, need, ONE_BYTE, readyList, Refused, repoOf } from "./github.js";
import { reason } from "./reasons.js";
import { folder, run } from "./wasi.js";
import { BadZip, unzip } from "./zip.js";

const section = document.getElementById("try");
const form = section.querySelector("form");
const input = form.elements.repo;
const pick = form.querySelector(".try-folder:not(.try-zip)");
const zipRow = form.querySelector(".try-zip");
const status = section.querySelector(".try-status");
const result = section.querySelector(".try-result");
const spoken = section.querySelector(".try-say");
const words = JSON.parse(section.dataset.words);
const lang = document.documentElement.lang;
const HOME = "https://github.com/luckberonne/rewrite-it-in-rust";
/** The colours of the card. */
const tone = (score) => (score >= 70 ? "green" : score >= 40 ? "yellow" : "red");

const say = (key, values = {}) =>
  words[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? ""));
const number = (n) => n.toLocaleString(lang, { useGrouping: "always" });

const el = (tag, attributes = {}, ...children) => {
  const node = document.createElement(tag);
  for (const [name, value] of Object.entries(attributes)) node.setAttribute(name, value);
  node.append(...children);
  return node;
};

let program;
const load = () => {
  // A failed download is not kept: the next try asks again.
  program ??= fetch(`${section.dataset.assets}riir-web.wasm`)
    .then((answer) => {
      if (!answer.ok) throw new Error(`riir-web.wasm: ${answer.status}`);
      return answer.arrayBuffer();
    })
    .then((bytes) => WebAssembly.compile(bytes))
    .catch((e) => {
      program = undefined;
      throw e;
    });
  return program;
};

/** Old browsers cannot inflate: they are not offered a ZIP. */
const canUnzip = (() => {
  try {
    new DecompressionStream("deflate-raw");
    return true;
  } catch {
    return false;
  }
})();

/** The key of the message about the order: nothing is promised when an import was not followed. */
const when = (unit) => (unit.wave > 0 ? "later" : unit.certain ? "leaf" : "unit");

/**
 * What a screen reader says: that a scan started, and how it ended. Not the progress.
 * The region is emptied first and filled a moment later, so the same message is said again, and it
 * is not lost to the move of the focus.
 */
let speaking;
const announce = (text) => {
  clearTimeout(speaking);
  spoken.textContent = "";
  speaking = setTimeout(() => (spoken.textContent = text), 100);
};

const show = (...nodes) => {
  status.replaceChildren(...nodes);
  status.hidden = nodes.length === 0;
};

const button = (label, action, kind = "ghost") => {
  const node = el("button", { type: "button", class: `btn ${kind}` }, label);
  node.addEventListener("click", () => action(node));
  return node;
};

const copier = (label, text, kind) =>
  button(
    label,
    async (node) => {
      await navigator.clipboard.writeText(text());
      node.textContent = say("copied");
      setTimeout(() => (node.textContent = label), 1500);
    },
    kind,
  );

const terminal = (command) => {
  const copy = copier(say("copy"), () => command);
  copy.className = "copy";
  return el("div", { class: "install-line" }, el("code", {}, command), copy);
};

const clone = (repo) => `git clone --depth 1 https://github.com/${repo}`;

/** Shields.io takes the colours without `#`; these are the ones of the card. */
const BADGE = { green: "2ea043", yellow: "d29922", red: "cf222e" };
/** Past this, reading a folder keeps a browser busy for too long. */
const MOST_FILES = 20_000;
const MOST_BYTES = 200_000_000;
const AT_ONCE = 40;

const save = (blob, name) => {
  const url = URL.createObjectURL(blob);
  el("a", { href: url, download: name }).click();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
};

/** The card as PNG: phones and social networks do not take SVG. */
async function png(svg) {
  const image = new Image();
  image.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
  await image.decode();
  const canvas = el("canvas");
  canvas.width = image.naturalWidth * 2;
  canvas.height = image.naturalHeight * 2;
  canvas.getContext("2d").drawImage(image, 0, 0, canvas.width, canvas.height);
  return new Promise((done) => canvas.toBlob(done, "image/png"));
}

const linkTo = (repo) => {
  const url = new URL(location.href);
  url.search = `?repo=${repo}`;
  url.hash = "try";
  return url.href;
};

const canShare = () => {
  const file = new File([ONE_BYTE], "card.png", { type: "image/png" });
  return Boolean(navigator.canShare?.({ files: [file] }));
};

/** What to do with the result. One from a folder has no link: nobody else can see that code. */
function actions({ repo, name }, { report, card }) {
  const { score } = report.verdict;
  const file = `${name}-crab-score.png`;
  // Drawn now: a browser only shares right after the click.
  const drawn = png(card);
  drawn.catch(() => {});
  const row = el(
    "div",
    { class: "try-actions" },
    button(say("card"), async () => save(await drawn, file), "primary"),
  );
  if (canShare()) {
    row.append(
      button(say("share"), async () => {
        const text = say("share_text", { repo: repo ?? name, score });
        const files = [new File([await drawn], file, { type: "image/png" })];
        // Closing the menu is not an error.
        await navigator
          .share({ files, text: repo ? `${text} ${linkTo(repo)}` : text })
          .catch(() => {});
      }),
    );
  }
  if (repo) {
    const image = `https://img.shields.io/badge/crab_score-${score}%2F100-${BADGE[tone(score)]}`;
    row.append(
      copier(say("link"), () => linkTo(repo)),
      copier(say("badge"), () => `[![Crab score](${image})](${linkTo(repo)})`),
    );
  }
  return row;
}

/** The share of each language, biggest first, in one bar. */
function languages({ languages: all }) {
  const total = all.reduce((sum, l) => sum + l.code, 0);
  const shown = all.filter((l) => l.code / total >= 0.02).slice(0, 5);
  const rest = total - shown.reduce((sum, l) => sum + l.code, 0);
  const parts = shown.map((l) => [l.language, l.code]);
  if (rest > 0) parts.push([say("others"), rest]);
  const percent = (n) =>
    (n / total).toLocaleString(lang, { style: "percent", maximumFractionDigits: 1 });
  return [
    el("h4", {}, say("languages")),
    el(
      "div",
      { class: "try-bar", "aria-hidden": "true" },
      ...parts.map(([, code]) => el("i", { style: `flex-grow: ${code}` })),
    ),
    el(
      "ul",
      { class: "try-legend" },
      ...parts.map(([name, code]) => el("li", {}, name, el("small", {}, ` ${percent(code)}`))),
    ),
  ];
}

/** What replaces each library that the program needs to run. */
function crates({ dependencies }) {
  const needed = dependencies.filter((d) => d.declared && !d.dev);
  if (!needed.length) return [];
  // Those with an answer first.
  needed.sort((a, b) => b.mapped - a.mapped);
  const rows = needed.slice(0, 8).map((d) => {
    const answer = !d.mapped ? say("unknown") : d.crates.join(", ") || say("none");
    return el(
      "li",
      {},
      el("code", {}, d.name),
      el("span", d.crates.length ? {} : { class: "try-none" }, `→ ${answer}`),
    );
  });
  const more = needed.length - rows.length;
  return [
    el("h4", {}, say("crates")),
    el("ul", { class: "try-crates" }, ...rows),
    ...(more > 0 ? [el("p", { class: "try-facts" }, say("more", { count: number(more) }))] : []),
  ];
}

function render(source, data) {
  const { report, first, card, plan } = data;
  const { verdict } = report;
  const facts = say("lines", {
    code: number(report.total_code),
    tests: number(report.test_code),
    files: number(report.files),
  });
  const at = source.sha ? ` · ${say("at", { sha: source.sha.slice(0, 7) })}` : "";
  const why = (text, kind) => {
    const said = reason(text, lang);
    return el("li", { class: kind, lang: said.lang }, said.text);
  };
  const reasons = [
    ...verdict.pros.map((text) => why(text, "try-pro")),
    ...verdict.cons.map((text) => why(text, "try-con")),
  ];
  const left = el(
    "div",
    { style: `--tone: var(--${tone(verdict.score)})` },
    el("h3", { tabindex: "-1" }, source.repo ?? source.name),
    el("p", { class: "try-score" }, String(verdict.score), el("small", {}, " / 100")),
    el("p", { class: "try-title", lang: "en" }, verdict.title),
    el("p", {}, say(verdict.tier)),
    el("p", { class: "try-facts" }, `${facts}${at}`),
  );
  // The biggest first, as in the terminal.
  const aside = report.folders_left_out.filter((f) => f.code > 0).sort((a, b) => b.code - a.code);
  if (aside.length) {
    const names = aside.slice(0, 3).map((f) => `${f.dir}/`);
    const where = names.join(", ") + (aside.length > names.length ? "…" : "");
    const count = number(aside.reduce((sum, f) => sum + f.code, 0));
    left.append(el("p", { class: "try-facts" }, say("aside", { count, where })));
  }
  if (reasons.length) left.append(el("h4", {}, say("why")), el("ul", {}, ...reasons));

  const picture = el("img", {
    class: "try-card",
    width: 800,
    height: 420,
    alt: say("alt", { repo: source.repo ?? source.name, score: verdict.score }),
    src: `data:image/svg+xml;charset=utf-8,${encodeURIComponent(card)}`,
  });
  const right = el("div", {}, picture, actions(source, data));
  if (report.total_code > 0) left.append(...languages(report));
  if (first.length) {
    const steps = first.map((unit) =>
      el(
        "li",
        {},
        unit.id,
        el("small", {}, say(when(unit), { lines: number(unit.code) })),
      ),
    );
    right.append(el("h4", {}, say("first")), el("ol", { class: "try-first" }, ...steps));
    right.append(...crates(report));
  }
  // An example may be some days behind, and says so.
  if (source.date) {
    const date = new Date(source.date).toLocaleDateString(lang, { dateStyle: "long" });
    left.append(el("p", { class: "try-facts" }, say("ready_note", { date })));
  }
  // GitHub leaves some files out of its ZIP, which a clone has.
  if (source.zip && source.sha) left.append(el("p", { class: "try-facts" }, say("zip_note")));
  result.replaceChildren(left, right);
  if (first.length) {
    const text = new Blob([plan], { type: "text/markdown" });
    result.append(
      el(
        "div",
        { class: "try-plan" },
        el("h4", {}, say("plan")),
        el("p", {}, say("plan_intro")),
        el(
          "div",
          { class: "try-actions" },
          button(say("plan_save"), () => save(text, "RIIR_PLAN.md"), "primary"),
        ),
        el(
          "details",
          {},
          el("summary", {}, say("plan_open")),
          el("pre", { lang: "en", tabindex: "0" }, plan),
        ),
      ),
    );
  }
  result.append(
    el(
      "p",
      { class: "try-star" },
      el("a", { href: HOME, rel: "noopener" }, `⭐ ${say("star")}`),
    ),
  );
  result.hidden = false;
  left.querySelector("h3").focus({ preventScroll: true });
  announce(say("alt", { repo: source.repo ?? source.name, score: verdict.score }));
}

const submit = form.querySelector('[type="submit"]');
const controls = form.querySelectorAll("button");
/**
 * While a scan runs, the buttons are not `disabled`: that would take the focus from the one that
 * started it. They say so with `aria-disabled`, and nothing starts another one.
 */
let busy = false;
const setBusy = (value) => {
  busy = value;
  for (const control of controls) {
    if (value) control.setAttribute("aria-disabled", "true");
    else control.removeAttribute("aria-disabled");
  }
};

/** What to do when GitHub's API is not enough: its ZIP asks nothing of it. */
function zipInstead(repo, name) {
  const href = `https://github.com/${repo}/archive/HEAD.zip`;
  return [
    el("p", {}, say("zip_instead")),
    el(
      "div",
      { class: "try-actions" },
      el("a", { class: "btn primary", href, rel: "noopener" }, say("zip_get")),
      button(say("zip_open"), () => pickZip(name)),
    ),
  ];
}

/** Runs the scan over what `read` gives, and says how it goes. `source` is a repository or a folder. */
async function scan(source, read) {
  result.hidden = true;
  setBusy(true);
  // The button that opens a ZIP after a failure is about to go.
  if (status.contains(document.activeElement)) submit.focus();
  const message = el("p");
  const bar = el("progress", { max: 1, "aria-label": submit.textContent });
  show(message, bar);
  const { name, repo, label = name } = source;
  announce(say("started", { repo: repo ?? label }));
  try {
    // `read` may only now know what the folder is called, and at which commit it is.
    const [module, { files, ...found }] = await Promise.all([load(), read(message, bar)]);
    source = { ...source, ...found };
    message.textContent = say("scanning");
    bar.removeAttribute("value");
    // Let the browser draw that before the scan keeps it busy.
    await new Promise((done) => setTimeout(done, 30));
    const { code, stdout, stderr } = run(module, source.name, folder(files), [`/${source.name}`]);
    if (code !== 0) throw new Error(stderr.trim() || `exit ${code}`);
    render(source, JSON.parse(stdout));
    show();
    history.replaceState(null, "", repo ? linkTo(repo) : location.pathname);
  } catch (e) {
    let kind = e instanceof Refused || e instanceof BadZip ? e.kind : "failed";
    const time = e.until && new Date(e.until).toLocaleTimeString(lang, { timeStyle: "short" });
    if (time) kind = "limit_until";
    const why = say(kind, { repo: repo ?? name, error: e.message, time });
    const nodes = [el("p", {}, why)];
    // A ZIP that cannot be read says nothing about a folder to scan.
    if (kind !== "missing" && kind !== "zip") {
      nodes.push(terminal(`${repo ? `${clone(repo)} && ` : ""}npx cargo-riir scan ${name ?? "."}`));
    }
    // After the command: the messages above end by announcing it.
    if (repo && canUnzip && ["limit", "limit_until", "big"].includes(kind)) {
      nodes.push(...zipInstead(repo, name));
    }
    show(...nodes);
    announce(why);
  } finally {
    setBusy(false);
  }
}

/** `ready` takes the list that the site has of an example. What is typed is asked to GitHub. */
function scanRepo(text, ready = false) {
  if (busy) return;
  const repo = repoOf(text);
  if (!repo) {
    result.hidden = true;
    show(el("p", {}, say("bad")));
    announce(say("bad"));
    return;
  }
  input.value = `https://github.com/${repo}`;
  scan({ repo, name: repo.split("/")[1] }, async (message, bar) => {
    message.textContent = say("listing");
    const list =
      ready && examples.has(repo) ? await readyList(section.dataset.assets, repo) : undefined;
    const progress = (done, total) => {
      message.textContent = say("loading", { done: number(done), total: number(total) });
      bar.max = total;
      bar.value = done;
    };
    return { ...(await download(repo, progress, list)), date: list?.date };
  });
}

/** Reads the files of this computer that the scan needs, given as `{path, size, read}`. */
async function readLocal(all, tooBig, message) {
  // The scan leaves `node_modules` out too, and it can have more files than all the rest.
  const wanted = all.filter((f) => need(f.path) !== "none" && !/(^|\/)node_modules\//.test(f.path));
  const bytes = wanted.reduce((sum, f) => sum + (need(f.path) === "bytes" ? f.size : 0), 0);
  if (wanted.length > MOST_FILES || bytes > MOST_BYTES) throw new Refused(tooBig);
  message.textContent = say("reading", { total: number(wanted.length) });
  // Some at a time: a ZIP starts a stream for each file.
  const files = [];
  for (let i = 0; i < wanted.length; i += AT_ONCE) {
    const some = wanted.slice(i, i + AT_ONCE).map(async (f) => [
      f.path,
      need(f.path) === "name" ? ONE_BYTE : await f.read(),
    ]);
    files.push(...(await Promise.all(some)));
  }
  files.sort(([a], [b]) => (a < b ? -1 : 1));
  return files;
}

/** The files of a folder of this computer. The first part of each path is the folder itself. */
function scanFolder(chosen) {
  if (busy) return;
  const name = chosen[0].webkitRelativePath.split("/")[0];
  input.value = "";
  scan({ name }, async (message) => {
    const all = Array.from(chosen, (file) => ({
      path: file.webkitRelativePath.slice(name.length + 1),
      size: file.size,
      read: async () => new Uint8Array(await file.arrayBuffer()),
    }));
    return { files: await readLocal(all, "big_folder", message) };
  });
}

/** A ZIP of this computer. `expected` is the repository that was asked for before, if any. */
function scanZip(file, expected) {
  if (busy) return;
  input.value = "";
  scan({ name: expected, label: expected ?? file.name }, async (message) => {
    const { name, sha, files } = await unzip(file, file.name, expected);
    return { name, sha, zip: true, files: await readLocal(files, "big_zip", message) };
  });
}

form.addEventListener("submit", (event) => {
  event.preventDefault();
  scanRepo(input.value);
});
const examples = new Set();
for (const example of form.querySelectorAll("[data-repo]")) {
  examples.add(example.dataset.repo);
  example.addEventListener("click", () => scanRepo(example.dataset.repo, true));
}

const zipChooser = zipRow.querySelector("input");
let expected;
const pickZip = (name) => {
  if (busy) return;
  expected = name;
  zipChooser.click();
};
zipRow.hidden = !canUnzip;
zipRow.querySelector("button").addEventListener("click", () => pickZip());
zipChooser.addEventListener("change", () => {
  if (zipChooser.files.length) scanZip(zipChooser.files[0], expected);
  // The same file again must count as a change.
  zipChooser.value = "";
});

// Phones have no folders to choose.
const chooser = pick.querySelector("input");
pick.hidden = !("webkitdirectory" in chooser) || matchMedia("(pointer: coarse)").matches;
pick.querySelector("button").addEventListener("click", () => {
  if (!busy) chooser.click();
});
chooser.addEventListener("change", () => {
  if (chooser.files.length) scanFolder(chooser.files);
});

// A shared link shows its result right away.
const shared = new URLSearchParams(location.search).get("repo");
if (shared) scanRepo(shared, true);

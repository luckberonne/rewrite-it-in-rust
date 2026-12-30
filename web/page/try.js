// "Try it on a repository": downloads it, runs the scan here and shows what it says. Names of files
// and modules come from other people's repositories, so everything goes in as text, never as HTML.
import { download, Refused, repoOf } from "./github.js";
import { folder, run } from "./wasi.js";

const section = document.getElementById("try");
const form = section.querySelector("form");
const input = form.elements.repo;
const status = section.querySelector(".try-status");
const result = section.querySelector(".try-result");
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

/** The key of the message about the order: nothing is promised when an import was not followed. */
const when = (unit) => (unit.wave > 0 ? "later" : unit.certain ? "leaf" : "unit");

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

/** The card as PNG: phones and social networks do not take SVG. */
async function saveCard(svg, name) {
  const image = new Image();
  image.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
  await image.decode();
  const canvas = el("canvas");
  canvas.width = image.naturalWidth * 2;
  canvas.height = image.naturalHeight * 2;
  canvas.getContext("2d").drawImage(image, 0, 0, canvas.width, canvas.height);
  const png = await new Promise((done) => canvas.toBlob(done, "image/png"));
  const url = URL.createObjectURL(png);
  el("a", { href: url, download: `${name}-crab-score.png` }).click();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
}

const linkTo = (repo) => {
  const url = new URL(location.href);
  url.search = `?repo=${repo}`;
  url.hash = "try";
  return url.href;
};

function render(repo, sha, { report, first, card }) {
  const { verdict } = report;
  const name = repo.split("/")[1];
  const facts = say("lines", {
    code: number(report.total_code),
    tests: number(report.test_code),
    files: number(report.files),
  });
  const reasons = [
    ...verdict.pros.map((text) => el("li", { class: "try-pro" }, text)),
    ...verdict.cons.map((text) => el("li", { class: "try-con" }, text)),
  ];
  const left = el(
    "div",
    { style: `--tone: var(--${tone(verdict.score)})` },
    el("h3", { tabindex: "-1" }, repo),
    el("p", { class: "try-score" }, String(verdict.score), el("small", {}, " / 100")),
    el("p", { class: "try-title", lang: "en" }, verdict.title),
    el("p", {}, say(verdict.tier)),
    el("p", { class: "try-facts" }, `${facts} · ${say("at", { sha: sha.slice(0, 7) })}`),
  );
  if (reasons.length) {
    left.append(el("h4", {}, say("why")), el("ul", { lang: "en" }, ...reasons));
    if (words.english) left.append(el("p", { class: "footnote" }, words.english));
  }

  const picture = el("img", {
    class: "try-card",
    width: 800,
    height: 420,
    alt: say("alt", { repo, score: verdict.score }),
    src: `data:image/svg+xml;charset=utf-8,${encodeURIComponent(card)}`,
  });
  const right = el(
    "div",
    {},
    picture,
    el(
      "div",
      { class: "try-actions" },
      button(say("card"), () => saveCard(card, name), "primary"),
      copier(say("link"), () => linkTo(repo)),
    ),
  );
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
    right.append(
      el("h4", {}, say("next")),
      terminal(`${clone(repo)} && npx cargo-riir plan ${name} -o RIIR_PLAN.md`),
    );
  }
  right.append(
    el(
      "p",
      { class: "try-facts", style: "margin-top: 18px" },
      el("a", { href: HOME, rel: "noopener" }, `⭐ ${say("star")}`),
    ),
  );
  result.replaceChildren(left, right);
  result.hidden = false;
  left.querySelector("h3").focus({ preventScroll: true });
}

const submit = form.querySelector('[type="submit"]');
const controls = form.querySelectorAll("button");

async function scan(text) {
  const repo = repoOf(text);
  result.hidden = true;
  if (!repo) {
    show(el("p", {}, say("bad")));
    return;
  }
  input.value = `https://github.com/${repo}`;
  for (const control of controls) control.disabled = true;
  const message = el("p", {}, say("listing"));
  const bar = el("progress", { max: 1, "aria-label": submit.textContent });
  // The count would be read aloud for each file.
  status.setAttribute("aria-live", "off");
  show(message, bar);
  try {
    const [module, { sha, files }] = await Promise.all([
      load(),
      download(repo, (done, total) => {
        message.textContent = say("loading", { done: number(done), total: number(total) });
        bar.max = total;
        bar.value = done;
      }),
    ]);
    message.textContent = say("scanning");
    // Let the browser draw that before the scan keeps it busy.
    await new Promise((done) => setTimeout(done, 30));
    const name = repo.split("/")[1];
    const { code, stdout, stderr } = run(module, name, folder(files), [`/${name}`]);
    if (code !== 0) throw new Error(stderr.trim() || `exit ${code}`);
    render(repo, sha, JSON.parse(stdout));
    show();
    history.replaceState(null, "", linkTo(repo));
  } catch (e) {
    const kind = e instanceof Refused ? e.kind : "failed";
    status.setAttribute("aria-live", "polite");
    const nodes = [el("p", {}, say(kind, { repo, error: e.message }))];
    if (kind !== "missing") {
      const name = repo.split("/")[1];
      nodes.push(terminal(`${clone(repo)} && npx cargo-riir scan ${name}`));
    }
    show(...nodes);
  } finally {
    for (const control of controls) control.disabled = false;
  }
}

form.addEventListener("submit", (event) => {
  event.preventDefault();
  scan(input.value);
});
for (const example of form.querySelectorAll("[data-repo]")) {
  example.addEventListener("click", () => scan(example.dataset.repo));
}

// A shared link shows its result right away.
const shared = new URLSearchParams(location.search).get("repo");
if (shared) scan(shared);

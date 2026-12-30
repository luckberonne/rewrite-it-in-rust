//! The assets the generated site ships next to its HTML.
//!
//! They live here as Rust strings so the repository keeps a single source
//! language; the generator writes them out as `assets/style.css` and
//! `assets/app.js` for the browser.

pub const STYLE: &str = r#"/* rewrite-it-in-rust — one stylesheet, no framework, no webfonts. */

:root {
  --bg: #0b0d12;
  --panel: #11141b;
  --panel-2: #0a0c11;
  --line: #232937;
  --line-soft: #1a1f2a;
  --fg: #e9ecf1;
  --fg-2: #c9cfda;
  --muted: #8b94a7;
  --muted-2: #788296;
  --orange: #f74c00;
  --orange-2: #ff7a33;
  --orange-soft: rgba(247, 76, 0, 0.14);
  --green: #3fb950;
  --red: #f85149;
  --yellow: #d29922;
  --cyan: #39c5cf;
  --rust: #dea584;
  --mono: ui-monospace, "SFMono-Regular", "SF Mono", Menlo, Consolas, "Liberation Mono", monospace;
  --sans: "Inter", ui-sans-serif, system-ui, -apple-system, "Segoe UI", Roboto, "Helvetica Neue", Arial, "Noto Sans", sans-serif;
  --radius: 16px;
  --shadow: 0 26px 60px -24px rgba(0, 0, 0, 0.8);
}

*,
*::before,
*::after {
  box-sizing: border-box;
}

html {
  scroll-behavior: smooth;
  scroll-padding-top: 88px;
}

@media (prefers-reduced-motion: reduce) {
  html {
    scroll-behavior: auto;
  }
  *,
  *::before,
  *::after {
    animation-duration: 0.01ms !important;
    animation-iteration-count: 1 !important;
    transition-duration: 0.01ms !important;
  }
}

body {
  margin: 0;
  background:
    radial-gradient(1100px 620px at 88% -12%, rgba(247, 76, 0, 0.18), transparent 62%),
    radial-gradient(900px 520px at -10% 2%, rgba(57, 197, 207, 0.07), transparent 58%),
    var(--bg);
  color: var(--fg);
  font-family: var(--sans);
  font-size: 17px;
  line-height: 1.65;
  -webkit-font-smoothing: antialiased;
  text-rendering: optimizeLegibility;
  overflow-x: hidden;
}

body::before {
  content: "";
  position: fixed;
  inset: 0;
  z-index: -1;
  pointer-events: none;
  background-image:
    linear-gradient(rgba(255, 255, 255, 0.035) 1px, transparent 1px),
    linear-gradient(90deg, rgba(255, 255, 255, 0.035) 1px, transparent 1px);
  background-size: 64px 64px;
  -webkit-mask-image: radial-gradient(ellipse 85% 60% at 50% 0%, #000 25%, transparent 78%);
  mask-image: radial-gradient(ellipse 85% 60% at 50% 0%, #000 25%, transparent 78%);
}

::selection {
  background: rgba(247, 76, 0, 0.35);
  color: #fff;
}

a {
  color: var(--orange-2);
  text-decoration-thickness: 1px;
  text-underline-offset: 3px;
}

:focus-visible {
  outline: 2px solid var(--orange);
  outline-offset: 3px;
  border-radius: 6px;
}

code {
  font-family: var(--mono);
  font-size: 0.88em;
  color: #ffb08a;
  background: rgba(255, 255, 255, 0.05);
  border-radius: 5px;
  padding: 0.1em 0.35em;
}

.wrap {
  width: min(1120px, 100% - 48px);
  margin-inline: auto;
}

.skip-link {
  position: absolute;
  left: 16px;
  top: -100px;
  z-index: 100;
  padding: 10px 16px;
  border-radius: 10px;
  background: var(--orange);
  color: #180800;
  font-weight: 700;
  text-decoration: none;
}

.skip-link:focus {
  top: 14px;
}

/* ---------- header ---------- */

.site-header {
  position: sticky;
  top: 0;
  z-index: 50;
  background: rgba(11, 13, 18, 0.78);
  border-bottom: 1px solid var(--line-soft);
  backdrop-filter: blur(14px);
  -webkit-backdrop-filter: blur(14px);
}

.header-inner {
  display: flex;
  align-items: center;
  gap: 20px;
  height: 68px;
}

.brand {
  display: inline-flex;
  align-items: center;
  gap: 10px;
  color: var(--fg);
  text-decoration: none;
  font-weight: 700;
}

.brand img {
  width: 34px;
  height: 34px;
  border-radius: 9px;
}

.brand-name {
  font-family: var(--mono);
  font-size: 0.92rem;
  letter-spacing: -0.02em;
}

.site-nav {
  margin-left: auto;
  display: flex;
  align-items: center;
  gap: 22px;
}

.nav-link {
  color: var(--muted);
  text-decoration: none;
  font-size: 0.92rem;
  font-weight: 500;
  transition: color 0.18s ease;
}

.nav-link:hover,
.nav-link.on {
  color: var(--fg);
}

.nav-gh {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 6px 12px;
  border: 1px solid var(--line);
  border-radius: 999px;
  color: var(--fg-2);
  text-decoration: none;
  font-size: 0.86rem;
  font-weight: 600;
  transition: border-color 0.18s ease, color 0.18s ease;
}

.nav-gh:hover {
  border-color: var(--orange);
  color: var(--fg);
}

.langs {
  display: flex;
  gap: 2px;
  padding: 3px;
  border: 1px solid var(--line);
  border-radius: 999px;
}

.langs a {
  padding: 2px 9px;
  border-radius: 999px;
  color: var(--muted);
  text-decoration: none;
  font-family: var(--mono);
  font-size: 0.74rem;
  line-height: 1.7;
}

.langs a:hover {
  color: var(--fg);
}

.langs a.on {
  background: var(--orange-soft);
  color: var(--orange-2);
}

.nav-toggle {
  display: none;
  margin-left: auto;
  width: 40px;
  height: 40px;
  padding: 9px;
  border: 1px solid var(--line);
  border-radius: 10px;
  background: transparent;
  cursor: pointer;
  flex-direction: column;
  justify-content: space-between;
}

.nav-toggle span {
  display: block;
  height: 2px;
  border-radius: 2px;
  background: var(--fg-2);
}

/* ---------- hero ---------- */

.hero {
  padding: clamp(48px, 8vw, 100px) 0 clamp(40px, 6vw, 72px);
  /* The card's glow and tilt reach past the edge; on a phone that made the page scroll sideways. */
  overflow-x: clip;
}

.hero-grid {
  display: grid;
  grid-template-columns: minmax(0, 1.06fr) minmax(0, 0.94fr);
  gap: clamp(32px, 5vw, 64px);
  align-items: center;
}

.kicker {
  margin: 0 0 16px;
  font-family: var(--mono);
  font-size: 0.76rem;
  letter-spacing: 0.12em;
  text-transform: uppercase;
  color: var(--orange);
}

.kicker code {
  text-transform: none;
  letter-spacing: 0;
  color: var(--fg-2);
  background: var(--panel);
  padding: 2px 6px;
}

.hero h1 {
  margin: 0;
  font-size: clamp(2.5rem, 5.4vw, 4.1rem);
  line-height: 1.02;
  letter-spacing: -0.035em;
  font-weight: 800;
}

.hero h1 .accent {
  display: block;
  background: linear-gradient(94deg, #ff9a5c 0%, var(--orange) 52%, #ff5a1f 100%);
  -webkit-background-clip: text;
  background-clip: text;
  color: transparent;
}

.lede {
  margin: 24px 0 0;
  font-size: clamp(1.05rem, 1.6vw, 1.22rem);
  color: var(--fg-2);
  max-width: 34ch;
}

.body {
  margin: 14px 0 0;
  color: var(--muted);
  max-width: 52ch;
}

.cta-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 12px;
  margin-top: 28px;
}

.btn {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  padding: 11px 20px;
  border-radius: 12px;
  border: 1px solid transparent;
  font-size: 0.95rem;
  font-weight: 600;
  text-decoration: none;
  transition: transform 0.18s ease, background 0.18s ease, border-color 0.18s ease, color 0.18s ease;
}

.btn.primary {
  background: var(--orange);
  color: #1a0700;
  box-shadow: 0 14px 34px -16px rgba(247, 76, 0, 0.9);
}

.btn.primary:hover {
  background: var(--orange-2);
  transform: translateY(-1px);
}

.btn.ghost {
  border-color: var(--line);
  background: rgba(255, 255, 255, 0.02);
  color: var(--fg);
}

.btn.ghost:hover {
  border-color: var(--orange);
  transform: translateY(-1px);
}

.btn.link {
  color: var(--muted);
  padding-inline: 4px;
}

.btn.link:hover {
  color: var(--fg);
}

.install-line {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-top: 24px;
  padding: 8px 8px 8px 16px;
  max-width: 560px;
  border: 1px solid var(--line);
  border-radius: 12px;
  background: var(--panel);
}

.install-line code {
  flex: 1;
  min-width: 0;
  overflow-x: auto;
  white-space: nowrap;
  scrollbar-width: none;
  background: none;
  padding: 0;
  color: var(--fg-2);
  font-size: 0.84rem;
}

.install-line code::-webkit-scrollbar {
  display: none;
}

.copy {
  flex: none;
  padding: 6px 11px;
  border: 1px solid var(--line);
  border-radius: 8px;
  background: rgba(255, 255, 255, 0.04);
  color: var(--fg-2);
  font-family: var(--mono);
  font-size: 0.72rem;
  line-height: 1.4;
  cursor: pointer;
  transition: color 0.18s ease, border-color 0.18s ease, background 0.18s ease;
}

.copy:hover {
  color: var(--fg);
  border-color: var(--orange);
}

.copy.done {
  color: var(--green);
  border-color: var(--green);
}

.stats {
  display: grid;
  grid-template-columns: repeat(4, auto);
  gap: 26px;
  margin: 34px 0 0;
  padding: 22px 0 0;
  border-top: 1px solid var(--line-soft);
  list-style: none;
  justify-content: start;
}

.stat-value {
  display: block;
  font-family: var(--mono);
  font-size: 1.3rem;
  font-weight: 700;
  color: var(--orange);
  letter-spacing: -0.02em;
}

.stat-label {
  display: block;
  margin-top: 2px;
  font-size: 0.72rem;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--muted-2);
}

.hero-card {
  margin: 0;
  position: relative;
}

.hero-card::before {
  content: "";
  position: absolute;
  inset: -10% -8%;
  z-index: -1;
  background: radial-gradient(closest-side, rgba(247, 76, 0, 0.22), transparent 72%);
  filter: blur(18px);
}

.hero-card img {
  display: block;
  width: 100%;
  height: auto;
  border-radius: 18px;
  border: 1px solid var(--line);
  box-shadow: var(--shadow);
  transform: rotate(1.2deg);
  transition: transform 0.5s cubic-bezier(0.2, 0.7, 0.3, 1);
}

.hero-card:hover img {
  transform: rotate(0deg);
}

.hero-card figcaption {
  margin-top: 16px;
  overflow-wrap: anywhere;
  text-align: center;
  font-family: var(--mono);
  font-size: 0.76rem;
  line-height: 1.7;
  color: var(--muted-2);
}

.hero-card figcaption code {
  color: var(--muted);
  background: none;
  padding: 0;
}

@media (prefers-reduced-motion: no-preference) {
  .hero-copy > *,
  .hero-card {
    animation: rise 0.7s cubic-bezier(0.2, 0.7, 0.3, 1) both;
  }
  .hero-copy > :nth-child(2) {
    animation-delay: 0.06s;
  }
  .hero-copy > :nth-child(3) {
    animation-delay: 0.12s;
  }
  .hero-copy > :nth-child(4) {
    animation-delay: 0.16s;
  }
  .hero-copy > :nth-child(5) {
    animation-delay: 0.2s;
  }
  .hero-copy > :nth-child(6) {
    animation-delay: 0.24s;
  }
  .hero-card {
    animation-delay: 0.18s;
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(14px);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }
}

/* ---------- sections ---------- */

.section {
  padding: clamp(56px, 8vw, 104px) 0;
  border-top: 1px solid var(--line-soft);
}

.section-head {
  max-width: 760px;
  margin-bottom: clamp(30px, 4vw, 48px);
}

.section h2 {
  margin: 0;
  font-size: clamp(1.85rem, 3.3vw, 2.7rem);
  line-height: 1.1;
  letter-spacing: -0.025em;
}

.section-intro {
  margin: 16px 0 0;
  color: var(--muted);
  font-size: clamp(1rem, 1.3vw, 1.08rem);
}

.subhead {
  margin: 44px 0 18px;
  font-size: 1.02rem;
  letter-spacing: 0.01em;
  color: var(--fg);
}

.footnote {
  margin: 24px 0 0;
  color: var(--muted-2);
  font-size: 0.88rem;
}

/* ---------- meme vs method ---------- */

.compare {
  border: 1px solid var(--line);
  border-radius: var(--radius);
  background: var(--panel);
  overflow: hidden;
}

.compare-head,
.compare-rows li {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 28px;
  padding: 15px 22px;
}

.compare-head {
  background: rgba(255, 255, 255, 0.03);
  border-bottom: 1px solid var(--line);
  font-family: var(--mono);
  font-size: 0.7rem;
  letter-spacing: 0.1em;
  text-transform: uppercase;
  color: var(--muted);
}

.compare-rows {
  margin: 0;
  padding: 0;
  list-style: none;
}

.compare-rows li {
  align-items: start;
  border-top: 1px solid var(--line-soft);
}

.compare-rows li:first-child {
  border-top: 0;
}

.meme-cell {
  color: var(--muted-2);
  font-style: italic;
}

.real-cell {
  color: var(--fg-2);
}

/* ---------- tour ---------- */

.tabbar {
  display: none;
}

.js .tabbar {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin-bottom: 14px;
}

.tab {
  padding: 6px 13px;
  border: 1px solid var(--line);
  border-radius: 999px;
  background: transparent;
  color: var(--muted);
  font-family: var(--mono);
  font-size: 0.78rem;
  cursor: pointer;
  transition: color 0.18s ease, border-color 0.18s ease, background 0.18s ease;
}

.tab:hover {
  color: var(--fg);
}

.tab.on {
  border-color: rgba(247, 76, 0, 0.45);
  background: var(--orange-soft);
  color: var(--orange-2);
}

.js .panel:not(.on),
.panel[hidden] {
  display: none;
}

.term {
  border: 1px solid var(--line);
  border-radius: var(--radius);
  background: var(--panel-2);
  box-shadow: var(--shadow);
  overflow: hidden;
}

.term-bar {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 9px 12px;
  border-bottom: 1px solid var(--line-soft);
  background: rgba(255, 255, 255, 0.02);
}

.dots {
  display: flex;
  gap: 6px;
}

.dots i {
  display: block;
  width: 10px;
  height: 10px;
  border-radius: 50%;
  background: #2a3040;
}

.dots i:nth-child(1) {
  background: #ff5f57;
}

.dots i:nth-child(2) {
  background: #febc2e;
}

.dots i:nth-child(3) {
  background: #28c840;
}

.term-title {
  font-family: var(--mono);
  font-size: 0.72rem;
  color: var(--muted-2);
}

.copy-term {
  margin-left: auto;
}

.term-body {
  margin: 0;
  padding: 18px 20px;
  overflow-x: auto;
  font-family: var(--mono);
  font-size: 0.8rem;
  line-height: 1.62;
  color: var(--fg-2);
  tab-size: 2;
}

/* Inline: the <pre> already breaks lines at the newline after each one. As blocks, every
   line was followed by an empty one. */
.ln {
  white-space: pre;
}

.ln.cmd {
  color: var(--fg);
}

.ln.cmd .p {
  color: var(--orange);
}

.ln.head {
  color: var(--orange-2);
  font-weight: 700;
}

.ln.ok {
  color: var(--green);
}

.ln.bad {
  color: var(--red);
}

.ln.warn {
  color: var(--yellow);
}

.ln.score {
  color: var(--orange);
  font-weight: 700;
}

.ln.time {
  color: var(--cyan);
}

.ln.arrow {
  color: var(--cyan);
}

.ln.dim {
  color: var(--muted-2);
}

.ln.label {
  color: var(--fg);
  font-weight: 600;
}

.ln.mixed .ok {
  color: var(--green);
}

.ln.mixed .bad {
  color: var(--red);
}

.panel-caption {
  margin: 16px 2px 0;
  max-width: 780px;
  color: var(--muted);
  font-size: 0.94rem;
}

/* ---------- verdicts ---------- */

.tiers {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 14px;
}

.tier {
  position: relative;
  padding: 20px 20px 20px 22px;
  border: 1px solid var(--line);
  border-radius: 14px;
  background: var(--panel);
  overflow: hidden;
}

.tier::before {
  content: "";
  position: absolute;
  inset: 0 auto 0 0;
  width: 3px;
  background: var(--tone, var(--line));
}

.tier.great {
  --tone: var(--green);
}

.tier.good {
  --tone: var(--cyan);
}

.tier.meh {
  --tone: var(--yellow);
}

.tier.no {
  --tone: var(--red);
}

.tier.rust {
  --tone: var(--rust);
}

.tier.none {
  --tone: var(--muted-2);
}

.range {
  font-family: var(--mono);
  font-size: 0.72rem;
  letter-spacing: 0.08em;
  color: var(--muted-2);
}

.tier h3 {
  margin: 8px 0 6px;
  font-size: 0.9rem;
  letter-spacing: 0.01em;
}

.tier p {
  margin: 0;
  color: var(--muted);
  font-size: 0.88rem;
  line-height: 1.55;
}

/* ---------- scan in the browser ---------- */

html:not(.js) .try-form {
  display: none;
}

.try-form label {
  display: block;
  margin-bottom: 8px;
  color: var(--fg-2);
  font-size: 0.92rem;
}

.try-row {
  display: flex;
  gap: 10px;
  max-width: 720px;
}

.try-row input {
  flex: 1;
  min-width: 0;
  padding: 12px 16px;
  border: 1px solid var(--line);
  border-radius: 12px;
  background: var(--panel);
  color: var(--fg);
  font-family: var(--mono);
  font-size: 1rem;
}

.try-row input::placeholder {
  color: var(--muted-2);
}

.try .btn {
  font-family: inherit;
  cursor: pointer;
}

.try .btn[aria-disabled="true"],
.try-examples button[aria-disabled="true"] {
  opacity: 0.55;
  cursor: progress;
}

.try-examples {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin: 14px 0 0;
  color: var(--muted);
  font-size: 0.88rem;
}

.try-examples button {
  padding: 5px 11px;
  border: 1px solid var(--line);
  border-radius: 999px;
  background: none;
  color: var(--fg-2);
  font-family: var(--mono);
  font-size: 0.78rem;
  cursor: pointer;
}

.try-examples button:hover {
  border-color: var(--orange);
  color: var(--fg);
}

/* Only for screen readers. */
.try-say {
  position: absolute;
  width: 1px;
  height: 1px;
  margin: 0;
  overflow: hidden;
  clip-path: inset(50%);
  white-space: nowrap;
}

.try-status {
  max-width: 720px;
  margin-top: 26px;
  color: var(--fg-2);
}

.try-status p {
  margin: 0 0 10px;
}

.try-status progress {
  width: 100%;
  height: 8px;
  accent-color: var(--orange);
}

.try-result {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  gap: 32px;
  margin-top: 34px;
}

.try-result[hidden] {
  display: none;
}

.try-result h3 {
  margin: 0;
  font-size: 1.35rem;
  line-height: 1.3;
  overflow-wrap: anywhere;
}

.try-result h3:focus {
  outline: none;
}

.try-result h4 {
  margin: 26px 0 8px;
  font-size: 0.95rem;
}

.try-score {
  margin: 0;
  font-size: clamp(3rem, 7vw, 4.4rem);
  font-weight: 750;
  line-height: 1.05;
  letter-spacing: -0.04em;
  color: var(--tone, var(--fg));
}

.try-score small {
  color: var(--muted-2);
  font-size: 0.35em;
  font-weight: 500;
  letter-spacing: 0;
}

.try-title {
  margin: 6px 0;
  font-weight: 700;
}

.try-result p {
  overflow-wrap: anywhere;
}

.try-facts {
  margin: 0;
  color: var(--muted);
  font-size: 0.88rem;
}

.try-result ul,
.try-result ol {
  margin: 0;
  padding: 0;
  list-style: none;
  font-size: 0.92rem;
}

.try-result li {
  position: relative;
  padding: 5px 0 5px 24px;
  color: var(--fg-2);
  overflow-wrap: anywhere;
}

.try-result li::before {
  position: absolute;
  left: 4px;
  font-family: var(--mono);
}

.try-pro::before {
  content: "+";
  color: var(--green);
}

.try-con::before {
  content: "−";
  color: var(--red);
}

.try-folder {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 14px;
  margin: 18px 0 0;
  color: var(--muted);
  font-size: 0.88rem;
}

.try-folder[hidden] {
  display: none;
}

.try-folder .btn {
  padding: 8px 14px;
  font-size: 0.86rem;
}

.try-bar {
  display: flex;
  gap: 2px;
  height: 10px;
  border-radius: 999px;
  overflow: hidden;
}

.try-bar i {
  flex: 1 1 0;
  min-width: 3px;
}

.try-bar i:nth-child(1),
.try-legend li:nth-child(1)::before {
  background: var(--orange);
}

.try-bar i:nth-child(2),
.try-legend li:nth-child(2)::before {
  background: var(--cyan);
}

.try-bar i:nth-child(3),
.try-legend li:nth-child(3)::before {
  background: var(--yellow);
}

.try-bar i:nth-child(4),
.try-legend li:nth-child(4)::before {
  background: var(--green);
}

.try-bar i:nth-child(5),
.try-legend li:nth-child(5)::before {
  background: #a78bfa;
}

.try-bar i:nth-child(6),
.try-legend li:nth-child(6)::before {
  background: var(--muted-2);
}

.try-result .try-legend {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 18px;
  margin-top: 10px;
}

.try-result .try-legend li {
  padding: 0 0 0 16px;
}

.try-legend li::before {
  content: "";
  top: 0.55em;
  left: 0;
  width: 9px;
  height: 9px;
  border-radius: 50%;
}

.try-legend small {
  color: var(--muted);
}

.try-result .try-crates li {
  display: flex;
  flex-wrap: wrap;
  gap: 2px 10px;
  padding: 5px 0;
}

.try-none {
  color: var(--muted-2);
}

.try-plan,
.try-star {
  grid-column: 1 / -1;
  min-width: 0;
}

.try-star {
  margin: 0;
}

.try-plan {
  padding: 4px 24px 24px;
  border: 1px solid var(--line);
  border-radius: var(--radius);
  background: var(--panel);
}

.try-plan p {
  margin: 0;
  color: var(--muted);
}

.try-plan details {
  margin-top: 18px;
}

.try-plan summary {
  cursor: pointer;
  color: var(--fg-2);
}

.try-plan pre {
  max-height: 480px;
  margin: 14px 0 0;
  padding: 16px;
  border: 1px solid var(--line-soft);
  border-radius: 12px;
  background: var(--panel-2);
  color: var(--fg-2);
  font-family: var(--mono);
  font-size: 0.78rem;
  line-height: 1.55;
  white-space: pre-wrap;
  overflow: auto;
  overflow-wrap: anywhere;
}

.try-first {
  counter-reset: first;
}

.try-first li {
  counter-increment: first;
}

.try-first li::before {
  content: counter(first);
  color: var(--orange-2);
}

.try-first small {
  display: block;
  color: var(--muted);
}

.try-card {
  display: block;
  width: 100%;
  height: auto;
  border-radius: 14px;
}

.try-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
  margin-top: 16px;
}

@media (max-width: 860px) {
  .try-result {
    grid-template-columns: minmax(0, 1fr);
  }
}

@media (max-width: 480px) {
  .try-row {
    flex-direction: column;
  }

  .try-row .btn,
  .try-actions .btn {
    justify-content: center;
  }

  .try-actions .btn {
    flex: 1 1 100%;
  }
}

/* ---------- tables ---------- */

.table-wrap {
  border: 1px solid var(--line);
  border-radius: var(--radius);
  background: var(--panel);
  overflow-x: auto;
}

table {
  width: 100%;
  border-collapse: collapse;
  font-size: 0.92rem;
}

.tribunal {
  min-width: 760px;
}

.languages {
  min-width: 680px;
}

thead th {
  padding: 13px 18px;
  background: rgba(255, 255, 255, 0.03);
  border-bottom: 1px solid var(--line);
  text-align: left;
  font-family: var(--mono);
  font-size: 0.7rem;
  font-weight: 500;
  letter-spacing: 0.1em;
  text-transform: uppercase;
  color: var(--muted);
}

tbody td {
  padding: 13px 18px;
  border-top: 1px solid var(--line-soft);
  vertical-align: middle;
}

tbody tr:first-child td {
  border-top: 0;
}

tbody tr:hover {
  background: rgba(255, 255, 255, 0.015);
}

.defendant,
.from {
  font-weight: 600;
  color: var(--fg);
}

.mono {
  font-family: var(--mono);
  font-size: 0.8rem;
  color: var(--muted);
}

td a {
  font-family: var(--mono);
  font-size: 0.82rem;
  text-decoration: none;
}

td a:hover {
  text-decoration: underline;
}

.verdict .pill {
  display: inline-block;
  padding: 2px 9px;
  border: 1px solid currentColor;
  border-radius: 999px;
  font-family: var(--mono);
  font-size: 0.7rem;
  white-space: nowrap;
}

.verdict .score {
  margin-left: 8px;
  font-family: var(--mono);
  font-size: 0.74rem;
  color: var(--muted-2);
}

.verdict.great .pill {
  color: var(--green);
}

.verdict.good .pill {
  color: var(--cyan);
}

.verdict.meh .pill {
  color: var(--yellow);
}

.verdict.no .pill {
  color: var(--red);
}

.verdict.rust .pill {
  color: var(--rust);
}

.verdict.none .pill {
  color: var(--muted-2);
}

.findings {
  margin: 0;
  padding: 0;
  max-width: 860px;
  list-style: none;
  display: grid;
  gap: 10px;
}

.findings li {
  position: relative;
  padding-left: 22px;
  color: var(--muted);
}

.findings li::before {
  content: "›";
  position: absolute;
  left: 0;
  color: var(--orange);
  font-weight: 700;
}

.outro {
  margin: 26px 0 0;
  color: var(--muted);
  font-size: 0.9rem;
}

/* ---------- method ---------- */

.flow {
  display: flex;
  flex-wrap: wrap;
  gap: 22px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.flow li {
  position: relative;
  padding: 8px 14px;
  border: 1px solid var(--line);
  border-radius: 10px;
  background: var(--panel);
  color: var(--fg-2);
  font-size: 0.86rem;
}

.flow li:not(:last-child)::after {
  content: "→";
  position: absolute;
  right: -18px;
  top: 50%;
  transform: translateY(-50%);
  color: var(--muted-2);
  font-family: var(--mono);
}

.rules {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 14px;
  margin: 0;
  padding: 0;
  list-style: none;
  counter-reset: rule;
}

.rules li {
  padding: 20px;
  border: 1px solid var(--line);
  border-radius: 14px;
  background: linear-gradient(180deg, rgba(255, 255, 255, 0.025), transparent);
}

.rules li::before {
  counter-increment: rule;
  content: counter(rule, decimal-leading-zero);
  font-family: var(--mono);
  font-size: 0.72rem;
  letter-spacing: 0.1em;
  color: var(--orange);
}

.rules h4 {
  margin: 8px 0 6px;
  font-size: 0.98rem;
}

.rules p {
  margin: 0;
  color: var(--muted);
  font-size: 0.89rem;
  line-height: 1.6;
}

/* ---------- install ---------- */

.cards {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 16px;
}

.card {
  display: flex;
  flex-direction: column;
  min-width: 0;
  padding: 22px;
  border: 1px solid var(--line);
  border-radius: var(--radius);
  background: var(--panel);
}

.tag {
  align-self: flex-start;
  padding: 2px 9px;
  border: 1px solid rgba(247, 76, 0, 0.28);
  border-radius: 999px;
  background: var(--orange-soft);
  color: var(--orange-2);
  font-family: var(--mono);
  font-size: 0.68rem;
  letter-spacing: 0.1em;
  text-transform: uppercase;
}

.card h3 {
  margin: 14px 0 8px;
  font-size: 1.04rem;
  letter-spacing: -0.01em;
}

.card p {
  margin: 0 0 16px;
  color: var(--muted);
  font-size: 0.9rem;
}

.code {
  display: flex;
  align-items: flex-start;
  min-width: 0;
  gap: 8px;
  margin-top: auto;
  padding: 12px 12px 12px 14px;
  border: 1px solid var(--line);
  border-radius: 10px;
  background: var(--panel-2);
}

.code pre {
  flex: 1;
  min-width: 0;
  margin: 0;
  overflow-x: auto;
  font-family: var(--mono);
  font-size: 0.76rem;
  line-height: 1.65;
  color: var(--fg-2);
  white-space: pre;
}

.card .note {
  margin: 12px 0 0;
  font-size: 0.78rem;
  line-height: 1.6;
  color: var(--muted-2);
}

/* ---------- faq ---------- */

.faq {
  max-width: 860px;
  border-top: 1px solid var(--line);
}

.faq details {
  border-bottom: 1px solid var(--line);
}

.faq summary {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 17px 2px;
  font-weight: 600;
  cursor: pointer;
  list-style: none;
}

.faq summary::-webkit-details-marker {
  display: none;
}

.faq summary::after {
  content: "+";
  font-family: var(--mono);
  font-size: 1.1rem;
  color: var(--orange);
}

.faq details[open] summary::after {
  content: "−";
}

.faq .answer {
  padding: 0 2px 20px;
  color: var(--muted);
  font-size: 0.94rem;
}

.faq .answer p {
  margin: 0;
}

/* ---------- closing ---------- */

.closing {
  padding: clamp(64px, 9vw, 112px) 0;
  border-top: 1px solid var(--line-soft);
  background: radial-gradient(620px 320px at 50% 0%, rgba(247, 76, 0, 0.13), transparent 72%);
}

.closing-inner {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 22px;
  text-align: center;
}

.closing h2 {
  margin: 0;
  font-size: clamp(1.7rem, 3.6vw, 2.6rem);
  letter-spacing: -0.03em;
  line-height: 1.1;
}

.closing h2 .accent {
  background: linear-gradient(94deg, #ff9a5c, var(--orange) 60%, #ff5a1f);
  -webkit-background-clip: text;
  background-clip: text;
  color: transparent;
}

.closing .install-line {
  width: min(520px, 100%);
  margin-top: 0;
  text-align: left;
}

.closing .cta-row {
  margin-top: 0;
  justify-content: center;
}

/* ---------- footer ---------- */

.site-footer {
  padding: 56px 0 28px;
  border-top: 1px solid var(--line);
  background: #080a0e;
}

.footer-grid {
  display: grid;
  grid-template-columns: 1.7fr 1fr 1fr;
  gap: 40px;
}

.footer-brand img {
  border-radius: 10px;
}

.footer-tagline {
  margin: 14px 0 10px;
  font-weight: 700;
  font-size: 1.02rem;
  color: var(--fg);
}

.footer-built {
  margin: 0;
  max-width: 430px;
  color: var(--muted-2);
  font-size: 0.84rem;
}

.footer-built code {
  font-size: 0.8rem;
  color: var(--muted);
}

.footer-col h2 {
  margin: 0 0 12px;
  font-family: var(--mono);
  font-size: 0.7rem;
  font-weight: 600;
  letter-spacing: 0.12em;
  text-transform: uppercase;
  color: var(--muted);
}

.footer-col a {
  display: block;
  padding: 4px 0;
  color: var(--fg-2);
  font-size: 0.9rem;
  text-decoration: none;
}

.footer-col a:hover {
  color: var(--orange-2);
}

.footer-bottom {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 24px;
  margin-top: 44px;
  padding-top: 20px;
  border-top: 1px solid var(--line-soft);
  color: var(--muted-2);
  font-size: 0.77rem;
}

.footer-bottom p {
  margin: 0;
  max-width: 70ch;
}

.to-top {
  color: var(--muted);
  text-decoration: none;
  white-space: nowrap;
}

.to-top:hover {
  color: var(--fg);
}

/* ---------- responsive ---------- */

@media (max-width: 1000px) {
  .hero-grid {
    grid-template-columns: minmax(0, 1fr);
  }
  .hero-card {
    max-width: 620px;
  }
  .tiers,
  .rules {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .cards {
    grid-template-columns: minmax(0, 1fr);
  }
  .footer-grid {
    grid-template-columns: 1fr 1fr;
  }
  .footer-brand {
    grid-column: 1 / -1;
  }
}

@media (max-width: 860px) {
  .js .nav-toggle {
    display: flex;
  }
  /* Without JavaScript the toggle never shows, so keep the links (and the language switch) visible. */
  .js .site-nav {
    display: none;
  }
  html:not(.js) .site-header {
    position: static;
  }
  html:not(.js) .header-inner {
    height: auto;
    flex-wrap: wrap;
    padding-block: 10px;
  }
  html:not(.js) .site-nav {
    flex-wrap: wrap;
    gap: 8px 16px;
    margin-left: 0;
  }
  .site-header[data-open="true"] .site-nav {
    position: absolute;
    top: 68px;
    left: 0;
    right: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 14px;
    padding: 18px 24px 24px;
    background: #0b0d12;
    border-bottom: 1px solid var(--line);
  }
  .langs {
    margin-top: 4px;
  }
}

@media (max-width: 700px) {
  /* The Copy button goes above the command, so it never hides the end of a long line. */
  .code {
    flex-direction: column-reverse;
    align-items: stretch;
  }
  .code .copy {
    align-self: flex-end;
  }
  .code pre {
    flex: none;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  body {
    font-size: 16px;
  }
  /* The buttons, and with them "Try it", come before the long paragraph: on the first screen. */
  .hero-copy {
    display: flex;
    flex-direction: column;
  }
  .hero-copy > .body {
    order: 1;
    margin-top: 24px;
  }
  .hero-copy > .stats {
    order: 2;
  }
  .compare-head {
    display: none;
  }
  .compare-rows li {
    grid-template-columns: minmax(0, 1fr);
    gap: 6px;
    padding: 14px 18px;
  }
  .meme-cell {
    font-size: 0.85rem;
  }
  .stats {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 20px;
  }
  .tiers,
  .rules {
    grid-template-columns: minmax(0, 1fr);
  }
  .footer-grid {
    grid-template-columns: minmax(0, 1fr);
    gap: 30px;
  }
  .footer-bottom {
    flex-direction: column;
    gap: 10px;
  }
  .term-body {
    font-size: 0.72rem;
    padding: 14px;
  }
  .install-line {
    padding-left: 12px;
  }
  .install-line code {
    font-size: 0.78rem;
  }
  /* Tables become one card per row: the verdict must not hide behind a sideways scroll. */
  .table-wrap {
    overflow-x: visible;
  }
  .tribunal,
  .languages {
    min-width: 0;
  }
  .tribunal thead,
  .languages thead {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
    white-space: nowrap;
  }
  .tribunal tbody,
  .languages tbody {
    display: block;
  }
  .tribunal tr,
  .languages tr {
    display: grid;
    gap: 6px 12px;
    padding: 14px 16px;
    border-top: 1px solid var(--line-soft);
  }
  .tribunal tr {
    grid-template-columns: minmax(0, 1fr) auto;
  }
  .languages tr {
    grid-template-columns: minmax(0, 1fr);
  }
  .tribunal tbody tr:first-child,
  .languages tbody tr:first-child {
    border-top: 0;
  }
  .tribunal td,
  .languages td {
    display: block;
    padding: 0;
    border: 0;
  }
  .tribunal td.mono,
  .tribunal td.verdict {
    grid-column: 1 / -1;
  }
  .verdict .pill {
    white-space: normal;
  }
}

@media (max-width: 420px) {
  .wrap {
    width: calc(100% - 32px);
  }
  .brand-name {
    display: none;
  }
}
"#;

pub const APP: &str = r#"/* rewrite-it-in-rust — copy buttons, tabs, mobile nav, scrollspy. No dependencies. */
(() => {
  const qsa = (sel, root = document) => Array.from(root.querySelectorAll(sel));

  /* ---- copy buttons ---- */
  const fallbackCopy = (text) => {
    const area = document.createElement("textarea");
    area.value = text;
    area.setAttribute("readonly", "");
    area.style.position = "fixed";
    area.style.top = "-1000px";
    document.body.appendChild(area);
    area.select();
    document.execCommand("copy");
    area.remove();
  };

  const flash = (btn, label) => {
    if (!btn.dataset.label) btn.dataset.label = btn.textContent;
    btn.textContent = label;
    btn.classList.add("done");
    clearTimeout(btn._timer);
    btn._timer = setTimeout(() => {
      btn.textContent = btn.dataset.label;
      btn.classList.remove("done");
    }, 1500);
  };

  for (const btn of qsa(".copy")) {
    btn.addEventListener("click", async () => {
      const text = btn.dataset.copy || "";
      try {
        if (navigator.clipboard && window.isSecureContext) {
          await navigator.clipboard.writeText(text);
        } else {
          fallbackCopy(text);
        }
        flash(btn, btn.dataset.copied || "Copied");
      } catch {
        fallbackCopy(text);
        flash(btn, btn.dataset.copied || "Copied");
      }
    });
  }

  /* ---- tabs (roving tabindex, arrow keys) ---- */
  for (const list of qsa('[role="tablist"]')) {
    const tabs = qsa('[role="tab"]', list);
    if (!tabs.length) continue;

    const select = (tab) => {
      for (const t of tabs) {
        const on = t === tab;
        t.setAttribute("aria-selected", String(on));
        t.tabIndex = on ? 0 : -1;
        t.classList.toggle("on", on);
        const panel = document.getElementById(t.getAttribute("aria-controls"));
        if (panel) {
          panel.hidden = !on;
          panel.classList.toggle("on", on);
        }
      }
    };

    tabs.forEach((tab, i) => {
      tab.addEventListener("click", () => select(tab));
      tab.addEventListener("keydown", (event) => {
        let next = null;
        if (event.key === "ArrowRight") next = tabs[(i + 1) % tabs.length];
        else if (event.key === "ArrowLeft") next = tabs[(i - 1 + tabs.length) % tabs.length];
        else if (event.key === "Home") next = tabs[0];
        else if (event.key === "End") next = tabs[tabs.length - 1];
        if (next) {
          event.preventDefault();
          select(next);
          next.focus();
        }
      });
    });

    // Panels are rendered visible so the page works without JS; hide the rest now.
    const current = tabs.find((t) => t.getAttribute("aria-selected") === "true") || tabs[0];
    select(current);
  }

  /* ---- mobile nav ---- */
  const header = document.querySelector(".site-header");
  const toggle = header && header.querySelector(".nav-toggle");
  const setOpen = (open) => {
    if (!header || !toggle) return;
    header.setAttribute("data-open", String(open));
    toggle.setAttribute("aria-expanded", String(open));
    const labelOpen = toggle.dataset.labelOpen || "Close menu";
    const labelClosed = toggle.dataset.labelClosed || "Menu";
    toggle.setAttribute("aria-label", open ? labelOpen : labelClosed);
  };
  if (toggle) {
    toggle.addEventListener("click", () => {
      setOpen(header.getAttribute("data-open") !== "true");
    });
  }
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") setOpen(false);
  });
  document.addEventListener("click", (event) => {
    if (!header || header.getAttribute("data-open") !== "true") return;
    if (!header.contains(event.target)) setOpen(false);
  });
  for (const link of qsa(".site-nav a")) {
    link.addEventListener("click", () => setOpen(false));
  }

  /* ---- scrollspy ---- */
  const links = qsa(".nav-link");
  const sections = links
    .map((link) => document.querySelector(link.getAttribute("href")))
    .filter(Boolean);
  if (sections.length && "IntersectionObserver" in window && links.length) {
    const visible = new Set();
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) visible.add(entry.target.id);
          else visible.delete(entry.target.id);
        }
        let active = null;
        for (const section of sections) {
          if (visible.has(section.id)) {
            active = section.id;
            break;
          }
        }
        for (const link of links) {
          link.classList.toggle("on", active !== null && link.getAttribute("href") === `#${active}`);
        }
      },
      { rootMargin: "-45% 0px -50% 0px" },
    );
    for (const section of sections) observer.observe(section);
  }
})();
"#;

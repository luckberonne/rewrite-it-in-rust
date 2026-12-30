//! Renders the three pages, the stylesheet, the script and the shared assets.

use crate::assets::{APP, STYLE};
use crate::content::{self, Card, Page, Tab, Tier, Try};
use std::fs;
use std::path::Path;

/// Assets shared with the README, copied next to the pages.
const ASSETS: [&str; 3] = ["icon.svg", "card-example.svg", "social-preview.png"];

/// The scan in the browser, next to the pages with the program that it runs (`riir-web`).
const TRY: [(&str, &str); 5] = [
    ("try.js", include_str!("../../web/page/try.js")),
    ("github.js", include_str!("../../web/page/github.js")),
    ("reasons.js", include_str!("../../web/page/reasons.js")),
    ("wasi.js", include_str!("../../web/page/wasi.js")),
    ("zip.js", include_str!("../../web/page/zip.js")),
];

type Result<T> = std::result::Result<T, String>;

fn io<T>(result: std::io::Result<T>, what: &str) -> Result<T> {
    result.map_err(|e| format!("{what}: {e}"))
}

/// Writes the whole site to `out` and returns how many files it produced.
pub fn build(out: &Path, assets: &Path, wasm: Option<&Path>, base: &str) -> Result<usize> {
    let assets_out = out.join("assets");
    io(fs::create_dir_all(&assets_out), "create output directory")?;

    let mut files = 0;
    for page in content::PAGES {
        let dir = out.join(page.dir);
        if !page.dir.is_empty() {
            io(fs::create_dir_all(&dir), "create language directory")?;
        }
        io(
            fs::write(dir.join("index.html"), page_html(page, base)),
            "write index.html",
        )?;
        files += 1;
    }

    io(
        fs::write(assets_out.join("style.css"), STYLE),
        "write style.css",
    )?;
    io(fs::write(assets_out.join("app.js"), APP), "write app.js")?;
    files += 2;
    for (name, script) in TRY {
        io(fs::write(assets_out.join(name), script), "write script")?;
        files += 1;
    }
    if let Some(wasm) = wasm {
        io(
            fs::copy(wasm, assets_out.join("riir-web.wasm")),
            "copy riir-web.wasm",
        )?;
        files += 1;
    }

    for asset in ASSETS {
        let target = assets_out.join(asset);
        io(fs::copy(assets.join(asset), &target), "copy asset")?;
        files += 1;
    }

    io(
        fs::write(out.join("sitemap.xml"), sitemap(base)),
        "write sitemap.xml",
    )?;
    io(
        fs::write(out.join("robots.txt"), robots(base)),
        "write robots.txt",
    )?;
    io(fs::write(out.join(".nojekyll"), ""), "write .nojekyll")?;
    Ok(files + 3)
}

fn sitemap(base: &str) -> String {
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    for page in content::PAGES {
        xml.push_str(&format!("  <url><loc>{base}{}</loc></url>\n", page.dir));
    }
    xml.push_str("</urlset>\n");
    xml
}

fn robots(base: &str) -> String {
    format!("User-agent: *\nAllow: /\nSitemap: {base}sitemap.xml\n")
}

fn page_html(p: &Page, base: &str) -> String {
    let prefix = if p.dir.is_empty() { "" } else { "../" };
    let canonical = format!("{base}{}", p.dir);
    let mut h = String::with_capacity(64 * 1024);

    h.push_str("<!doctype html>\n<html lang=\"");
    h.push_str(p.html_lang);
    h.push_str("\">\n<head>\n");
    h.push_str("<meta charset=\"utf-8\">\n");
    h.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    h.push_str("<meta name=\"color-scheme\" content=\"dark\">\n");
    h.push_str("<meta name=\"theme-color\" content=\"#0b0d12\">\n");
    h.push_str("<title>");
    h.push_str(&escape(p.title));
    h.push_str("</title>\n<meta name=\"description\" content=\"");
    h.push_str(&escape(p.description));
    h.push_str("\">\n");
    h.push_str("<link rel=\"canonical\" href=\"");
    h.push_str(&canonical);
    h.push_str("\">\n");

    for other in content::PAGES {
        h.push_str("<link rel=\"alternate\" hreflang=\"");
        h.push_str(other.html_lang);
        h.push_str("\" href=\"");
        h.push_str(&format!("{base}{}", other.dir));
        h.push_str("\">\n");
    }
    h.push_str(&format!(
        "<link rel=\"alternate\" hreflang=\"x-default\" href=\"{base}\">\n"
    ));

    h.push_str("<meta property=\"og:type\" content=\"website\">\n<meta property=\"og:site_name\" content=\"rewrite-it-in-rust\">\n");
    h.push_str("<meta property=\"og:title\" content=\"");
    h.push_str(&escape(p.title));
    h.push_str("\">\n<meta property=\"og:description\" content=\"");
    h.push_str(&escape(p.description));
    h.push_str("\">\n<meta property=\"og:url\" content=\"");
    h.push_str(&canonical);
    h.push_str("\">\n<meta property=\"og:image\" content=\"");
    h.push_str(&format!("{base}assets/social-preview.png"));
    h.push_str("\">\n<meta property=\"og:image:alt\" content=\"rewrite-it-in-rust\">\n");
    h.push_str("<meta property=\"og:locale\" content=\"");
    h.push_str(locale(p.html_lang));
    h.push_str("\">\n");
    h.push_str("<meta name=\"twitter:card\" content=\"summary_large_image\">\n");

    h.push_str("<link rel=\"icon\" href=\"");
    h.push_str(prefix);
    h.push_str("assets/icon.svg\" type=\"image/svg+xml\">\n<link rel=\"apple-touch-icon\" href=\"");
    h.push_str(prefix);
    h.push_str("assets/icon.svg\">\n<link rel=\"stylesheet\" href=\"");
    h.push_str(prefix);
    h.push_str(
        "assets/style.css\">\n<script>document.documentElement.classList.add('js')</script>\n",
    );
    h.push_str("<script src=\"");
    h.push_str(prefix);
    h.push_str("assets/app.js\" defer></script>\n<script type=\"module\" src=\"");
    h.push_str(prefix);
    h.push_str("assets/try.js\"></script>\n");
    h.push_str(&json_ld(p, &canonical));
    h.push_str("</head>\n<body id=\"top\">\n");

    h.push_str("<a class=\"skip-link\" href=\"#main\">");
    h.push_str(p.nav.skip);
    h.push_str("</a>\n");

    h.push_str(&header(p, prefix));
    h.push_str("<main id=\"main\">\n");
    h.push_str(&hero(p, prefix));
    h.push_str(&try_it(p.code, &p.try_it, prefix));
    h.push_str(&meme(p, "01"));
    h.push_str(&tour(p, "02"));
    h.push_str(&verdicts(p, "03"));
    h.push_str(&tribunal(p, "04"));
    h.push_str(&method(p, "05"));
    h.push_str(&install(p, "06"));
    h.push_str(&languages(p, "07"));
    h.push_str(&faq(p, "08"));
    h.push_str(&closing(p));
    h.push_str("</main>\n");
    h.push_str(&footer(p, prefix));
    h.push_str("</body>\n</html>\n");
    h
}

fn locale(lang: &str) -> &'static str {
    match lang {
        "es" => "es_ES",
        "zh-CN" => "zh_CN",
        _ => "en_US",
    }
}

fn json_ld(p: &Page, canonical: &str) -> String {
    format!(
        "<script type=\"application/ld+json\">\
         {{\"@context\":\"https://schema.org\",\"@type\":\"SoftwareSourceCode\",\
         \"name\":\"rewrite-it-in-rust\",\"description\":\"{}\",\
         \"codeRepository\":\"{}\",\"programmingLanguage\":\"Rust\",\
         \"license\":\"https://opensource.org/licenses/MIT\",\"url\":\"{}\",\
         \"inLanguage\":\"{}\"}}\
         </script>\n",
        json_escape(p.description),
        content::GITHUB,
        canonical,
        p.html_lang
    )
}

fn header(p: &Page, prefix: &str) -> String {
    let mut h = String::new();
    h.push_str("<header class=\"site-header\">\n  <div class=\"wrap header-inner\">\n    <a class=\"brand\" href=\"");
    h.push_str(prefix);
    h.push_str("index.html\" aria-label=\"rewrite-it-in-rust\">\n      <img src=\"");
    h.push_str(prefix);
    h.push_str("assets/icon.svg\" alt=\"\" width=\"36\" height=\"36\">\n      <span class=\"brand-name\">rewrite-it-in-rust</span>\n    </a>\n");

    h.push_str(&format!(
        "    <button class=\"nav-toggle\" type=\"button\" aria-expanded=\"false\" aria-controls=\"site-nav\" aria-label=\"{}\" data-label-open=\"{}\" data-label-closed=\"{}\">\n      <span></span><span></span><span></span>\n    </button>\n",
        escape(p.nav.menu),
        escape(p.nav.close_menu),
        escape(p.nav.menu)
    ));

    h.push_str("    <nav class=\"site-nav\" id=\"site-nav\" aria-label=\"");
    h.push_str(&escape(p.nav.main_nav));
    h.push_str("\">\n");
    for (href, label) in [
        ("#try", p.try_it.nav),
        ("#method", p.nav.method),
        ("#tour", p.nav.tour),
        ("#tribunal", p.nav.tribunal),
        ("#install", p.nav.install),
    ] {
        h.push_str(&format!(
            "      <a class=\"nav-link\" href=\"{href}\">{label}</a>\n"
        ));
    }
    h.push_str(&format!(
        "      <a class=\"nav-gh\" href=\"{}\" rel=\"noopener\">{} <span aria-hidden=\"true\">↗</span></a>\n",
        content::GITHUB,
        p.nav.github
    ));
    h.push_str("      <div class=\"langs\" role=\"group\" aria-label=\"");
    h.push_str(&escape(p.nav.language));
    h.push_str("\">\n");
    for other in content::PAGES {
        h.push_str(&format!(
            "        <a href=\"{prefix}{}index.html\" hreflang=\"{}\" lang=\"{}\" title=\"{}\"{}>{}</a>\n",
            other.dir,
            other.html_lang,
            other.html_lang,
            escape(other.name),
            if other.code == p.code {
                " class=\"on\" aria-current=\"page\""
            } else {
                ""
            },
            other.short
        ));
    }
    h.push_str("      </div>\n    </nav>\n  </div>\n</header>\n");
    h
}

fn hero(p: &Page, prefix: &str) -> String {
    let mut h = String::from(
        "<section class=\"hero\">\n  <div class=\"wrap hero-grid\">\n    <div class=\"hero-copy\">\n",
    );
    h.push_str("      <p class=\"kicker\">");
    h.push_str(p.hero.kicker);
    h.push_str("</p>\n      <h1>");
    h.push_str(p.hero.title_a);
    h.push_str(" <span class=\"accent\">");
    h.push_str(p.hero.title_b);
    h.push_str("</span></h1>\n      <p class=\"lede\">");
    h.push_str(p.hero.lede);
    h.push_str("</p>\n      <p class=\"body\">");
    h.push_str(p.hero.body);
    h.push_str(
        "</p>\n      <div class=\"cta-row\">\n        <a class=\"btn primary\" href=\"#try\">",
    );
    h.push_str(p.try_it.cta);
    h.push_str("</a>\n        <a class=\"btn ghost\" href=\"#install\">");
    h.push_str(p.hero.cta_primary);
    h.push_str("</a>\n        <a class=\"btn link\" href=\"");
    h.push_str(content::GITHUB);
    h.push_str("\" rel=\"noopener\">");
    h.push_str(p.hero.github);
    h.push_str(" <span aria-hidden=\"true\">↗</span></a>\n      </div>\n");

    h.push_str("      <div class=\"install-line\">\n        <code>");
    h.push_str(&escape(content::NPM_CMD));
    h.push_str("</code>\n        <button class=\"copy\" type=\"button\" data-copy=\"");
    h.push_str(&escape(content::NPM_CMD));
    h.push_str("\" data-copied=\"");
    h.push_str(&escape(p.hero.copied));
    h.push_str("\">");
    h.push_str(p.hero.copy);
    h.push_str("</button>\n      </div>\n");

    h.push_str("      <ul class=\"stats\">\n");
    for stat in p.stats {
        h.push_str(&format!(
            "        <li><span class=\"stat-value\">{}</span><span class=\"stat-label\">{}</span></li>\n",
            stat.value, stat.label
        ));
    }
    h.push_str("      </ul>\n    </div>\n");

    h.push_str("    <figure class=\"hero-card\">\n      <img src=\"");
    h.push_str(prefix);
    h.push_str("assets/card-example.svg\" alt=\"");
    h.push_str(&escape(p.hero.card_alt));
    h.push_str("\" width=\"800\" height=\"420\" loading=\"eager\">\n      <figcaption>");
    h.push_str(p.hero.card_caption);
    h.push_str("</figcaption>\n    </figure>\n  </div>\n</section>\n");
    h
}

fn section_head(h: &mut String, num: &str, label: &str, title: &str, intro: &str) {
    h.push_str("      <header class=\"section-head\">\n        <p class=\"kicker\">");
    h.push_str(num);
    h.push_str(" — ");
    h.push_str(label);
    h.push_str("</p>\n        <h2>");
    h.push_str(title);
    h.push_str("</h2>\n        <p class=\"section-intro\">");
    h.push_str(intro);
    h.push_str("</p>\n      </header>\n");
}

fn open_section(h: &mut String, id: &str) {
    h.push_str("<section class=\"section\" id=\"");
    h.push_str(id);
    h.push_str("\">\n  <div class=\"wrap\">\n");
}

fn close_section(h: &mut String) {
    h.push_str("  </div>\n</section>\n");
}

/// The scan in the browser. `try.js` fills it, with the words of the page in `data-words`.
fn try_it(lang: &str, t: &Try, prefix: &str) -> String {
    let mut words = String::from("{");
    for (i, (key, text)) in t.words.iter().enumerate() {
        let comma = if i == 0 { "" } else { "," };
        words.push_str(&format!("{comma}\"{key}\":\"{}\"", json_escape(text)));
    }
    words.push('}');
    let examples: String = content::TRY_EXAMPLES
        .iter()
        .map(|repo| format!("<button type=\"button\" data-repo=\"{repo}\">{repo}</button>"))
        .collect();
    format!(
        "<section class=\"section try\" id=\"try\" data-lang=\"{lang}\" data-assets=\"{prefix}assets/\" data-words=\"{}\">\n  <div class=\"wrap\">\n    \
         <header class=\"section-head\"><h2>{}</h2><p class=\"section-intro\">{}</p></header>\n    \
         <form class=\"try-form\"><label for=\"try-repo\">{}</label>\
         <div class=\"try-row\"><input id=\"try-repo\" name=\"repo\" type=\"text\" inputmode=\"url\" autocomplete=\"off\" autocapitalize=\"off\" spellcheck=\"false\" placeholder=\"https://github.com/owner/repo\" required>\
         <button class=\"btn primary\" type=\"submit\">{}</button></div>\
         <p class=\"try-examples\"><span>{}</span> {examples}</p>\
         <p class=\"try-folder\" hidden><button class=\"btn ghost\" type=\"button\">{}</button> <span>{}</span><input type=\"file\" webkitdirectory hidden></p>\
         <p class=\"try-folder try-zip\" hidden><button class=\"btn ghost\" type=\"button\">{}</button> <span>{}</span><input type=\"file\" accept=\".zip,application/zip\" hidden></p></form>\n    \
         <noscript><p class=\"footnote\">{}</p></noscript>\n    \
         <p class=\"try-say\" role=\"status\"></p>\n    \
         <div class=\"try-status\" hidden></div>\n    \
         <div class=\"try-result\" hidden></div>\n    \
         <p class=\"footnote\">{}</p>\n  </div>\n</section>\n",
        escape(&words),
        t.title,
        t.intro,
        t.label,
        t.button,
        t.examples,
        t.folder,
        t.folder_note,
        t.zip,
        t.zip_note,
        t.no_script,
        t.note,
    )
}

fn meme(p: &Page, num: &str) -> String {
    let mut h = String::new();
    open_section(&mut h, "meme");
    section_head(&mut h, num, p.labels.pitch, p.meme.title, p.meme.intro);
    h.push_str("      <div class=\"compare\">\n        <div class=\"compare-head\"><span>");
    h.push_str(p.meme.col_meme);
    h.push_str("</span><span>");
    h.push_str(p.meme.col_real);
    h.push_str("</span></div>\n        <ul class=\"compare-rows\">\n");
    for (meme, real) in p.meme.rows {
        h.push_str(&format!(
            "          <li><span class=\"meme-cell\">{meme}</span><span class=\"real-cell\">{real}</span></li>\n"
        ));
    }
    h.push_str("        </ul>\n      </div>\n");
    close_section(&mut h);
    h
}

fn tour(p: &Page, num: &str) -> String {
    let mut h = String::new();
    open_section(&mut h, "tour");
    section_head(&mut h, num, p.labels.tour, p.tour.title, p.tour.intro);
    h.push_str("      <div class=\"tour\">\n        <div class=\"tabbar\" role=\"tablist\" aria-label=\"cargo riir\">\n");
    for (i, tab) in p.tour.tabs.iter().enumerate() {
        h.push_str(&format!(
            "          <button class=\"tab{}\" type=\"button\" role=\"tab\" id=\"tab-{}\" aria-controls=\"panel-{}\" aria-selected=\"{}\" tabindex=\"{}\">{}</button>\n",
            if i == 0 { " on" } else { "" },
            tab.id,
            tab.id,
            if i == 0 { "true" } else { "false" },
            if i == 0 { "0" } else { "-1" },
            tab.label
        ));
    }
    h.push_str("        </div>\n        <div class=\"panels\">\n");
    for (i, tab) in p.tour.tabs.iter().enumerate() {
        h.push_str(&panel(p, tab, i == 0));
    }
    h.push_str("        </div>\n      </div>\n      <p class=\"footnote\">");
    h.push_str(p.tour.footnote);
    h.push_str("</p>\n");
    close_section(&mut h);
    h
}

fn panel(p: &Page, tab: &Tab, active: bool) -> String {
    let command = command_of(tab.lines);
    let mut h = format!(
        "          <section class=\"panel{}\" role=\"tabpanel\" id=\"panel-{}\" aria-labelledby=\"tab-{}\" tabindex=\"0\">",
        if active { " on" } else { "" },
        tab.id,
        tab.id,
    );
    h.push_str("            <div class=\"term\">\n              <div class=\"term-bar\">\n                <span class=\"dots\" aria-hidden=\"true\"><i></i><i></i><i></i></span>\n                <span class=\"term-title\">");
    h.push_str(&term_title(tab.label));
    h.push_str(
        "</span>\n                <button class=\"copy copy-term\" type=\"button\" data-copy=\"",
    );
    h.push_str(&escape(&command));
    h.push_str("\" data-copied=\"");
    h.push_str(&escape(p.hero.copied));
    h.push_str("\">");
    h.push_str(p.hero.copy);
    h.push_str("</button>\n              </div>\n              <pre class=\"term-body\">");
    for line in tab.lines {
        h.push_str(&term_line(line));
        h.push('\n');
    }
    h.push_str("</pre>\n            </div>\n            <p class=\"panel-caption\">");
    h.push_str(tab.caption);
    h.push_str("</p>\n          </section>\n");
    h
}

/// `cargo riir diff ✓` for a subcommand tab, the plain label (a file name) otherwise.
fn term_title(label: &str) -> String {
    const SUBCOMMANDS: [&str; 6] = ["scan", "plan", "crates", "diff", "audit", "status"];
    let first = label.split(' ').next().unwrap_or_default();
    if SUBCOMMANDS.contains(&first) {
        format!("cargo riir {label}")
    } else {
        label.to_string()
    }
}

/// Every command in a transcript, with its continuation lines and without the `$ ` prompt,
/// so that what the copy button puts on the clipboard runs as pasted.
fn command_of(lines: &[&str]) -> String {
    let mut out: Vec<&str> = Vec::new();
    let mut continued = false;
    for line in lines {
        if let Some(command) = line.strip_prefix("$ ") {
            out.push(command);
        } else if continued {
            out.push(line);
        } else {
            continue;
        }
        continued = line.ends_with('\\');
    }
    out.join("\n")
}

fn term_line(line: &str) -> String {
    let class = line_class(line);
    if class == "mixed"
        && let Some(i) = line.find('✗')
    {
        return format!(
            "<span class=\"ln\"><span class=\"ok\">{}</span><span class=\"bad\">{}</span></span>",
            escape(&line[..i]),
            escape(&line[i..])
        );
    }
    if class == "cmd" {
        let rest = line.strip_prefix("$ ").unwrap_or(line);
        return format!(
            "<span class=\"ln cmd\"><span class=\"p\">$</span> {}</span>",
            escape(rest)
        );
    }
    if class.is_empty() {
        format!("<span class=\"ln\">{}</span>", escape(line))
    } else {
        format!("<span class=\"ln {class}\">{}</span>", escape(line))
    }
}

fn line_class(line: &str) -> &'static str {
    let t = line.trim_start();
    if line.starts_with("$ ") {
        "cmd"
    } else if t.starts_with("🦀 ") {
        "head"
    } else if t.starts_with('✓') {
        if t.contains('✗') { "mixed" } else { "ok" }
    } else if t.starts_with('✗') {
        "bad"
    } else if t.starts_with("! ") {
        "warn"
    } else if t.starts_with("+ ") {
        "ok"
    } else if t.starts_with("− ") {
        "bad"
    } else if t.starts_with('→') {
        "arrow"
    } else if t.starts_with("Hotspots:") || t.starts_with("When (UTC)") {
        "label"
    } else if t.starts_with(['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█']) {
        "score"
    } else if t.starts_with("# ") || t.starts_with("recorded in ") {
        "dim"
    } else if t.starts_with("Parity broke") || t.starts_with("Never fully matched") {
        "bad"
    } else if t.starts_with('•') || t.starts_with('(') || t.starts_with("Next:") {
        "dim"
    } else if line.contains("Crab score")
        || line.contains("Crab purity")
        || line.contains("BLAZINGLY")
    {
        "score"
    } else if line.contains("PLEASE DON'T") {
        "bad"
    } else if line.contains("ALREADY RUST") {
        "ok"
    } else if t.starts_with('⏱') {
        "time"
    } else {
        ""
    }
}

fn verdicts(p: &Page, num: &str) -> String {
    let mut h = String::new();
    open_section(&mut h, "verdicts");
    section_head(
        &mut h,
        num,
        p.labels.verdicts,
        p.verdicts.title,
        p.verdicts.intro,
    );
    h.push_str("      <div class=\"tiers\">\n");
    for tier in p.verdicts.tiers {
        h.push_str(&tier_card(tier));
    }
    h.push_str("      </div>\n      <p class=\"footnote\">");
    h.push_str(p.verdicts.note);
    h.push_str("</p>\n");
    close_section(&mut h);
    h
}

fn tier_card(tier: &Tier) -> String {
    format!(
        "        <article class=\"tier {}\">\n          <span class=\"range\">{}</span>\n          <h3>{}</h3>\n          <p>{}</p>\n        </article>\n",
        tier.tone, tier.range, tier.name, tier.desc
    )
}

fn tribunal(p: &Page, num: &str) -> String {
    let mut h = String::new();
    open_section(&mut h, "tribunal");
    section_head(
        &mut h,
        num,
        p.labels.tribunal,
        p.tribunal.title,
        p.tribunal.intro,
    );
    h.push_str("      <div class=\"table-wrap\">\n        <table class=\"tribunal\">\n          <thead><tr>");
    for head in [
        p.tribunal.defendant,
        p.tribunal.charge,
        p.tribunal.code,
        p.tribunal.verdict,
    ] {
        h.push_str(&format!("<th scope=\"col\">{head}</th>"));
    }
    h.push_str("</tr></thead>\n          <tbody>\n");
    for row in content::shared::TRIBUNAL {
        h.push_str(&format!(
            "            <tr><td class=\"defendant\">{}</td><td><a href=\"{}/issues/{}\" rel=\"noopener\">#{}</a></td><td class=\"mono\">{}</td><td class=\"verdict {}\"><span class=\"pill\">{}</span><span class=\"score\">{}</span></td></tr>\n",
            row.name,
            content::TRIBUNAL_REPO,
            row.issue,
            row.issue,
            row.code,
            row.tone,
            row.verdict,
            row.score
        ));
    }
    h.push_str("          </tbody>\n        </table>\n      </div>\n");
    h.push_str("      <h3 class=\"subhead\">");
    h.push_str(p.tribunal.findings_title);
    h.push_str("</h3>\n      <ul class=\"findings\">\n");
    for finding in p.tribunal.findings {
        h.push_str(&format!("        <li>{finding}</li>\n"));
    }
    h.push_str("      </ul>\n      <p class=\"outro\">");
    h.push_str(p.tribunal.outro);
    h.push_str("</p>\n");
    close_section(&mut h);
    h
}

fn method(p: &Page, num: &str) -> String {
    let mut h = String::new();
    open_section(&mut h, "method");
    section_head(&mut h, num, p.labels.method, p.method.title, p.method.intro);
    h.push_str("      <h3 class=\"subhead\">");
    h.push_str(p.method.flow_title);
    h.push_str("</h3>\n      <ol class=\"flow\">\n");
    for step in p.method.flow {
        h.push_str(&format!("        <li>{step}</li>\n"));
    }
    h.push_str("      </ol>\n      <h3 class=\"subhead\">");
    h.push_str(p.method.rules_title);
    h.push_str("</h3>\n      <ol class=\"rules\">\n");
    for (title, body) in p.method.rules {
        h.push_str(&format!("        <li><h4>{title}</h4><p>{body}</p></li>\n"));
    }
    h.push_str("      </ol>\n");
    close_section(&mut h);
    h
}

fn install(p: &Page, num: &str) -> String {
    let mut h = String::new();
    open_section(&mut h, "install");
    section_head(
        &mut h,
        num,
        p.labels.install,
        p.install.title,
        p.install.intro,
    );
    h.push_str("      <div class=\"cards\">\n");
    for card in p.install.cards {
        h.push_str(&install_card(p, card));
    }
    h.push_str("      </div>\n");
    close_section(&mut h);
    h
}

fn install_card(p: &Page, card: &Card) -> String {
    let mut h = String::from("        <article class=\"card\">\n          <span class=\"tag\">");
    h.push_str(card.tag);
    h.push_str("</span>\n          <h3>");
    h.push_str(card.title);
    h.push_str("</h3>\n          <p>");
    h.push_str(card.body);
    h.push_str("</p>\n          <div class=\"code\">\n            <pre>");
    h.push_str(&escape(card.code));
    h.push_str("</pre>\n            <button class=\"copy\" type=\"button\" data-copy=\"");
    h.push_str(&escape(card.code));
    h.push_str("\" data-copied=\"");
    h.push_str(&escape(p.hero.copied));
    h.push_str("\">");
    h.push_str(p.hero.copy);
    h.push_str("</button>\n          </div>\n          <p class=\"note\">");
    h.push_str(card.note);
    h.push_str("</p>\n        </article>\n");
    h
}

fn languages(p: &Page, num: &str) -> String {
    let mut h = String::new();
    open_section(&mut h, "languages");
    section_head(
        &mut h,
        num,
        p.labels.languages,
        p.languages.title,
        p.languages.intro,
    );
    h.push_str("      <div class=\"table-wrap\">\n        <table class=\"languages\">\n          <thead><tr>");
    for head in [p.languages.from, p.languages.bridge, p.languages.skill] {
        h.push_str(&format!("<th scope=\"col\">{head}</th>"));
    }
    h.push_str("</tr></thead>\n          <tbody>\n");
    for row in p.languages.rows {
        h.push_str(&format!(
            "            <tr><td class=\"from\">{}</td><td>{}</td><td class=\"mono\">{}</td></tr>\n",
            row.from, row.bridge, row.skill
        ));
    }
    h.push_str("          </tbody>\n        </table>\n      </div>\n");
    close_section(&mut h);
    h
}

fn faq(p: &Page, num: &str) -> String {
    let mut h = String::new();
    open_section(&mut h, "faq");
    section_head(&mut h, num, p.labels.faq, p.faq.title, p.faq.intro);
    h.push_str("      <div class=\"faq\">\n");
    for (question, answer) in p.faq.items {
        h.push_str(&format!(
            "        <details><summary><span>{question}</span></summary><div class=\"answer\"><p>{answer}</p></div></details>\n"
        ));
    }
    h.push_str("      </div>\n");
    close_section(&mut h);
    h
}

fn closing(p: &Page) -> String {
    format!(
        "<section class=\"closing\">\n  <div class=\"wrap closing-inner\">\n    <h2>{} <span class=\"accent\">{}</span></h2>\n    <div class=\"install-line\">\n      <code>{}</code>\n      <button class=\"copy\" type=\"button\" data-copy=\"{}\" data-copied=\"{}\">{}</button>\n    </div>\n    <div class=\"cta-row\">\n      <a class=\"btn primary\" href=\"#install\">{}</a>\n      <a class=\"btn ghost\" href=\"{}\" rel=\"noopener\">{} <span aria-hidden=\"true\">↗</span></a>\n    </div>\n  </div>\n</section>\n",
        p.hero.title_a,
        p.hero.title_b,
        escape(content::NPM_CMD),
        escape(content::NPM_CMD),
        escape(p.hero.copied),
        p.hero.copy,
        p.hero.cta_primary,
        content::GITHUB,
        p.hero.github
    )
}

fn footer(p: &Page, prefix: &str) -> String {
    let mut h = String::from(
        "<footer class=\"site-footer\">\n  <div class=\"wrap footer-grid\">\n    <div class=\"footer-brand\">\n      <img src=\"",
    );
    h.push_str(prefix);
    h.push_str("assets/icon.svg\" alt=\"\" width=\"40\" height=\"40\">\n      <p class=\"footer-tagline\">");
    h.push_str(p.footer.tagline);
    h.push_str("</p>\n      <p class=\"footer-built\">");
    h.push_str(p.footer.built);
    h.push_str("</p>\n    </div>\n    <nav class=\"footer-col\" aria-label=\"");
    h.push_str(&escape(p.footer.project));
    h.push_str("\">\n      <h2>");
    h.push_str(p.footer.project);
    h.push_str("</h2>\n");
    for (href, label) in [
        (content::GITHUB.to_string(), "GitHub".to_string()),
        (
            format!("{}/blob/main/README.md", content::GITHUB),
            "README".to_string(),
        ),
        (content::CHANGELOG.to_string(), "CHANGELOG".to_string()),
        (content::LLMS.to_string(), "llms.txt".to_string()),
    ] {
        h.push_str(&format!(
            "      <a href=\"{href}\" rel=\"noopener\">{label}</a>\n"
        ));
    }
    h.push_str("    </nav>\n    <nav class=\"footer-col\" aria-label=\"");
    h.push_str(&escape(p.footer.resources));
    h.push_str("\">\n      <h2>");
    h.push_str(p.footer.resources);
    h.push_str("</h2>\n");
    for (href, label) in [
        (content::CRATE_MAP.to_string(), "Crate map".to_string()),
        (content::RELEASES.to_string(), "Releases".to_string()),
        (content::SKILLS_SH.to_string(), "skills.sh".to_string()),
        (
            content::AGENT_SKILLS.to_string(),
            "Agent Skills".to_string(),
        ),
        (content::LICENSE.to_string(), "MIT".to_string()),
    ] {
        h.push_str(&format!(
            "      <a href=\"{href}\" rel=\"noopener\">{label}</a>\n"
        ));
    }
    h.push_str("    </nav>\n  </div>\n  <div class=\"wrap footer-bottom\">\n    <p>");
    h.push_str(p.footer.disclaimer);
    h.push_str("</p>\n    <a class=\"to-top\" href=\"#top\">");
    h.push_str(p.nav.top);
    h.push_str(" <span aria-hidden=\"true\">↑</span></a>\n  </div>\n</footer>\n");
    h
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            '\n' => out.push_str("\\n"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_SCRATCH: AtomicUsize = AtomicUsize::new(0);

    fn scratch(name: &str) -> PathBuf {
        let n = NEXT_SCRATCH.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("riir-site-{name}-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn assets() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("repo root")
            .join("assets")
    }

    fn build_sample() -> (PathBuf, usize) {
        let out = scratch("build");
        let files = build(&out, &assets(), None, "https://example.test/riir/").expect("build");
        (out, files)
    }

    #[test]
    fn the_site_has_every_script_that_the_page_imports() {
        for (name, script) in TRY {
            for import in script.split("from \"./").skip(1) {
                let wanted = import.split('"').next().unwrap();
                assert!(
                    TRY.iter().any(|(file, _)| *file == wanted),
                    "{name} imports {wanted}, which the site does not have"
                );
            }
        }
    }

    #[test]
    fn writes_every_page_and_asset() {
        let (out, files) = build_sample();
        assert_eq!(files, 16);
        for page in content::PAGES {
            let html = fs::read_to_string(out.join(page.dir).join("index.html")).expect("page");
            assert!(html.contains(&format!("<html lang=\"{}\">", page.html_lang)));
            assert!(html.contains(&format!(
                "<link rel=\"canonical\" href=\"https://example.test/riir/{}\">",
                page.dir
            )));
            assert!(html.contains("<h1>"), "{}: no headline", page.code);
            assert!(
                !html.contains("{{"),
                "{}: unrendered placeholder",
                page.code
            );
            assert!(html.contains(&format!("hreflang=\"{}\"", page.html_lang)));
        }
        for asset in ASSETS.iter().copied().chain(["style.css", "app.js"]) {
            assert!(out.join("assets").join(asset).exists(), "{asset} missing");
        }
        assert!(out.join("sitemap.xml").exists());
        assert!(out.join("robots.txt").exists());
        assert!(out.join(".nojekyll").exists());
        fs::remove_dir_all(&out).ok();
    }

    #[test]
    fn languages_link_to_each_other() {
        let (out, _) = build_sample();
        let en = fs::read_to_string(out.join("index.html")).expect("en");
        let es = fs::read_to_string(out.join("es/index.html")).expect("es");
        let zh = fs::read_to_string(out.join("zh-CN/index.html")).expect("zh");
        assert!(en.contains("href=\"es/index.html\""));
        assert!(en.contains("href=\"zh-CN/index.html\""));
        assert!(es.contains("href=\"../index.html\""));
        assert!(zh.contains("href=\"../es/index.html\""));
        assert!(es.contains("<link rel=\"stylesheet\" href=\"../assets/style.css\">"));
        assert!(en.contains("<link rel=\"stylesheet\" href=\"assets/style.css\">"));
        fs::remove_dir_all(&out).ok();
    }

    #[test]
    fn transcripts_are_visible_without_javascript() {
        let (out, _) = build_sample();
        let html = fs::read_to_string(out.join("index.html")).expect("en");
        assert_eq!(
            html.matches("role=\"tabpanel\"").count(),
            content::EN.tour.tabs.len()
        );
        assert!(
            !html.contains("tabindex=\"0\" hidden"),
            "inactive panels must stay visible without JavaScript"
        );
        let css = fs::read_to_string(out.join("assets/style.css")).expect("css");
        assert!(css.contains(".js .panel:not(.on)"));
        fs::remove_dir_all(&out).ok();
    }

    #[test]
    fn interface_labels_are_localized() {
        let (out, _) = build_sample();
        for page in content::PAGES {
            let html = fs::read_to_string(out.join(page.dir).join("index.html")).expect("page");
            assert!(
                html.contains(&format!("aria-label=\"{}\"", page.nav.main_nav)),
                "{}",
                page.code
            );
            assert!(
                html.contains(&format!(
                    "aria-label=\"{}\" data-label-open=\"{}\" data-label-closed=\"{}\"",
                    page.nav.menu, page.nav.close_menu, page.nav.menu
                )),
                "{}",
                page.code
            );
        }
        fs::remove_dir_all(&out).ok();
    }

    #[test]
    fn shared_transcripts_land_on_every_page() {
        let (out, _) = build_sample();
        for page in content::PAGES {
            let html = fs::read_to_string(out.join(page.dir).join("index.html")).expect("page");
            assert!(html.contains("Crab score: 95/100"), "{}", page.code);
            assert!(
                html.contains("Blazingly fast and blazingly wrong"),
                "{}",
                page.code
            );
            assert_eq!(html.matches("class=\"tier ").count(), 6, "{}", page.code);
            assert_eq!(
                html.matches("<tr><td class=\"defendant\">").count(),
                content::shared::TRIBUNAL.len()
            );
        }
        fs::remove_dir_all(&out).ok();
    }

    #[test]
    fn pages_share_tabs_and_load_nothing_from_outside() {
        let (out, _) = build_sample();
        for page in content::PAGES {
            let html = fs::read_to_string(out.join(page.dir).join("index.html")).expect("page");
            assert_eq!(html.matches("role=\"tab\"").count(), 12, "{}", page.code);
            for id in ["steps", "options", "guard", "json"] {
                assert!(
                    html.contains(&format!("id=\"tab-{id}\"")),
                    "{} {id}",
                    page.code
                );
            }
            // The first screen says what the tool does, and what it does not.
            assert!(html.contains(page.hero.lede), "{}", page.code);
            // Fonts, scripts and styles all come from the site itself.
            for tag in ["<script src=\"http", "rel=\"stylesheet\" href=\"http"] {
                assert!(!html.contains(tag), "{} {tag}", page.code);
            }
        }
        fs::remove_dir_all(&out).ok();
    }

    #[test]
    fn nothing_claims_a_proof_of_equivalence() {
        // `diff` compares the inputs that were run: that is evidence, not a proof.
        let banned = [
            "prove the port",
            "proves the Rust port",
            "probar que el port",
            "prueba que el port",
            "证明移植版",
            "证明 Rust 版本",
        ];
        for page in crate::content::PAGES {
            for text in [page.description, page.hero.lede] {
                for phrase in banned {
                    assert!(!text.contains(phrase), "{}: {phrase}", page.code);
                }
            }
        }
    }

    #[test]
    fn phones_keep_the_menu_and_the_copy_button_usable() {
        let (out, _) = build_sample();
        let css = fs::read_to_string(out.join("assets/style.css")).expect("css");
        // Without JavaScript the toggle never shows, so the links must stay visible.
        assert!(css.contains(".js .site-nav {\n    display: none;"));
        assert!(css.contains("flex-direction: column-reverse;"));
        fs::remove_dir_all(&out).ok();
    }

    #[test]
    fn phones_get_a_layout_that_fits() {
        let (out, _) = build_sample();
        let html = fs::read_to_string(out.join("index.html")).expect("en");
        // Inline code in a question stays inside the question, not a column of its own.
        assert!(html.contains("<summary><span>Does <code>cargo riir</code>"));
        assert!(html.contains("<h2>Have you considered <span class=\"accent\">"));
        let css = fs::read_to_string(out.join("assets/style.css")).expect("css");
        // A plain `1fr` track grows to its widest command and pushes the page sideways.
        assert!(
            !css.contains("grid-template-columns: 1fr;"),
            "use minmax(0, 1fr)"
        );
        assert!(css.contains(".tribunal tr {\n    grid-template-columns"));
        fs::remove_dir_all(&out).ok();
    }

    #[test]
    fn a_scan_is_announced_and_keeps_the_focus() {
        let (out, _) = build_sample();
        for page in content::PAGES {
            let html = fs::read_to_string(out.join(page.dir).join("index.html")).expect("page");
            // A live region is only heard if it is there, and shown, before it gets its text.
            assert!(html.contains("<p class=\"try-say\" role=\"status\"></p>"));
            // The progress changes with each file: it is not one.
            assert!(html.contains("<div class=\"try-status\" hidden></div>"));
            assert!(html.contains("&quot;started&quot;:"), "{}", page.code);
        }
        let (_, script) = TRY[0];
        // A button that gets `disabled` loses the focus.
        assert!(!script.contains(".disabled = "));
        fs::remove_dir_all(&out).ok();
    }

    #[test]
    fn phones_see_the_way_to_try_it_first() {
        let (out, _) = build_sample();
        let css = fs::read_to_string(out.join("assets/style.css")).expect("css");
        // The long paragraph goes after the buttons there.
        assert!(css.contains(".hero-copy > .body {\n    order: 1;"));
        fs::remove_dir_all(&out).ok();
    }

    #[test]
    fn terminal_text_is_escaped() {
        let line = term_line("$ echo <script>alert(1)</script> & \"x\"");
        assert!(line.contains("&lt;script&gt;"), "{line}");
        assert!(!line.contains("<script>"), "{line}");
        assert!(line.contains("class=\"p\">$</span>"));
    }

    #[test]
    fn lines_are_classified_for_colour() {
        assert_eq!(line_class("$ cargo riir scan ."), "cmd");
        assert_eq!(line_class("  ✓ 45 match   ✗ 0 differ"), "mixed");
        assert_eq!(line_class("  ✗ tests/parity/x.txt"), "bad");
        assert_eq!(line_class("   + 98% of the code is C"), "ok");
        assert_eq!(line_class("   − Large (22,606 lines)"), "bad");
        assert_eq!(
            line_class("  Crab score: 84/100 🦀🦀🦀 BLAZINGLY JUSTIFIED"),
            "score"
        );
        assert_eq!(line_class("  Next: cargo riir plan"), "dim");
        assert_eq!(line_class("# Parity contract for this port."), "dim");
        assert_eq!(line_class("  Parity broke at d8e7eb4"), "bad");
        assert_eq!(line_class("  ██▄▃  47/47 → 12/47 match"), "score");
        assert_eq!(line_class(""), "");
    }

    #[test]
    fn copy_text_is_the_command_only() {
        assert_eq!(command_of(&["$ ls", "🦀 out"]), "ls");
        assert_eq!(
            command_of(&["$ cargo riir diff --old 'x' \\", "    --new 'y'", "🦀 out"]),
            "cargo riir diff --old 'x' \\\n    --new 'y'"
        );
        assert_eq!(
            command_of(&["$ cat riir.toml", "[diff]", "$ cargo riir diff", "🦀 out"]),
            "cat riir.toml\ncargo riir diff"
        );
        assert_eq!(term_title("diff ✓"), "cargo riir diff ✓");
        assert_eq!(term_title("riir.toml"), "riir.toml");
    }

    #[test]
    fn escaping_covers_markup_and_json() {
        assert_eq!(
            escape("<a href=\"x\">&</a>"),
            "&lt;a href=&quot;x&quot;&gt;&amp;&lt;/a&gt;"
        );
        assert_eq!(json_escape("a \"b\" <c>"), "a \\\"b\\\" \\u003cc\\u003e");
    }
}

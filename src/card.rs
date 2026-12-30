//! Shareable SVG card and badge, rendered locally: no image service, no network.

use crate::scan::ScanReport;
use crate::ui::thousands;

/// The crab from `assets/icon.svg`.
const CRAB: &str = include_str!("../assets/icon.svg");

pub struct Card<'a> {
    pub project: &'a str,
    /// "Crab score" or "Crab purity".
    pub label: &'a str,
    pub score: u8,
    pub title: &'a str,
    pub facts: Vec<String>,
}

impl<'a> Card<'a> {
    pub fn of_scan(report: &'a ScanReport) -> Self {
        let v = &report.verdict;
        let lines = format!("{} lines of code", thousands(report.total_code));
        let reasons = v.pros.iter().chain(&v.cons).map(|reason| {
            // The headline of each reason; the advice after it does not fit.
            reason
                .split([':', '.'])
                .next()
                .unwrap_or(reason)
                .to_string()
        });
        Card {
            project: &report.project,
            label: "Crab score",
            score: v.score,
            title: &v.title,
            facts: std::iter::once(lines).chain(reasons).collect(),
        }
    }
}

fn escape(s: &str) -> String {
    s.chars()
        // XML 1.0 has no way to carry most control characters.
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '&' => "&amp;".to_string(),
            '<' => "&lt;".to_string(),
            '>' => "&gt;".to_string(),
            '"' => "&quot;".to_string(),
            c => c.to_string(),
        })
        .collect()
}

fn clip(s: &str, max: usize) -> String {
    if s.chars().count() > max {
        format!("{}…", s.chars().take(max - 1).collect::<String>())
    } else {
        s.to_string()
    }
}

/// The verdict without its emoji, which many SVG renderers draw as boxes.
fn plain(title: &str) -> String {
    title
        .chars()
        .filter(char::is_ascii)
        .collect::<String>()
        .trim()
        .to_string()
}

fn color(score: u8) -> &'static str {
    match score {
        70.. => "#2ea043",
        40..70 => "#d29922",
        _ => "#cf222e",
    }
}

pub fn card(c: &Card) -> String {
    let facts: String = c
        .facts
        .iter()
        .take(3)
        .enumerate()
        .map(|(i, fact)| {
            format!(
                "<text x=\"48\" y=\"{}\" font-size=\"20\" fill=\"#9da7b3\">{}</text>\n",
                272 + i * 34,
                escape(&clip(fact, 58))
            )
        })
        .collect();
    let crab = CRAB.replacen(
        "width=\"512\" height=\"512\"",
        "x=\"600\" y=\"40\" width=\"160\" height=\"160\"",
        1,
    );
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="800" height="420" viewBox="0 0 800 420" font-family="ui-sans-serif, system-ui, Segoe UI, Helvetica, Arial, sans-serif">
<rect width="800" height="420" rx="20" fill="#0f1117"/>
<text x="48" y="68" font-size="30" font-weight="700" fill="#ffffff">{project}</text>
<text x="48" y="100" font-size="18" fill="#9da7b3">{label}</text>
<text x="48" y="184" font-size="84" font-weight="800" fill="{color}">{score}<tspan font-size="32" fill="#9da7b3">/100</tspan></text>
<text x="48" y="228" font-size="28" font-weight="700" fill="#f74c00">{title}</text>
{facts}<text x="48" y="392" font-size="16" fill="#6e7681">cargo riir · github.com/luckberonne/rewrite-it-in-rust</text>
{crab}</svg>
"##,
        project = escape(&clip(c.project, 32)),
        label = escape(c.label),
        color = color(c.score),
        score = c.score,
        title = escape(&plain(c.title)),
    )
}

/// A flat two-part badge, like the ones at the top of a README.
pub fn badge(label: &str, score: u8, title: &str) -> String {
    let value = format!("{score} · {}", plain(title));
    flat(label, &value, color(score), None)
}

/// The same with any text. `about` is what a reader sees on it, or hears.
pub fn flat(label: &str, value: &str, color: &str, about: Option<&str>) -> String {
    let about = about.map_or(String::new(), |a| format!("<title>{}</title>\n", escape(a)));
    let width = |s: &str| s.chars().count() * 7 + 16;
    let (left, right) = (width(label), width(value));
    let total = left + right;
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{total}" height="20" role="img" aria-label="{label}: {value}" font-family="Verdana, DejaVu Sans, sans-serif" font-size="11">
{about}<rect width="{left}" height="20" fill="#555"/>
<rect x="{left}" width="{right}" height="20" fill="{color}"/>
<g fill="#fff" text-anchor="middle">
<text x="{lx}" y="14">{label}</text>
<text x="{rx}" y="14">{value}</text>
</g>
</svg>
"##,
        label = escape(label),
        value = escape(value),
        lx = left / 2,
        rx = left + right / 2,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_project_names() {
        let svg = card(&Card {
            project: "<script>&\"\u{1}",
            label: "Crab score",
            score: 84,
            title: "🦀🦀🦀 BLAZINGLY JUSTIFIED",
            facts: vec!["a < b".to_string()],
        });
        assert!(svg.contains("&lt;script&gt;&amp;&quot;<"));
        assert!(svg.contains(">BLAZINGLY JUSTIFIED<") && svg.contains("a &lt; b"));
        assert!(!svg.contains("<script>"));
        assert!(badge("crab score", 30, "🛑 PLEASE DON'T").contains("30 · PLEASE DON'T"));
    }
}

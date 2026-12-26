//! `cargo riir diff --grow`: both programs on inputs that get longer.
//!
//! A gate that passes says nothing about inputs longer than its own: a port can answer a page and
//! take minutes, or fail, on one very long line. So the inputs of the contract are repeated, with
//! and without line ends, and so is every sign found in them, up to 512 KiB. What counts is a
//! time of the port that grows faster than the input when that of the original does not, and an
//! answer that differs.

use super::cases::{FINDINGS, accept_for, build_cases, replay_path, write_whole};
use super::exec::at;
use super::files::fresh_temp_dir;
use super::fuzz_args::case_toml;
use super::{CaseResult, CaseSpec, DiffOptions, Known, Selection, run, select};
use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Seconds, when nobody says how many.
pub const BUDGET: &str = "120";

/// Each one is eight times the one before: linear work takes 8 times longer, quadratic work 64.
const SIZES: [usize; 3] = [8 * 1024, 64 * 1024, 512 * 1024];
/// What the start of a program takes is measured on this much.
const TINY: usize = 256;
const STARTS: usize = 3;
/// Between linear and quadratic, on a logarithmic scale.
const FASTER_THAN_THE_INPUT: f64 = 24.0;
/// Below this, starting a process and the rest of the machine weigh more than the work.
const LEAST_MS: f64 = 100.0;
const NOISE_MS: f64 = 5.0;
/// Of a corpus file, what is repeated or read for signs.
const SEED: usize = 64 * 1024;
/// Signs tried, the ones in most inputs first.
const SIGNS: usize = 24;
/// Inputs kept on disk: up to 512 KiB each.
const SAVED: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GrowthKind {
    /// The time of the port grows faster than the input, and that of the original does not.
    Grows,
    /// The port goes over the time limit where the original takes less than half of it.
    TimedOut,
    /// The answers differ.
    Differs,
}

#[derive(Debug, Serialize)]
pub struct GrowthFinding {
    pub kind: GrowthKind,
    /// The case that the arguments and the variables come from.
    pub case: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub args: String,
    /// What the input is made of.
    pub input: String,
    pub bytes: usize,
    pub old_ms: f64,
    pub new_ms: f64,
    /// Times that the input grew by to get here, and that the time of the port did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub growth: Option<(f64, f64)>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved: Option<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct Growth {
    /// Combinations of a case's arguments and a kind of input that ran up to the longest one, or
    /// until something stopped them.
    pub tried: usize,
    /// Those that the time did not allow.
    pub not_tried: usize,
    /// Cases left out: without an input, with steps or with an accepted difference.
    pub cases_left_out: usize,
    /// Stopped because the original went over the time limit, or both over the same one.
    pub limited: usize,
    /// The port is at least twice as slow, without its time growing faster than the original's.
    pub slower: Vec<String>,
    pub findings: Vec<GrowthFinding>,
}

/// An input that can be as long as asked.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Shape {
    name: String,
    unit: Vec<u8>,
}

impl Shape {
    fn of(&self, size: usize) -> Vec<u8> {
        self.unit.iter().copied().cycle().take(size).collect()
    }
}

/// Cases that differ only in their input.
struct Variant<'a> {
    case: &'a CaseSpec,
    seeds: Vec<Vec<u8>>,
}

pub fn grow(opts: &DiffOptions, budget: Duration) -> Result<Growth> {
    if opts.old_recorded.is_some() {
        bail!("--grow runs the original on new inputs, and a recording has none: add --run-old");
    }
    let (specs, _) = select::pick(build_cases(opts)?, opts)?;
    let mut out = Growth::default();
    let variants = variants(opts, &specs, &mut out)?;
    if variants.is_empty() {
        bail!(
            "--grow makes long inputs out of those of the cases, and no case has any: give --inputs, or `input` or `stdin` to a [[diff.case]]"
        );
    }
    let mut lab = Lab {
        opts: DiffOptions {
            inputs: Vec::new(),
            accept: Vec::new(),
            known: Known::default(),
            select: Selection::default(),
            // The clock is judged here, on the time that each program took.
            timeout_factor: None,
            fuzz: 0,
            runs: 1,
            jobs: 1,
            ..opts.clone()
        },
        out,
    };
    lab.agree(&variants)?;
    // One kind of input under every case's arguments, then the next: when the time runs out, no
    // case was left without any.
    let shapes: Vec<Vec<Shape>> = variants.iter().map(|v| shapes(&v.seeds)).collect();
    let most = shapes.iter().map(Vec::len).max().unwrap_or(0);
    let start = Instant::now();
    let mut starts: Vec<Option<(f64, f64)>> = vec![None; variants.len()];
    for n in 0..most {
        for (v, variant) in variants.iter().enumerate() {
            let Some(shape) = shapes[v].get(n) else {
                continue;
            };
            if start.elapsed() >= budget && lab.out.tried > 0 {
                lab.out.not_tried += 1;
                continue;
            }
            let base = match starts[v] {
                Some(base) => base,
                None => {
                    // The first start of a program reads it from disk.
                    let mut quickest = (f64::MAX, f64::MAX);
                    for _ in 0..STARTS {
                        let ran = lab.run(variant.case, &shapes[v][0], TINY)?;
                        quickest = (quickest.0.min(ran.old_ms), quickest.1.min(ran.new_ms));
                    }
                    *starts[v].insert(quickest)
                }
            };
            lab.climb(variant.case, shape, base)?;
            lab.out.tried += 1;
        }
    }
    Ok(lab.out)
}

fn variants<'a>(
    opts: &DiffOptions,
    specs: &'a [CaseSpec],
    out: &mut Growth,
) -> Result<Vec<Variant<'a>>> {
    let mut all: Vec<Variant<'a>> = Vec::new();
    for case in specs {
        let path = case.input.as_ref().or(case.stdin.as_ref());
        let left_out = !case.steps.is_empty() || accept_for(opts, &case.name).is_some();
        let Some(path) = path.filter(|_| !left_out) else {
            out.cases_left_out += 1;
            continue;
        };
        let full = at(opts.dir.as_deref(), path);
        let mut seed =
            std::fs::read(&full).with_context(|| format!("cannot read {}", full.display()))?;
        seed.truncate(SEED);
        match all.iter_mut().find(|v| alike(v.case, case)) {
            Some(variant) => variant.seeds.push(seed),
            None => all.push(Variant {
                case,
                seeds: vec![seed],
            }),
        }
    }
    Ok(all)
}

/// The same run but for the bytes of the input. The extension counts: programs look at it.
fn alike(a: &CaseSpec, b: &CaseSpec) -> bool {
    let ext = |c: &CaseSpec| {
        let path = c.input.as_ref().or(c.stdin.as_ref());
        path.and_then(|p| Some(p.extension()?.to_os_string()))
    };
    // With both, the file that stays the same is part of the run.
    let other = |c: &CaseSpec| c.input.as_ref().and(c.stdin.clone());
    a.args == b.args
        && a.env == b.env
        && a.unset == b.unset
        && a.input.is_some() == b.input.is_some()
        && other(a) == other(b)
        && ext(a) == ext(b)
        && a.timeout == b.timeout
        && a.fixture == b.fixture
        && a.before == b.before
}

/// The longest input repeated, the same on one line, and every sign: alone, and between letters.
fn shapes(seeds: &[Vec<u8>]) -> Vec<Shape> {
    let mut all = Vec::new();
    if let Some(longest) = seeds
        .iter()
        .max_by_key(|s| s.len())
        .filter(|s| !s.is_empty())
    {
        all.push(Shape {
            name: "an input repeated".to_string(),
            unit: longest.clone(),
        });
        let flat: Vec<u8> = longest
            .iter()
            .filter(|b| **b != b'\r')
            .map(|b| if *b == b'\n' { b' ' } else { *b })
            .collect();
        if flat != *longest && !flat.is_empty() {
            all.push(Shape {
                name: "an input repeated on one line".to_string(),
                unit: flat,
            });
        }
    }
    let mut signs: BTreeMap<u8, usize> = BTreeMap::from([(b' ', 0), (b'\n', 0)]);
    for seed in seeds {
        let mut here = seed.clone();
        here.sort_unstable();
        here.dedup();
        for b in here {
            if b.is_ascii_punctuation() || b.is_ascii_whitespace() {
                *signs.entry(b).or_default() += 1;
            }
        }
    }
    let mut signs: Vec<(u8, usize)> = signs.into_iter().collect();
    signs.sort_by_key(|(b, n)| (std::cmp::Reverse(*n), *b));
    all.push(Shape {
        name: "`a` repeated".to_string(),
        unit: b"a".to_vec(),
    });
    for (b, _) in signs.into_iter().take(SIGNS) {
        for unit in [vec![b], vec![b, b'a']] {
            all.push(Shape {
                name: format!("`{}` repeated", unit.escape_ascii()),
                unit,
            });
        }
    }
    all
}

/// How many times longer the work took, the start of the program apart.
fn growth(base: f64, before: f64, now: f64) -> f64 {
    (now - base) / (before - base).max(NOISE_MS)
}

fn too_fast(base: f64, before: f64, now: f64) -> bool {
    now - base >= LEAST_MS && growth(base, before, now) >= FASTER_THAN_THE_INPUT
}

fn much_slower(old: f64, new: f64) -> bool {
    new >= old * 2.0 && new - old >= LEAST_MS
}

struct Lab {
    opts: DiffOptions,
    out: Growth,
}

/// What a longer input showed.
enum Seen {
    Nothing,
    /// A limit of the original, so longer inputs say nothing either.
    Limit,
    Slower,
    Found(GrowthKind),
}

impl Lab {
    /// What differs on the cases as they are would differ on every longer input too.
    fn agree(&self, variants: &[Variant]) -> Result<()> {
        let mut opts = self.opts.clone();
        opts.cases = variants.iter().map(|v| v.case.clone()).collect();
        let report = run(&opts)?;
        let differs = |c: &&CaseResult| {
            !c.ok && c.limit.is_none() && c.failure.as_ref().is_none_or(|f| f.of_the_port)
        };
        if let Some(case) = report.cases.iter().find(differs) {
            bail!(
                "case `{}` differs already ({}): run `cargo riir diff` and correct that first, or choose other cases with --case",
                case.input,
                case.problems.first().map_or("", String::as_str)
            );
        }
        Ok(())
    }

    /// Both programs, once, on an input of this shape and size.
    fn run(&self, case: &CaseSpec, shape: &Shape, size: usize) -> Result<CaseResult> {
        let scratch = fresh_temp_dir()?;
        let file = scratch.0.join(file_name(case, "grow"));
        std::fs::write(&file, shape.of(size))
            .with_context(|| format!("cannot write {}", file.display()))?;
        let mut opts = self.opts.clone();
        opts.cases = vec![with_input(case, file)];
        let report = run(&opts)?;
        let Some(ran) = report.cases.into_iter().find(|c| c.input == case.name) else {
            bail!("case `{}` did not run", case.name);
        };
        if ran.failure.as_ref().is_some_and(|f| f.could_not_run) {
            bail!("case `{}`: {}", case.name, ran.problems.join("; "));
        }
        Ok(ran)
    }

    /// From the shortest input to the longest, until something shows.
    fn climb(&mut self, case: &CaseSpec, shape: &Shape, base: (f64, f64)) -> Result<()> {
        let mut before: Option<CaseResult> = None;
        for size in SIZES {
            let mut ran = self.run(case, shape, size)?;
            let mut seen = self.look(case, base, before.as_ref(), &ran);
            if matches!(seen, Seen::Found(_) | Seen::Slower) {
                // Once is not a measurement: the shorter times of two runs count, those of the
                // input before too, since a slow one there hides the growth.
                if let (Some(b), Some(n)) = (&mut before, SIZES.iter().position(|s| *s == size)) {
                    let again = self.run(case, shape, SIZES[n - 1])?;
                    b.old_ms = b.old_ms.min(again.old_ms);
                    b.new_ms = b.new_ms.min(again.new_ms);
                }
                let again = self.run(case, shape, size)?;
                if ran.ok == again.ok {
                    ran.old_ms = ran.old_ms.min(again.old_ms);
                    ran.new_ms = ran.new_ms.min(again.new_ms);
                } else {
                    ran = again;
                }
                seen = self.look(case, base, before.as_ref(), &ran);
            }
            match seen {
                Seen::Nothing => {}
                Seen::Limit => {
                    self.out.limited += 1;
                    return Ok(());
                }
                // Longer inputs may still show that it is more than a constant.
                Seen::Slower if size < SIZES[SIZES.len() - 1] => {}
                Seen::Slower => self.out.slower.push(format!(
                    "{}, {}: {:.0} ms → {:.0} ms",
                    shape.name,
                    label(case),
                    ran.old_ms,
                    ran.new_ms
                )),
                Seen::Found(kind) => {
                    let growth = before
                        .as_ref()
                        .filter(|_| kind == GrowthKind::Grows)
                        .map(|b| (8.0, growth(base.1, b.new_ms, ran.new_ms)));
                    self.found(case, shape, size, (kind, growth), ran);
                    return Ok(());
                }
            }
            before = Some(ran);
        }
        Ok(())
    }

    fn look(
        &self,
        case: &CaseSpec,
        base: (f64, f64),
        before: Option<&CaseResult>,
        ran: &CaseResult,
    ) -> Seen {
        let limit = case.timeout.unwrap_or(self.opts.timeout).as_secs_f64() * 1000.0;
        if ran.limit.is_some() || ran.old_ms >= limit {
            return Seen::Limit;
        }
        if ran.new_ms >= limit {
            return if ran.old_ms * 2.0 < limit {
                Seen::Found(GrowthKind::TimedOut)
            } else {
                Seen::Limit
            };
        }
        // Two programs that refuse an input without a word agree, even if a contract made of
        // nothing else would prove nothing.
        if !ran.ok && ran.failure.as_ref().is_none_or(|f| f.of_the_port) {
            return Seen::Found(GrowthKind::Differs);
        }
        let grows = |base: f64, time: fn(&CaseResult) -> f64| {
            before.is_some_and(|b| too_fast(base, time(b), time(ran)))
        };
        if grows(base.1, |c| c.new_ms) && !grows(base.0, |c| c.old_ms) {
            return Seen::Found(GrowthKind::Grows);
        }
        if much_slower(ran.old_ms, ran.new_ms) {
            return Seen::Slower;
        }
        Seen::Nothing
    }

    fn found(
        &mut self,
        case: &CaseSpec,
        shape: &Shape,
        size: usize,
        (kind, growth): (GrowthKind, Option<(f64, f64)>),
        ran: CaseResult,
    ) {
        let n = self.out.findings.len() + 1;
        let saved = (n <= SAVED).then(|| self.save(case, n, &shape.of(size)));
        self.out.findings.push(GrowthFinding {
            kind,
            case: case.name.clone(),
            args: case.args.clone(),
            input: shape.name.clone(),
            bytes: size,
            old_ms: ran.old_ms,
            new_ms: ran.new_ms,
            growth,
            problems: match kind {
                GrowthKind::Differs => ran.problems,
                _ => Vec::new(),
            },
            saved: saved.flatten(),
        });
    }

    /// Keep the input, and next to it the case that runs it again, like the findings of `--fuzz`.
    fn save(&self, case: &CaseSpec, n: usize, data: &[u8]) -> Option<String> {
        let rel = Path::new(FINDINGS).join(file_name(case, &format!("grow-{n}")));
        let dir = self.opts.dir.as_deref();
        write_whole(&at(dir, &rel), data)?;
        let path = rel.display().to_string().replace('\\', "/");
        let text = case_toml(case, &format!("grow:{n}"), &path, &case.args, &case.env);
        write_whole(&at(dir, &replay_path(&rel)), text.as_bytes())?;
        Some(path)
    }
}

/// The case by its arguments, which are what sets it apart here, or by its name.
fn label(case: &CaseSpec) -> String {
    if case.args.is_empty() {
        "no arguments".to_string()
    } else {
        format!("arguments `{}`", case.args)
    }
}

fn file_name(case: &CaseSpec, stem: &str) -> String {
    let source = case.input.as_deref().or(case.stdin.as_deref());
    match source.and_then(Path::extension) {
        Some(ext) => format!("{stem}.{}", ext.to_string_lossy()),
        None => stem.to_string(),
    }
}

fn with_input(case: &CaseSpec, file: PathBuf) -> CaseSpec {
    let mut case = case.clone();
    if case.input.is_some() {
        case.input = Some(file);
    } else {
        case.stdin = Some(file);
    }
    case
}

impl GrowthFinding {
    pub fn text(&self) -> String {
        let args = match self.args.as_str() {
            "" => String::new(),
            args => format!(", arguments `{args}`"),
        };
        let what = match (self.kind, self.growth) {
            (GrowthKind::Grows, Some((input, time))) => format!(
                "the port takes {time:.0} times longer on an input {input:.0} times longer ({:.0} ms; the original {:.0} ms, and it does not grow like that)",
                self.new_ms, self.old_ms
            ),
            (GrowthKind::Differs, _) => format!(
                "the answers differ: {}",
                self.problems.first().map_or("", String::as_str)
            ),
            _ => format!(
                "the port goes over the time limit ({:.0} ms; the original takes {:.0} ms)",
                self.new_ms, self.old_ms
            ),
        };
        format!("{}, {} KiB{args}: {what}", self.input, self.bytes / 1024)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quadratic_is_told_from_linear() {
        // Quadratic, and linear with a slow start.
        assert!(too_fast(30.0, 64.0, 2_200.0));
        assert!(!too_fast(30.0, 130.0, 830.0));
        // n log n.
        assert!(!too_fast(0.0, 100.0, 960.0));
        // Too quick to say.
        assert!(!too_fast(2.0, 2.0, 90.0));
        assert!(!too_fast(2.0, 2.1, 110.0));
    }

    #[test]
    fn shapes_come_from_the_inputs() {
        let all = shapes(&[b"x_y\nz\n".to_vec(), b"_".to_vec()]);
        let names: Vec<&str> = all.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "an input repeated",
                "an input repeated on one line",
                "`a` repeated",
                "`_` repeated",
                "`_a` repeated",
                "`\\n` repeated",
                "`\\na` repeated",
                "` ` repeated",
                "` a` repeated",
            ]
        );
        assert_eq!(all[1].of(8), b"x_y z x_");
        // Nothing but empty inputs still has the letters and the blanks.
        assert_eq!(shapes(&[Vec::new()]).len(), 5);
    }
}

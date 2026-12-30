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
use super::never_ran;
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
/// Work that grows with the power 4/3 of the input. Linear work with a cache that overflows, or with
/// a logarithm, stays below.
const FASTER_THAN_THE_INPUT: f64 = 16.0;
/// How much more than the original's: two programs with the same algorithm grow alike.
const MORE_THAN_THE_ORIGINAL: f64 = 1.5;
/// Below this, starting a process and the rest of the machine weigh more than the work.
const LEAST_MS: f64 = 100.0;
const NOISE_MS: f64 = 5.0;
/// Work of the original from which its own growth is believed.
const OLD_LEAST_MS: f64 = 20.0;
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
    /// The port goes over the time limit and the original does not.
    TimedOut,
    /// The answers differ.
    Differs,
    /// The answers differed in one of two runs.
    Unstable,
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
    /// Stopped before the longest input, with nothing compared there: the original went over a
    /// limit, or what a program wrote could not be read.
    pub not_compared: usize,
    /// Both programs refused the input without printing anything, so they agree on little.
    pub silent: usize,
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

/// Which file of the case gets longer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Input,
    Stdin,
}

impl Role {
    fn file(self, case: &CaseSpec) -> Option<&PathBuf> {
        match self {
            Role::Input => case.input.as_ref(),
            Role::Stdin => case.stdin.as_ref(),
        }
    }
}

/// Cases that differ only in the file that gets longer.
struct Variant<'a> {
    case: &'a CaseSpec,
    role: Role,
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
            broken_output: Vec::new(),
            fuzz: 0,
            runs: 1,
            jobs: 1,
            ..opts.clone()
        },
        out,
    };
    lab.agree(&specs, opts)?;
    // One kind of input under every case's arguments, then the next: when the time runs out, no
    // case was left without any.
    let signs = signs(variants.iter().flat_map(|v| &v.seeds));
    let shapes: Vec<Vec<Shape>> = variants.iter().map(|v| shapes(&v.seeds, &signs)).collect();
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
                        let ran = lab.run(variant, &shapes[v][0], TINY)?.case;
                        quickest = (quickest.0.min(ran.old_ms), quickest.1.min(ran.new_ms));
                    }
                    *starts[v].insert(quickest)
                }
            };
            lab.climb(variant, shape, base)?;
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
        let roles = [Role::Input, Role::Stdin].map(|role| Some((role, role.file(case)?)));
        if left_out(opts, case) || roles.iter().all(Option::is_none) {
            out.cases_left_out += 1;
            continue;
        }
        for (role, path) in roles.into_iter().flatten() {
            let full = at(opts.dir.as_deref(), path);
            let mut seed =
                std::fs::read(&full).with_context(|| format!("cannot read {}", full.display()))?;
            seed.truncate(SEED);
            match all
                .iter_mut()
                .find(|v| v.role == role && alike(v.case, case, role))
            {
                Some(variant) => variant.seeds.push(seed),
                None => all.push(Variant {
                    case,
                    role,
                    seeds: vec![seed],
                }),
            }
        }
    }
    Ok(all)
}

fn left_out(opts: &DiffOptions, case: &CaseSpec) -> bool {
    !case.steps.is_empty() || accept_for(opts, &case.name).is_some()
}

/// The same run but for the bytes of that file. Its extension counts: programs look at it.
fn alike(a: &CaseSpec, b: &CaseSpec, role: Role) -> bool {
    let ext = |c: &CaseSpec| Some(role.file(c)?.extension()?.to_os_string());
    let other = |c: &CaseSpec| match role {
        Role::Input => c.stdin.clone(),
        Role::Stdin => c.input.clone(),
    };
    a.args == b.args
        && a.env == b.env
        && a.unset == b.unset
        && other(a) == other(b)
        && ext(a) == ext(b)
        && a.timeout == b.timeout
        && a.fixture == b.fixture
        && a.before == b.before
}

/// The signs found in any input of the contract, the ones in most inputs first.
fn signs<'a>(seeds: impl Iterator<Item = &'a Vec<u8>>) -> Vec<u8> {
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
    signs.into_iter().map(|(b, _)| b).take(SIGNS).collect()
}

/// The longest input repeated, the same on one line, and every sign: alone, and between letters.
fn shapes(seeds: &[Vec<u8>], signs: &[u8]) -> Vec<Shape> {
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
    all.push(Shape {
        name: "`a` repeated".to_string(),
        unit: b"a".to_vec(),
    });
    for &b in signs {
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

/// Start of the program, the input before and this one, in milliseconds.
type Times = (f64, f64, f64);

/// The time of the port grows faster than the input, and more than that of the original.
fn grows(old: Times, new: Times) -> bool {
    let work = |t: Times| t.2 - t.0;
    let (old_growth, new_growth) = (growth(old.0, old.1, old.2), growth(new.0, new.1, new.2));
    if work(new) < LEAST_MS || new_growth < FASTER_THAN_THE_INPUT {
        return false;
    }
    // The original takes about as long, and too little to know how it grows.
    if work(old) < LEAST_MS && work(new) < work(old) * 2.0 {
        return false;
    }
    work(old) < OLD_LEAST_MS || new_growth >= old_growth * MORE_THAN_THE_ORIGINAL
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
    /// Nothing was compared, and longer inputs won't be either.
    NotCompared,
    Slower,
    Found(GrowthKind),
}

/// One run of both programs.
struct Ran {
    case: CaseResult,
    /// Both refused the input and printed nothing.
    silent: bool,
}

impl Ran {
    fn quickest(&mut self, other: &Ran) {
        self.case.old_ms = self.case.old_ms.min(other.case.old_ms);
        self.case.new_ms = self.case.new_ms.min(other.case.new_ms);
    }
}

impl Lab {
    /// What differs on the cases as they are would differ on every longer input too.
    fn agree(&self, specs: &[CaseSpec], accept: &DiffOptions) -> Result<()> {
        let mut opts = self.opts.clone();
        opts.cases = specs
            .iter()
            .filter(|c| !left_out(accept, c) && (c.input.is_some() || c.stdin.is_some()))
            .cloned()
            .collect();
        let report = run(&opts)?;
        if let Some(text) = never_ran::text(&report.never_ran) {
            bail!("{text}");
        }
        // Inputs that both refuse without a word: what the longer ones give says it at the end.
        if report.nothing_compared {
            return Ok(());
        }
        if let Some(case) = report.cases.iter().find(|c| !c.ok) {
            bail!(
                "case `{}` does not match as it is ({}): run `cargo riir diff` and correct that first, or choose other cases with --case",
                case.input,
                case.problems.first().map_or("", String::as_str)
            );
        }
        Ok(())
    }

    /// Both programs, once, on an input of this shape and size.
    fn run(&self, variant: &Variant, shape: &Shape, size: usize) -> Result<Ran> {
        let case = variant.case;
        let scratch = fresh_temp_dir()?;
        let file = scratch.0.join(file_name(variant, "grow"));
        std::fs::write(&file, shape.of(size))
            .with_context(|| format!("cannot write {}", file.display()))?;
        let mut opts = self.opts.clone();
        opts.cases = vec![with_file(variant, file)];
        let report = run(&opts)?;
        let nothing = report.nothing_compared;
        let Some(ran) = report.cases.into_iter().find(|c| c.input == case.name) else {
            bail!("case `{}` did not run", case.name);
        };
        if ran.failure.as_ref().is_some_and(|f| f.could_not_run) {
            bail!("case `{}`: {}", case.name, ran.problems.join("; "));
        }
        let of_the_run = ran.failure.as_ref().is_some_and(|f| !f.of_the_port);
        Ok(Ran {
            silent: nothing && of_the_run,
            case: ran,
        })
    }

    /// From the shortest input to the longest, until something shows.
    fn climb(&mut self, variant: &Variant, shape: &Shape, base: (f64, f64)) -> Result<()> {
        let mut before: Option<Ran> = None;
        let mut silent = false;
        for (n, size) in SIZES.into_iter().enumerate() {
            let mut ran = self.run(variant, shape, size)?;
            let mut seen = self.look(variant.case, base, before.as_ref(), &ran);
            if matches!(seen, Seen::Found(_) | Seen::Slower) {
                // Once is not a measurement: the shorter times of two runs count, those of the
                // input before too, since a slow one there hides the growth.
                if let Some(b) = &mut before {
                    let again = self.run(variant, shape, SIZES[n - 1])?;
                    if again.case.ok != b.case.ok {
                        let ran = if again.case.ok {
                            b.case.clone()
                        } else {
                            again.case
                        };
                        let kind = (GrowthKind::Unstable, None);
                        self.found(variant, shape, SIZES[n - 1], kind, ran);
                        return Ok(());
                    }
                    b.quickest(&again);
                }
                let again = self.run(variant, shape, size)?;
                if ran.case.ok == again.case.ok {
                    ran.quickest(&again);
                    seen = self.look(variant.case, base, before.as_ref(), &ran);
                } else {
                    // The run that failed says how, and it may never fail again.
                    if ran.case.ok {
                        ran = again;
                    }
                    seen = Seen::Found(GrowthKind::Unstable);
                }
            }
            silent = ran.silent;
            match seen {
                Seen::Nothing => {}
                Seen::NotCompared => {
                    self.out.not_compared += 1;
                    return Ok(());
                }
                // Longer inputs may still show that it is more than a constant.
                Seen::Slower if n + 1 < SIZES.len() => {}
                Seen::Slower => self.out.slower.push(format!(
                    "{}, {}: {:.0} ms → {:.0} ms",
                    shape.name,
                    label(variant.case),
                    ran.case.old_ms,
                    ran.case.new_ms
                )),
                Seen::Found(kind) => {
                    let growth = before
                        .as_ref()
                        .filter(|_| kind == GrowthKind::Grows)
                        .map(|b| (8.0, growth(base.1, b.case.new_ms, ran.case.new_ms)));
                    self.found(variant, shape, size, (kind, growth), ran.case);
                    return Ok(());
                }
            }
            before = Some(ran);
        }
        self.out.silent += usize::from(silent);
        Ok(())
    }

    fn look(&self, case: &CaseSpec, base: (f64, f64), before: Option<&Ran>, ran: &Ran) -> Seen {
        let limit = case.timeout.unwrap_or(self.opts.timeout).as_secs_f64() * 1000.0;
        let (now, silent) = (&ran.case, ran.silent);
        if now.limit.is_some() || now.old_ms >= limit {
            return Seen::NotCompared;
        }
        if now.new_ms >= limit {
            return Seen::Found(GrowthKind::TimedOut);
        }
        if !now.ok && !silent {
            // A file that can't be read is not the port's.
            return match &now.failure {
                Some(f) if !f.of_the_port => Seen::NotCompared,
                _ => Seen::Found(GrowthKind::Differs),
            };
        }
        if let Some(b) = before.map(|b| &b.case)
            && grows(
                (base.0, b.old_ms, now.old_ms),
                (base.1, b.new_ms, now.new_ms),
            )
        {
            return Seen::Found(GrowthKind::Grows);
        }
        if much_slower(now.old_ms, now.new_ms) {
            return Seen::Slower;
        }
        Seen::Nothing
    }

    fn found(
        &mut self,
        variant: &Variant,
        shape: &Shape,
        size: usize,
        (kind, growth): (GrowthKind, Option<(f64, f64)>),
        ran: CaseResult,
    ) {
        let case = variant.case;
        let keep = self.out.findings.len() < SAVED;
        let saved = keep.then(|| self.save(variant, &shape.of(size)));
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
                GrowthKind::Differs | GrowthKind::Unstable => ran.problems,
                _ => Vec::new(),
            },
            saved: saved.flatten(),
        });
    }

    /// Keep the input, and next to it the case that runs it again, like the findings of `--fuzz`.
    /// The name comes from what they hold: a later run never writes something else over them.
    fn save(&self, variant: &Variant, data: &[u8]) -> Option<String> {
        let case = variant.case;
        let mut all = format!(
            "{:?}",
            (
                (&case.args, &case.env, &case.unset, case.timeout),
                (&case.input, &case.stdin, &case.fixture, &case.before),
                variant.role == Role::Stdin,
            )
        )
        .into_bytes();
        all.extend_from_slice(data);
        let id = &crate::sha256::sha256(&all)[..8];
        let rel = Path::new(FINDINGS).join(file_name(variant, &format!("grow-{id}")));
        let dir = self.opts.dir.as_deref();
        write_whole(&at(dir, &rel), data)?;
        let path = rel.display().to_string().replace('\\', "/");
        let mut spec = case.clone();
        // With both, `case_toml` writes the other file as it is.
        let main = match (variant.role, &case.input) {
            (Role::Stdin, Some(input)) => {
                spec.stdin = Some(PathBuf::from(&path));
                input.display().to_string().replace('\\', "/")
            }
            _ => path.clone(),
        };
        let text = case_toml(&spec, &format!("grow:{id}"), &main, &case.args, &case.env);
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

fn file_name(variant: &Variant, stem: &str) -> String {
    let source = variant.role.file(variant.case);
    match source.and_then(|p| p.extension()) {
        Some(ext) => format!("{stem}.{}", ext.to_string_lossy()),
        None => stem.to_string(),
    }
}

fn with_file(variant: &Variant, file: PathBuf) -> CaseSpec {
    let mut case = variant.case.clone();
    match variant.role {
        Role::Input => case.input = Some(file),
        Role::Stdin => case.stdin = Some(file),
    }
    case
}

impl Growth {
    /// Something was left without comparing: finding nothing is no pass.
    pub fn incomplete(&self) -> bool {
        self.not_tried > 0 || self.not_compared > 0 || self.silent == self.tried
    }
}

impl GrowthFinding {
    pub fn text(&self) -> String {
        let args = match self.args.as_str() {
            "" => String::new(),
            args => format!(", arguments `{args}`"),
        };
        let what = match (self.kind, self.growth) {
            (GrowthKind::Grows, Some((input, time))) => format!(
                "the port takes {time:.0} times longer on an input {input:.0} times longer ({:.0} ms; the original takes {:.0} ms, and grows less)",
                self.new_ms, self.old_ms
            ),
            (GrowthKind::Differs, _) => format!(
                "the answers differ: {}",
                self.problems.first().map_or("", String::as_str)
            ),
            (GrowthKind::Unstable, _) => format!(
                "the answers differed in one of two runs: {}",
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
    fn growth_is_compared_with_the_original() {
        let flat = (4.0, 4.0, 5.0);
        // Quadratic, and the power 1.5.
        assert!(grows(flat, (30.0, 64.0, 2_200.0)));
        assert!(grows(flat, (2.0, 91.0, 2_005.0)));
        // Linear with a slow start, and n log n.
        assert!(!grows(flat, (30.0, 130.0, 830.0)));
        assert!(!grows(flat, (0.0, 100.0, 960.0)));
        // Too quick to say.
        assert!(!grows(flat, (2.0, 2.0, 90.0)));
        // The same algorithm, also when the original stays under what is judged.
        assert!(!grows((5.0, 40.0, 2_200.0), (5.0, 60.0, 3_600.0)));
        assert!(!grows((4.0, 5.0, 85.0), (4.0, 6.0, 130.0)));
        // A slow start of the original is not work.
        assert!(grows((504.0, 515.0, 594.0), (4.0, 18.0, 904.0)));
        // Faster than a slow original, but not for long.
        assert!(grows((50.0, 300.0, 2_050.0), (2.0, 10.0, 600.0)));
    }

    #[test]
    fn shapes_come_from_the_inputs() {
        let seeds = [b"x_y\nz\n".to_vec(), b"_".to_vec()];
        let all = shapes(&seeds, &signs(seeds.iter()));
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
        assert_eq!(shapes(&[Vec::new()], &signs([].iter())).len(), 5);
    }
}

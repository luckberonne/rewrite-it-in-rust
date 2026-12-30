//! The run itself: build the cases, run both programs on each, judge and collect.

use super::speed::{judge, median};
use super::*;

fn never_written(output: &files::Output<'_>) -> CaseResult {
    CaseResult {
        failure: Some(Failure::of_the_run(
            "a file under comparison is never written",
        )),
        ..CaseResult::failing("[diff.files]".to_string(), vec![output.never_written()])
    }
}

pub fn run(opts: &DiffOptions) -> Result<DiffReport> {
    let recording = recorded::open(opts)?;
    let old_recorded = recording.as_ref().map(|r| r.report(opts));
    let opts = &*recording
        .as_ref()
        .map_or(Cow::Borrowed(opts), |r| r.options(opts));
    if let Some(it) = quoted_placeholder(&opts.old).or_else(|| quoted_placeholder(&opts.new)) {
        bail!("don't put quotes around {it}: the path is already passed safely quoted");
    }
    let _interrupted = reaper::Session::start();
    let specs = build_cases(opts)?;
    if let Some(recording) = &recording {
        recording.check(opts, &specs)?;
    }
    let (mut specs, mut left_out) = select::pick(specs, opts)?;
    let corpus = specs.len();
    let fuzzed = if opts.fuzz > 0 {
        Some(fuzz_cases(opts, &specs)?)
    } else {
        None
    };
    if let Some(f) = &fuzzed {
        specs.extend(f.cases.iter().map(|c| c.0.clone()));
    }
    let plan = Plan::new(opts, &specs);
    let mut coverage = Coverage::measure(opts, &specs, specs.len() - corpus);
    let mut cases: Vec<CaseResult> = Vec::with_capacity(specs.len());
    // Per case: what to report if it turns out that no case compared anything.
    let mut silent: Vec<Option<(Vec<String>, Judged)>> = Vec::with_capacity(specs.len());
    // Per case: the original failed without output, so a difference there shows nothing either.
    let mut mute: Vec<bool> = Vec::with_capacity(specs.len());
    let mut quiet = Vec::with_capacity(specs.len());
    let mut printed = false;
    let mut masks = Vec::new();
    let files = Files::new(opts, &specs)?;
    let sizes = Sizes::of(opts, &specs);
    let watch = Watch::new(opts, &specs[..corpus]);
    let mut summary = FilesSummary::default();
    // What the contract compares and no case has written so far.
    let mut unwritten = files.outputs();
    let mut evidence = Collector::new(opts, files.compares());
    let mut unused = Unused::new(opts);
    let mut notes = Notes::new(opts);
    let (mut old_total, mut new_total) = (Duration::ZERO, Duration::ZERO);
    let runs = opts.runs.max(1);
    let mut rounds = vec![(Duration::ZERO, Duration::ZERO); runs];
    let mut timed = 0;
    let mut failures = Failures::default();
    let mut watching = never_ran::Watching::default();
    let mut slower_cases = Vec::new();
    let mut broken_output = broken_output::Candidate::default();

    let seed_of = |index: usize| {
        fuzzed
            .as_ref()
            .and_then(|f| f.cases.get(index.checked_sub(corpus)?))
            .map(|c| c.1.as_str())
    };
    // Only this runs at the same time as other cases.
    let work = |index: usize| {
        let case = &specs[index];
        let own = opts.for_case(seed_of(index).unwrap_or(&case.name));
        let runs = if index >= corpus { 1 } else { runs };
        run_case(case, index, runs, &own, &files, recording.as_ref())
    };
    let mut rechecked = Vec::new();
    run_ordered(&plan, work, CaseRun::doubtful, |index, ran, again| {
        let case = &specs[index];
        // Generated cases run once: they are there to find differences, and would skew the speed
        // with odd inputs.
        let generated = index >= corpus;
        let seed = seed_of(index);
        let covered_as = seed.unwrap_or(&case.name);
        let own = opts.for_case(covered_as);
        let opts = &*own;
        if again {
            rechecked.push(case.name.clone());
        }
        let (old, new, times) = (&ran.old, &ran.new, &ran.times);
        let old_time = median(times.iter().map(|t| t.0).collect());
        let new_time = median(times.iter().map(|t| t.1).collect());
        if ran.complete && !generated && plan.alone(index) {
            timed += 1;
            old_total += old_time;
            new_total += new_time;
            rounds.truncate(times.len());
            for (total, t) in rounds.iter_mut().zip(times) {
                total.0 += t.0;
                total.1 += t.1;
            }
            if recording.is_none() && time::much_slower(times) {
                slower_cases.push(SlowerCase {
                    input: case.name.clone(),
                    old_ms: old_time.as_secs_f64() * 1000.0,
                    new_ms: new_time.as_secs_f64() * 1000.0,
                    ratio: new_time.as_secs_f64() / old_time.as_secs_f64(),
                });
            }
        }

        watching.saw(&ran);
        let written = files.judge(&ran, opts);
        summary.compared += written.compared;
        summary.cases += usize::from(written.compared > 0);
        summary.ignored += written.ignored;
        if old.files.edits_input() || new.files.edits_input() {
            summary.edited_inputs += 1;
            evidence.compares_files();
        }
        unwritten.retain(|output| !files.wrote(&[&old.files, &new.files], output));
        let (problems, first_diff) = compare::problems(&ran, &written, opts);
        let limit = limits::both(old, new);
        let ok = problems.is_empty() && limit.is_none();
        // The made-up arguments of a generated case are variables in `case.args`.
        let limit_args = limit
            .as_ref()
            .map(|_| match fuzzed.as_ref().filter(|_| generated) {
                Some(f) => f.replay(index - corpus, None).0,
                None => case.args.clone(),
            })
            .filter(|args| !args.is_empty());
        let problems = match &limit {
            Some(limit) => vec![format!(
                "both programs hit the same limit ({limit}): not compared{}",
                limits::with(limit_args.as_deref())
            )],
            None => problems,
        };
        let names = (case.name.as_str(), covered_as);
        for (stream, old, new) in compare::printed(&ran, opts) {
            unused.saw((covered_as, stream), &old);
            unused.saw((covered_as, stream), &new);
            notes.saw(names, stream, "old", &old);
            notes.saw(names, stream, "new", &new);
        }
        if unused.any_left() || !notes.idle() {
            written.each_text(|who, file, text| {
                unused.saw((covered_as, &file_output(&file.show())), text);
                if opts.files.ignored(file, false).is_none() {
                    notes.saw(names, &file_output(&file.show()), who, text);
                }
            });
        }
        if ok {
            let shown = compare::printed(&ran, opts);
            let streams: Vec<(&[u8], &[u8])> = shown
                .iter()
                .map(|(_, old, new)| (&old[..], &new[..]))
                .collect();
            evidence.matched(&case.name, &streams, Some(&written), seed);
        }
        if ok && !generated {
            broken_output.saw(index, case, &ran);
        }
        // An accepted difference says nothing about the cases that match.
        printed |= ok && !(leaves_nothing(old, opts) && leaves_nothing(new, opts));
        quiet.push(if ok {
            quiet::look(&case.name, old, new, opts)
        } else {
            None
        });
        let fuzz = fuzzed.as_ref().filter(|_| generated).map(|f| {
            let (_, from, ops, data) = &f.cases[index - corpus];
            FuzzCase {
                from: from.clone(),
                mutations: ops.clone(),
                args: f.shown_args(index - corpus, None),
                invalid_args: f.invalid_args(index - corpus),
                input_id: known::input_id(case, data),
                ..FuzzCase::default()
            }
        });
        // A match on nothing may turn out to be a difference: see `nothing_compared`.
        let nothing = if ok {
            silent_failure(old, new, opts)
        } else {
            None
        };
        mute.push(old.code != Some(0) && leaves_nothing(old, opts));
        let judged = if limit.is_some() || ok && nothing.is_none() {
            Judged::default()
        } else {
            accept::judge(&case.name, &ran, &written, opts)
        };
        let failure = Failure::of(&ran, &written, opts)
            .filter(|_| judged.accepted.is_none() && limit.is_none());
        let id = fuzz.as_ref().map(|f| f.input_id.as_str());
        let known = failure.as_ref().and_then(|failure| {
            let name = clean(&case.name);
            opts.known.covers(id.unwrap_or(&name), failure)
        });
        if let Some(f) = fuzzed.as_ref().filter(|_| generated)
            && judged.accepted.is_none()
            && known.is_none()
            && limit.is_none()
            && let Some(signature) = Signature::of(&ran, &written, opts)
        {
            let failure = findings::Failure {
                i: index - corpus,
                signature,
                took: (old_time, new_time),
            };
            failures.add(opts, f, failure, watching.waiting());
        }
        let stderr_diff = compare::stderr_left_out(&ran, opts);
        // What a shell says of a command it can't run names it: no matter of how the port is called.
        let both_ran = [old, new]
            .iter()
            .all(|r| Ending::of(r) != Ending::NotStarted);
        let named = both_ran
            && limit.is_none()
            && (!ok || stderr_diff.is_some())
            && written.diffs.is_empty();
        let by_name = if named {
            NameOnly::of(by_name::of_case(&ran, opts))
        } else {
            None
        };
        if judged.accepted.is_none() && limit.is_none() {
            masks.extend(ran.masks.iter().cloned());
        }
        let mut result = CaseResult {
            input: case.name.clone(),
            ok: true,
            accepted: None,
            difference: None,
            pinned: false,
            failure,
            known,
            limit,
            limit_args,
            problems,
            unstable: !ran.changes.is_empty(),
            only_exit_code: quiet.last().is_some_and(Option::is_some),
            first_diff,
            files: written.diffs,
            stderr_diff,
            by_name,
            old_ms: old_time.as_secs_f64() * 1000.0,
            new_ms: new_time.as_secs_f64() * 1000.0,
            fuzz,
            own_path: opts
                .self_check
                .then(|| own_path::of(&opts.old, old, opts))
                .flatten(),
            warned: opts
                .self_check
                .then(|| own_path::warned(old, case, opts))
                .flatten(),
            crash: traceback::of(old, opts).map(|crash| traceback::Crash {
                replay: (!generated).then(|| traceback::replay_line(&opts.old, case)),
                ..crash
            }),
        };
        if !ok {
            let problems = std::mem::take(&mut result.problems);
            result.fail(problems, judged);
            silent.push(None);
        } else {
            silent.push(nothing.map(|problems| (problems, judged)));
        }
        cases.push(result);
        !(opts.select.fail_fast && cases.last().is_some_and(CaseResult::fails))
    });
    let ran = cases.len();
    left_out.extend(specs.iter().take(corpus).skip(ran).map(|c| c.name.clone()));
    let generated_left = specs.len() - ran.max(corpus);
    let partial = Partial::new(opts, ran, left_out, generated_left, ran < specs.len());

    let never_ran = watching.finish(opts, partial.is_some());
    if let Some(f) = &fuzzed {
        let generated = cases.get_mut(corpus..).unwrap_or_default();
        // With a program that never ran, no input says anything: none is kept.
        failures.settle(opts, f, generated, never_ran.is_empty());
        findings::keep_limited(opts, f, generated);
        if opts.self_check {
            findings::keep_crash(opts, f, generated);
        }
    }

    // Nothing failed, and nothing was compared either: not one match has an output behind it.
    let nothing_compared = cases.iter().any(|c| c.ok)
        && cases
            .iter()
            .zip(silent.iter().zip(&mute))
            .all(|(c, (quiet, mute))| {
                if c.ok {
                    quiet.is_some()
                } else {
                    c.accepted.is_some() || *mute && opts.known.lets_pass(c)
                }
            });
    if nothing_compared {
        for (c, quiet) in cases.iter_mut().zip(silent) {
            // An entry that covers a match on nothing holds in a partial run too.
            let keep = |(_, judged): &(Vec<String>, Judged)| {
                partial.is_none() || judged.accepted.is_some()
            };
            if let Some((problems, judged)) = quiet.filter(keep) {
                c.fail(problems, judged);
                c.failure = Some(Failure::of_the_run("both programs fail without output"));
            }
        }
    }
    groups::name_failures(&mut cases);
    let known_failures =
        known::settle(opts, &mut cases, partial.as_ref(), nothing_compared, &sizes);

    let asked = !opts.broken_output.is_empty() && !opts.self_check && never_ran.is_empty();
    let (broken_output, broken_cases) = match asked {
        true if partial.is_some() => (Some(BrokenOutput::left_out()), Vec::new()),
        true => {
            let (tried, failing) = broken_output.run(opts, &specs)?;
            (Some(tried), failing)
        }
        false => (None, Vec::new()),
    };
    // What did not run, on this system or this time, says nothing about its entry.
    let not_tried = |name: &str| {
        let tried = broken_output.iter().flat_map(|b| &b.tried);
        [Broken::Closed, Broken::Full]
            .iter()
            .any(|how| how.case() == name)
            && !tried.into_iter().any(|how| how.case() == name)
    };

    // An accepted difference that is gone, or that names no case, is a contract out of date.
    // Nothing is known about the cases that did not run.
    let not_run: HashSet<String> = partial
        .iter()
        .flat_map(|p| p.names.iter().map(|n| clean(n)))
        .collect();
    let stale_accepts = opts
        .accept
        .iter()
        .filter(|a| !not_run.contains(&clean(&a.case)) && !not_tried(&a.case))
        .filter_map(|a| {
            match cases
                .iter()
                .chain(&broken_cases)
                .find(|c| clean(&c.input) == clean(&a.case))
            {
                None if a.case.starts_with(broken_output::NAME) => Some(format!(
                    "`{}`: no longer differs, remove the accept entry",
                    a.case
                )),
                None => Some(format!("`{}`: no case has this name", a.case)),
                Some(c) if c.ok => Some(format!(
                    "`{}`: no longer differs, remove the accept entry",
                    a.case
                )),
                Some(_) => None,
            }
        })
        .collect();

    let fuzz = fuzzed.as_ref().map(|f| {
        let generated = cases.get(corpus..).unwrap_or_default();
        let rejected = ExitCodeOnly::count(generated, quiet.get(corpus..).unwrap_or_default());
        let failed: Vec<&CaseResult> = generated.iter().filter(|c| c.fails()).collect();
        FuzzSummary {
            seed: f.seed,
            requested: opts.fuzz,
            generated: f.cases.len(),
            seeds: f.seeds,
            accepted_skipped: f.accepted_skipped,
            steps_skipped: f.steps_skipped,
            matched: generated.iter().filter(|c| c.ok).count(),
            only_exit_code: rejected.matches,
            both_reject: rejected.both_fail,
            failed: failed.len(),
            known: generated.iter().filter(|c| c.known.is_some()).count(),
            limited: generated.iter().filter(|c| c.limited()).count(),
            kinds: failed
                .iter()
                .filter_map(|c| c.fuzz.as_ref())
                .filter(|z| z.signature.is_some() && z.same_as.is_none())
                .count(),
            not_run: f.cases.len() - generated.len(),
            replay: select::replay(opts.fuzz, f.seed, &opts.select.cases),
            findings: failed
                .iter()
                .any(|c| c.fuzz.as_ref().is_some_and(|z| z.saved.is_some()))
                .then(|| FINDINGS.to_string()),
            args: f.args_summary(opts),
            generator: f.generator.clone(),
        }
    });
    // In a partial run, the output a pattern is for may be one that was not printed.
    let unused_replace = match partial {
        Some(_) => Vec::new(),
        None => unused.finish(),
    };
    let compare_notes = notes.finish(partial.is_some());
    // Case by case, so before the next step adds any.
    let exit_code_only = ExitCodeOnly::count(&cases, &quiet);
    // Next to the corpus: the reports count generated cases from the end. A partial run says
    // nothing about what the other cases write, and never passes for a full one.
    if partial.is_none() && cases.iter().any(|c| !c.fails()) {
        cases.splice(corpus..corpus, unwritten.iter().map(never_written));
    }
    // Only a run of every case has them: one cut short may hold fewer than the corpus.
    if !broken_cases.is_empty() {
        cases.splice(corpus..corpus, broken_cases);
    }
    let reported = cases.len();
    let matched = cases.iter().filter(|c| c.ok).count();
    if matched == 0 {
        slower_cases.clear();
    }
    slower_cases.sort_by(|a, b| b.ratio.total_cmp(&a.ratio));
    let accepted = cases.iter().filter(|c| c.accepted.is_some()).count();
    let known = cases.iter().filter(|c| c.known.is_some()).count();
    let groups = groups::collect(&cases, &sizes, CaseResult::fails);
    let new_ms = new_total.as_secs_f64() * 1000.0;
    let changes = watch.changes();
    let limited = cases.iter().filter(|c| c.limited()).count();
    let failed_count = reported - matched - accepted - known - limited;
    let partial_is_none = partial.is_none();
    // Speed means nothing if not a single output matches, or if the original did not run. Nor
    // when a command can't run: its time is that of failing, and the other programs' of a
    // container starting is not the program's.
    let broken_run = cases
        .iter()
        .any(|c| c.fails() && c.failure.as_ref().is_some_and(|f| f.could_not_run));
    let container = starts_container(&opts.old) || starts_container(&opts.new);
    let has_speed = matched > 0 && new_ms > 0.0 && recording.is_none() && !broken_run && !container;
    let speed_note = (container && matched > 0 && recording.is_none()).then(|| {
        "no speed: a command starts a container, and its start-up is most of the time. Time the program inside it.".to_string()
    });
    coverage.finish(
        opts,
        ran,
        failed_count == 0 && partial_is_none && limited == 0,
    );
    Ok(DiffReport {
        old: opts.old.clone(),
        new: opts.new.clone(),
        old_recorded,
        total: reported + partial.as_ref().map_or(0, |p| p.not_run),
        matched,
        accepted,
        known,
        limited,
        failed: failed_count,
        groups,
        partial,
        nothing_compared,
        only_exit_codes: matched > 0
            && matched + accepted + known == reported
            && !printed
            && !nothing_compared,
        exit_code_only,
        comparison: evidence.finish(),
        files: (files.compares() || summary.edited_inputs > 0).then_some(summary),
        uncompared_files: changes.files,
        new_beside_inputs: changes.new_beside_inputs,
        changed_inputs: changes.inputs,
        stderr_differs: cases.iter().filter(|c| c.stderr_diff.is_some()).count(),
        by_name: ByName::of(&cases),
        stderr_ignored: opts.ignore_stderr && !opts.compare_stderr,
        suggested_replace: suggest::collect(masks),
        stale_accepts,
        known_failures,
        unused_replace,
        compare_notes,
        old_total_ms: old_total.as_secs_f64() * 1000.0,
        new_total_ms: new_ms,
        speedup: has_speed.then_some(old_total.as_secs_f64() * 1000.0 / new_ms),
        speed: has_speed.then(|| judge(&rounds, timed)),
        slower_cases,
        runs: rounds.len(),
        cases,
        conditions: Conditions::of(opts),
        coverage,
        speed_note,
        fuzz,
        never_ran,
        broken_output,
        parallel: (opts.jobs > 1).then(|| Parallel::of(&plan, &specs, rechecked, timed)),
    })
}

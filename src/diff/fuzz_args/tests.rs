use super::*;

fn options() -> Vec<Vec<String>> {
    let list: [&[&str]; 3] = [&["-l"], &["--max", "{number}"], &["--sep", "{word}"]];
    list.iter()
        .map(|o| o.iter().map(|t| t.to_string()).collect())
        .collect()
}

fn sets(n: usize, seed: u64) -> Vec<ArgSet> {
    let mut rng = Rng::new(seed);
    let mut pairs = Pairs::new(options().len(), n);
    (0..n)
        .map(|_| pick(&options(), ("", &[]), &[], &mut pairs, &mut rng))
        .collect()
}

#[test]
fn the_same_seed_picks_the_same_arguments() {
    let line = |s: &[ArgSet]| s.iter().map(|s| s.line(&s.all())).collect::<Vec<_>>();
    assert_eq!(line(&sets(50, 3)), line(&sets(50, 3)));
    assert_ne!(line(&sets(50, 3)), line(&sets(50, 4)));
}

#[test]
fn about_one_in_ten_is_wrong_on_purpose() {
    let all = sets(2000, 1);
    let wrong = all.iter().filter(|s| s.invalid.is_some()).count();
    assert!((120..=280).contains(&wrong), "{wrong} of 2000");
    for kind in [
        "unknown option",
        "missing value",
        "odd value",
        "repeated option",
    ] {
        assert!(
            all.iter().any(|s| s.invalid == Some(kind)),
            "never made: {kind}"
        );
    }
}

#[test]
fn valid_arguments_keep_the_order_of_the_list() {
    for set in sets(300, 2).iter().filter(|s| s.invalid.is_none()) {
        let line = set.line(&set.all());
        let at = |w: &str| line.find(w);
        if let (Some(l), Some(m)) = (at("-l"), at("--max")) {
            assert!(l < m, "{line}");
        }
        if let (Some(m), Some(s)) = (at("--max"), at("--sep")) {
            assert!(m < s, "{line}");
        }
    }
}

#[test]
fn values_travel_in_variables_and_the_line_only_names_them() {
    let list = vec![vec!["--name".to_string(), "it's $HOME; `x`".to_string()]];
    let mut rng = Rng::new(1);
    let mut set = pick(
        &list,
        ("--first", &[("K".into(), "v".into())]),
        &[],
        &mut Pairs::new(list.len(), 1),
        &mut rng,
    );
    set.groups = list.clone();
    let mut case = CaseSpec::default();
    set.apply(&mut case, &set.all());
    assert!(case.args.starts_with("--first "), "{}", case.args);
    assert!(!case.args.contains("HOME"), "{}", case.args);
    assert_eq!(case.env[0], ("K".to_string(), "v".to_string()));
    assert!(
        case.env
            .contains(&(format!("{NAME}1"), "it's $HOME; `x`".to_string()))
    );
    if cfg!(not(windows)) {
        assert_eq!(set.line(&set.all()), "--first --name 'it'\\''s $HOME; `x`'");
    }
}

#[test]
fn dropping_groups_renumbers_the_variables() {
    let list = vec![vec!["-a".to_string()], vec!["-b".to_string()]];
    let mut rng = Rng::new(1);
    let mut set = pick(
        &list,
        ("", &[]),
        &[],
        &mut Pairs::new(list.len(), 1),
        &mut rng,
    );
    set.groups = list;
    let mut case = CaseSpec::default();
    set.apply(&mut case, &[false, true]);
    assert_eq!(case.env, vec![(format!("{NAME}0"), "-b".to_string())]);
    assert_eq!(set.line(&[false, true]), "-b");
    assert_eq!(set.line(&[false, false]), "");
}

#[test]
fn the_fewest_options_that_still_fail() {
    // It fails when -b and -d are both there.
    let mut calls = 0;
    let mut fails = |keep: &[bool]| {
        calls += 1;
        keep[1] && keep[3]
    };
    let (keep, tried) = fewest(5, 100, None, &mut fails);
    assert_eq!(keep, vec![false, true, false, true, false]);
    assert_eq!(tried, calls);
    // Nothing needed: the input alone fails.
    let (keep, tried) = fewest(4, 100, None, &mut |_| true);
    assert_eq!((keep, tried), (vec![false; 4], 1));
    // Everything needed.
    let (keep, _) = fewest(3, 100, None, &mut |k| k.iter().all(|k| *k));
    assert_eq!(keep, vec![true; 3]);
}

#[test]
fn shrinking_arguments_stops_at_its_limit() {
    let (keep, tried) = fewest(10, 4, None, &mut |k| k[9]);
    assert_eq!(tried, 4);
    assert!(keep[9]);
    let (keep, tried) = fewest(3, 100, Some(Instant::now()), &mut |_| true);
    assert_eq!((keep, tried), (vec![true; 3], 0));
    assert_eq!(fewest(0, 100, None, &mut |_| true), (vec![], 0));
}

#[test]
fn options_that_could_not_arrive_as_written_are_refused() {
    let one = |t: &[&str]| vec![t.iter().map(|t| t.to_string()).collect::<Vec<_>>()];
    assert!(check_options(&one(&["--max", "{number}"])).is_ok());
    assert!(check_options(&one(&["--sep", "{word}", "{}", "{out}", "a b"])).is_ok());
    assert!(check_options(&[vec![]]).is_err());
    for bad in [&[""][..], &["a\"b"], &["a\\"], &["a\nb"], &["{numbr}"]] {
        let err = check_options(&one(bad)).unwrap_err().to_string();
        assert!(err.contains("option 1"), "{err}");
    }
}

#[test]
fn the_case_to_replay_is_valid_toml() {
    let spec = CaseSpec {
        stdin: Some("s.txt".into()),
        input: Some("x".into()),
        timeout: Some(std::time::Duration::from_secs(3)),
        unset: vec!["HOME".into(), "MODE".into()],
        ..CaseSpec::default()
    };
    let env = [("A\"B".to_string(), "line\nbreak \\ é".to_string())];
    let text = case_toml(&spec, "fuzz:1:2", ".riir/findings/f.txt", "-l 'a b'", &env);
    let parsed: toml::Table = toml::from_str(&text).unwrap();
    let case = parsed["diff"]["case"][0].as_table().unwrap();
    assert_eq!(case["args"].as_str(), Some("-l 'a b'"));
    assert_eq!(case["input"].as_str(), Some(".riir/findings/f.txt"));
    assert_eq!(case["stdin"].as_str(), Some("s.txt"));
    assert_eq!(case["env"]["A\"B"].as_str(), Some("line\nbreak \\ é"));
    assert_eq!(case["unset"].as_array().map(Vec::len), Some(2));
}

fn with_input_word() -> Vec<Vec<String>> {
    vec![vec!["-g".to_string(), "{input_word}".to_string()]]
}

#[test]
fn input_words_are_runs_of_letters_and_digits_of_any_bytes() {
    let mut data = "Ñandú, café 42\n--x a\"b%c\0d".as_bytes().to_vec();
    data.extend_from_slice(&[0xff, 0xfe, b'z', b'z']);
    let found = words::words(&data);
    assert_eq!(
        found,
        ["Ñandú", "café", "42", "x", "a", "b", "c", "d", "zz"]
    );
    assert!(words::words(b"\xff\x00 -- \n").is_empty());
    assert!(words::words(&[b'a'; 41]).is_empty());
}

#[test]
fn an_input_word_is_changed_in_the_ways_a_search_trips_on() {
    let words = vec!["Ñandú".to_string()];
    let mut rng = Rng::new(9);
    let seen: Vec<String> = (0..300).map(|_| words::pick(&words, &mut rng)).collect();
    for want in ["Ñandú", "ÑANDÚ", "ñandú", "Ñand", "Ñ"] {
        assert!(seen.iter().any(|w| w == want), "never made {want}");
    }
    assert!(seen.iter().all(|w| w.chars().all(char::is_alphanumeric)));
    assert!(seen.iter().any(
        |w| w.chars().count() == 5 && w != "Ñandú" && !w.starts_with('Ñ')
            || w.chars().count() == 5 && w.chars().filter(|c| "aeéZ0ñ".contains(*c)).count() > 2
    ));
}

#[test]
fn input_word_takes_a_word_of_the_input_or_falls_back() {
    let options = with_input_word();
    let words = vec!["milk".to_string()];
    let mut rng = Rng::new(1);
    let mut pairs = Pairs::new(1, 40);
    let mut hits = 0;
    for _ in 0..40 {
        let set = pick(&options, ("", &[]), &words, &mut pairs, &mut rng);
        hits += set
            .groups
            .iter()
            .flatten()
            .filter(|v| v.contains("ilk") || v.contains("ILK"))
            .count();
        assert!(!set.no_word);
    }
    assert!(hits > 5);
    let mut pairs = Pairs::new(1, 40);
    let sets: Vec<ArgSet> = (0..40)
        .map(|_| pick(&options, ("", &[]), &[], &mut pairs, &mut rng))
        .collect();
    assert!(sets.iter().any(|s| s.no_word));
}

fn covered(n: usize, cases: usize, seed: u64) -> (usize, usize) {
    let list: Vec<Vec<String>> = (0..n).map(|i| vec![format!("-o{i}")]).collect();
    let mut rng = Rng::new(seed);
    let mut pairs = Pairs::new(n, cases);
    for _ in 0..cases {
        pick(&list, ("", &[]), &[], &mut pairs, &mut rng);
    }
    pairs.counts()
}

#[test]
fn every_pair_of_options_runs_together_when_the_cases_allow() {
    for seed in 1..=20 {
        for (options, cases) in [(6, 30), (6, 12), (10, 25), (12, 40), (3, 6)] {
            let (total, run) = covered(options, cases, seed);
            assert_eq!(total, options * (options - 1) / 2);
            assert_eq!(run, total, "{options} options, {cases} cases, seed {seed}");
        }
    }
}

#[test]
fn pairs_that_no_case_could_cover_are_counted_not_hidden() {
    assert_eq!(covered(12, 0, 1), (66, 0));
}

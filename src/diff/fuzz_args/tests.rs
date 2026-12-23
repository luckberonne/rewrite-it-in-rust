use super::*;

fn options() -> Vec<Vec<String>> {
    let list: [&[&str]; 3] = [&["-l"], &["--max", "{number}"], &["--sep", "{word}"]];
    list.iter()
        .map(|o| o.iter().map(|t| t.to_string()).collect())
        .collect()
}

fn sets(n: usize, seed: u64) -> Vec<ArgSet> {
    let mut rng = Rng::new(seed);
    (0..n)
        .map(|_| pick(&options(), "", &[], &mut rng))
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
    let mut set = pick(&list, "--first", &[("K".into(), "v".into())], &mut rng);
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
    let mut set = pick(&list, "", &[], &mut rng);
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
}

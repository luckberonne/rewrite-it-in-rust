use super::*;

fn limits(runs: usize) -> Limits {
    Limits {
        runs,
        deadline: None,
    }
}

/// Shrink with a bug given as a condition on the text.
fn text(data: &str, fails: impl Fn(&str) -> bool) -> (String, usize) {
    assert!(fails(data), "the test input must fail");
    let r = shrink(data.as_bytes(), limits(5000), &mut |d| {
        fails(std::str::from_utf8(d).expect("UTF-8 stays valid"))
    });
    assert_eq!(r.stopped, None, "{} runs", r.runs);
    (String::from_utf8(r.data).unwrap(), r.runs)
}

/// 40 KB of plausible lines with something in the middle.
fn haystack(needle: &str) -> String {
    let line = |i: usize| format!("{i:04} the quick brown fox, jumps over {} dogs\n", i * 7);
    let mut out: String = (0..500).map(line).collect();
    out.push_str(needle);
    out.extend((500..1000).map(line));
    assert!(out.len() > 40_000);
    out
}

#[test]
fn finds_the_character_that_matters() {
    let (out, runs) = text(&haystack("naïve café 日本\n"), |s| s.contains('本'));
    assert_eq!(out, "本");
    assert!(runs < 60, "{runs} runs");
}

#[test]
fn finds_two_things_far_apart() {
    let data = haystack("BEGIN x\n") + "tail END\n";
    let (out, runs) = text(&data, |s| {
        s.find("BEGIN")
            .is_some_and(|i| s[i..].lines().skip(1).any(|l| l.contains("END")))
    });
    assert_eq!(out, "BEGIN\nEND");
    assert!(runs < 200, "{runs} runs");
}

#[test]
fn stays_in_one_line_json() {
    let mut rows: Vec<serde_json::Value> = (0..400)
        .map(|i| serde_json::json!({ "id": i, "name": format!("row, {i}"), "tags": ["a", "b"], "in": { "x": [1.5, null] } }))
        .collect();
    rows[217]["in"]["x"][0] = serde_json::json!("1e999");
    let data = serde_json::to_string(&rows).unwrap();
    // Only a parser that gets to the string fails.
    let (out, runs) = text(&data, |s| {
        fn has(v: &serde_json::Value) -> bool {
            match v {
                serde_json::Value::String(s) => s.contains("e9"),
                serde_json::Value::Array(a) => a.iter().any(has),
                serde_json::Value::Object(o) => o.values().any(has),
                _ => false,
            }
        }
        serde_json::from_str(s).is_ok_and(|v| has(&v))
    });
    assert_eq!(out, "\"e9\"");
    assert!(runs < 200, "{runs} runs");
}

#[test]
fn halves_nesting_instead_of_peeling_it() {
    let depth = |s: &str| {
        let mut now = 0usize;
        let mut most = 0;
        for c in s.chars() {
            match c {
                '[' => now += 1,
                ']' if now == 0 => return 0,
                ']' => now -= 1,
                _ => {}
            }
            most = most.max(now);
        }
        if now == 0 { most } else { 0 }
    };
    let data = "[".repeat(3000) + "1" + &"]".repeat(3000);
    // Proving that none of the 700 can go takes longer; getting there doesn't.
    let r = shrink(data.as_bytes(), limits(100), &mut |d| {
        depth(&String::from_utf8_lossy(d)) >= 700
    });
    assert!(r.data.len() <= 1402, "{} left", r.data.len());
}

#[test]
fn keeps_xml_well_formed_when_it_matters() {
    let row = "<row id='1'><name>x</name><v>1</v></row>";
    let data = format!(
        "<doc>{}<row><v>é</v></row>{}</doc>",
        row.repeat(300),
        row.repeat(300)
    );
    let well_formed = |s: &str| {
        let mut open = Vec::new();
        for part in s.split('<').skip(1) {
            let Some((tag, _)) = part.split_once('>') else {
                return false;
            };
            match tag.strip_prefix('/') {
                Some(name) if open.pop() != Some(name) => return false,
                Some(_) => {}
                None if tag.is_empty() => return false,
                None => open.push(tag.split(' ').next().unwrap_or("")),
            }
        }
        s.starts_with('<') && s.ends_with('>') && open.is_empty()
    };
    let (out, runs) = text(&data, |s| well_formed(s) && s.contains("é<"));
    assert_eq!(out, "<a>é</a>");
    assert!(runs < 200, "{runs} runs");
}

#[test]
fn a_buffer_limit_leaves_plain_text_of_that_length() {
    let (out, runs) = text(&haystack(""), |s| s.len() > 8192);
    assert_eq!(out, "a".repeat(8193));
    assert!(runs < 100, "{runs} runs");
    let (out, runs) = text(&haystack(""), |s| s.lines().count() > 300);
    assert_eq!(out.lines().count(), out.len(), "{out:?}");
    assert!(runs < 400, "{runs} runs");
}

#[test]
fn the_boundary_of_a_number_is_kept() {
    let (out, _) = text("x = 98765432109876; y = 5\n", |s| {
        s.split(|c: char| !c.is_ascii_digit())
            .any(|n| n.parse::<u64>().is_ok_and(|n| n > u64::from(u32::MAX)))
    });
    assert_eq!(out, "9000000000");
}

#[test]
fn what_does_not_matter_is_plain() {
    // Three characters, the second one upper case.
    let (out, _) = text("qZé\n", |s| {
        let c: Vec<char> = s.chars().collect();
        c.len() >= 3 && c[1].is_uppercase()
    });
    assert_eq!(out.chars().count(), 3);
    assert!(out.starts_with('a') && out.ends_with('a'), "{out}");
}

#[test]
fn examples_of_one_bug_end_up_the_same() {
    let not_ascii = |s: &str| !s.is_ascii();
    for data in ["İ", "日本語\n", "naïve", "x\u{301}"] {
        assert_eq!(text(data, not_ascii).0, "é", "{data}");
    }
    for data in [&b"ab\xc3"[..], b"\x80\n", b"\xff\xff"] {
        let r = shrink(data, limits(100), &mut |d| std::str::from_utf8(d).is_err());
        assert_eq!(r.data, b"\xff", "{data:?}");
    }
    // The same letter around the one that matters: they only change together.
    for data in ["veéve", "nón", "xyzñxyz"] {
        let (out, _) = text(data, |s| {
            let mut parts = s.split(|c: char| !c.is_ascii());
            let first = parts.next().unwrap_or("");
            !first.is_empty() && parts.any(|p| p == first)
        });
        assert_eq!(out, "aéa", "{data}");
    }
}

#[test]
fn an_empty_input_only_if_it_fails_too() {
    assert_eq!(text("anything", |_| true), (String::new(), 1));
    assert_eq!(text("anything", |s| !s.is_empty()).0, "a");
}

#[test]
fn invalid_bytes_stay_only_if_they_matter() {
    let mut data = haystack("").into_bytes();
    data.insert(20_000, 0xff);
    data.insert(9_000, 0xc3);
    let r = shrink(&data, limits(1000), &mut |d| d.contains(&0xff));
    assert_eq!(r.data, [0xff]);
    let r = shrink(&data, limits(1000), &mut |d| {
        std::str::from_utf8(d).is_err()
    });
    assert_eq!(r.data, b"\xff");
    let r = shrink(&data, limits(1000), &mut |d| d.contains(&b'q'));
    assert_eq!(r.data, b"q");
}

#[test]
fn every_step_is_simpler_and_the_result_repeats() {
    let data = haystack("Ünï (a [b] {c}) \"q\" <x>y</x> 12:30\r\n");
    let mut results = Vec::new();
    for _ in 0..2 {
        let mut last = data.clone().into_bytes();
        let mut tried = Vec::new();
        // An arbitrary, not at all monotone, condition.
        let r = shrink(data.as_bytes(), limits(3000), &mut |d| {
            let fails = d.iter().map(|b| usize::from(*b)).sum::<usize>() % 3 == 1 || d.len() > 900;
            assert!(simpler(d, &last), "not simpler");
            if fails {
                last = d.to_vec();
            }
            tried.push(d.to_vec());
            fails
        });
        assert_eq!(r.data, last, "the last accepted candidate is the result");
        assert_eq!(r.runs, tried.len());
        let distinct: HashSet<_> = tried.iter().collect();
        assert_eq!(distinct.len(), tried.len(), "a candidate ran twice");
        results.push((r.data, r.runs));
    }
    assert_eq!(results[0], results[1]);
}

#[test]
fn limits_keep_the_best_so_far() {
    let data = haystack("needle\n");
    let fails = |d: &[u8]| d.windows(6).any(|w| w == b"needle");
    let r = shrink(data.as_bytes(), limits(8), &mut |d| fails(d));
    assert_eq!((r.runs, r.stopped), (8, Some(Stop::Runs)));
    assert!(fails(&r.data) && r.data.len() < data.len() / 4);

    let late = Limits {
        runs: 1000,
        deadline: Some(Instant::now()),
    };
    let r = shrink(data.as_bytes(), late, &mut |_| unreachable!("no time left"));
    assert_eq!((r.runs, r.stopped), (0, Some(Stop::Time)));
    assert_eq!(r.data, data.as_bytes());
}

#[test]
fn odd_inputs_take_bounded_work() {
    let start = Instant::now();
    for data in [
        "()".repeat(20_000),
        "(".repeat(20_000) + &"]".repeat(20_000),
    ] {
        // Nothing can go: every candidate passes.
        let r = shrink(data.as_bytes(), limits(200), &mut |_| false);
        assert_eq!(r.data, data.as_bytes());
    }
    assert!(start.elapsed().as_secs() < 30, "{:?}", start.elapsed());
}

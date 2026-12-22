use super::format::{Case, Header, VERSION};
use super::*;

fn recording(header: Header) -> Recording {
    Recording {
        shown: "original.jsonl".to_string(),
        contents: Contents {
            header,
            sources: Vec::new(),
            cases: Vec::new(),
        },
        by_name: HashMap::new(),
        modes: Modes::of_this_machine().unwrap(),
    }
}

#[test]
fn says_what_can_differ_because_of_the_machine() {
    let here = Header {
        version: VERSION,
        date: "2026-12-22 16:20 UTC".to_string(),
        platform: platform(),
        clean_env: true,
        ..Header::default()
    };
    let opts = DiffOptions::default();
    let same = recording(here.clone()).report(&opts);
    assert!(same.notes.is_empty(), "{:?}", same.notes);
    assert_eq!(
        same.text(),
        format!("recorded on 2026-12-22 16:20 UTC, {}", platform())
    );

    let elsewhere = recording(Header {
        platform: "plan9 mips".to_string(),
        clean_env: false,
        ..here
    });
    let slow = DiffOptions {
        timeout_factor: Some(3.0),
        ..opts
    };
    let notes = elsewhere.report(&slow).notes;
    assert_eq!(notes.len(), 3, "{notes:?}");
    assert!(notes[0].starts_with("The original ran on plan9 mips"));
    assert!(notes[1].contains("clean_env"));
    // Nobody timed the original, so its time can't be the limit of the port.
    assert!(notes[2].contains("timeout_factor"));
    assert!(elsewhere.options(&slow).timeout_factor.is_none());
}

#[test]
fn a_case_that_appears_twice_is_damage() {
    let case = || Recorded {
        case: Case {
            name: "a".to_string(),
            exit: Some(0),
            ..Case::default()
        },
        ..Recorded::default()
    };
    let mut twice = recording(Header::default());
    twice.contents.cases = vec![case(), case()];
    let spec = CaseSpec {
        name: "a".to_string(),
        ..CaseSpec::default()
    };
    let error = twice
        .check(&DiffOptions::default(), &[spec])
        .unwrap_err()
        .to_string();
    assert!(error.contains("recorded twice"), "{error}");
}

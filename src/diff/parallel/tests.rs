use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn plan(lanes: Vec<Lane>, jobs: usize) -> Plan {
    Plan {
        lanes,
        notes: Vec::new(),
        jobs,
        shared: SharedFiles::default(),
    }
}

fn free(n: usize) -> Vec<Lane> {
    (0..n).map(|_| Lane::Files(Vec::new())).collect()
}

#[test]
fn results_come_in_order_whoever_finishes_first() {
    let plan = plan(free(40), 8);
    let mut seen = Vec::new();
    run_ordered(
        &plan,
        |i| {
            // The first cases are the slowest.
            thread::sleep(Duration::from_millis(u64::try_from(40 - i).unwrap_or(0)));
            i * 2
        },
        |_| false,
        |i, value, again| {
            assert!(!again);
            seen.push((i, value));
            true
        },
    );
    let expected: Vec<(usize, usize)> = (0..40).map(|i| (i, i * 2)).collect();
    assert_eq!(seen, expected);
}

#[test]
fn consuming_can_stop_the_run() {
    let started = AtomicUsize::new(0);
    let plan = plan(free(1000), 4);
    let mut taken = 0;
    run_ordered(
        &plan,
        |i| {
            started.fetch_add(1, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(1));
            i
        },
        |_| false,
        |i, _, _| {
            taken += 1;
            i < 5
        },
    );
    assert_eq!(taken, 6);
    // Only what was in flight ran past it.
    assert!(started.load(Ordering::SeqCst) <= 6 + 4 * 2, "ran too far");
}

#[test]
fn results_waiting_for_their_turn_are_bounded() {
    let (started, consumed) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let widest = AtomicUsize::new(0);
    let plan = plan(free(60), 3);
    run_ordered(
        &plan,
        |i| {
            let ahead =
                started.fetch_add(1, Ordering::SeqCst) + 1 - consumed.load(Ordering::SeqCst);
            widest.fetch_max(ahead, Ordering::SeqCst);
            // The first one holds everybody back.
            thread::sleep(Duration::from_millis(if i == 0 { 60 } else { 1 }));
        },
        |_| false,
        |_, (), _| {
            consumed.fetch_add(1, Ordering::SeqCst);
            true
        },
    );
    // Twice the jobs, and the one being handed over when the count is taken.
    assert!(
        widest.load(Ordering::SeqCst) <= 7,
        "{widest:?} held at once"
    );
}

#[test]
fn cases_that_share_a_file_never_overlap() {
    let file = |name: &str| Lane::Files(vec![PathBuf::from(name)]);
    let lanes: Vec<Lane> = (0..30)
        .map(|i| file(if i % 3 == 0 { "shared" } else { "other" }))
        .collect();
    let inside = [AtomicUsize::new(0), AtomicUsize::new(0)];
    let overlapped = AtomicUsize::new(0);
    let plan = plan(lanes, 6);
    run_ordered(
        &plan,
        |i| {
            let counter = &inside[usize::from(i % 3 != 0)];
            if counter.fetch_add(1, Ordering::SeqCst) > 0 {
                overlapped.fetch_add(1, Ordering::SeqCst);
            }
            thread::sleep(Duration::from_millis(3));
            counter.fetch_sub(1, Ordering::SeqCst);
        },
        |_| false,
        |_, (), _| true,
    );
    assert_eq!(overlapped.load(Ordering::SeqCst), 0);
}

#[test]
fn a_case_that_is_alone_runs_with_nobody() {
    let lanes: Vec<Lane> = (0..20)
        .map(|i| {
            if i % 5 == 2 {
                Lane::Alone
            } else {
                Lane::Files(Vec::new())
            }
        })
        .collect();
    let running = AtomicUsize::new(0);
    let broken = AtomicUsize::new(0);
    let plan = plan(lanes, 5);
    run_ordered(
        &plan,
        |i| {
            let others = running.fetch_add(1, Ordering::SeqCst);
            if i % 5 == 2 && others > 0 {
                broken.fetch_add(1, Ordering::SeqCst);
            }
            thread::sleep(Duration::from_millis(3));
            if i % 5 == 2 && running.load(Ordering::SeqCst) > 1 {
                broken.fetch_add(1, Ordering::SeqCst);
            }
            running.fetch_sub(1, Ordering::SeqCst);
        },
        |_| false,
        |_, (), _| true,
    );
    assert_eq!(broken.load(Ordering::SeqCst), 0);
}

#[test]
fn a_doubtful_result_is_run_again_with_nobody_else_running() {
    let running = AtomicUsize::new(0);
    let plan = plan(free(24), 6);
    let mut again_count = 0;
    run_ordered(
        &plan,
        |i| {
            let others = running.fetch_add(1, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(4));
            running.fetch_sub(1, Ordering::SeqCst);
            // `true` is the answer of a case that ran with company. A case that was run again
            // runs without any.
            let crowd = others > 0 || running.load(Ordering::SeqCst) > 0;
            (i, crowd)
        },
        |(_, crowd)| *crowd,
        |_, (_, crowd), again| {
            if again {
                again_count += 1;
                assert!(!crowd, "run again, and still not alone");
            }
            true
        },
    );
    assert!(again_count > 0, "nothing was doubtful");
}

#[test]
fn a_panic_in_a_case_ends_the_run_instead_of_hanging() {
    let plan = plan(free(10), 3);
    let outcome = std::panic::catch_unwind(|| {
        run_ordered(
            &plan,
            |i| {
                assert!(i != 4, "boom");
                thread::sleep(Duration::from_millis(2));
            },
            |_| false,
            |_, (), _| true,
        );
    });
    assert!(outcome.is_err());
}

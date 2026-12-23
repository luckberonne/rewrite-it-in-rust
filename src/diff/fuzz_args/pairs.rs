//! Every two listed options should run together at least once.
//!
//! Choosing each option with probability a half covers most pairs by itself, but with few cases or
//! many options some are missed, and two options that interact (one ignored when the other is
//! given, the wrong one winning) are exactly the bugs that need both. So the choice stays random
//! until the cases left are about as many as the cases the missing pairs need; from then on a case
//! takes a group of options that are all still missing together. A run with enough cases never
//! reaches that point, and its cases are the same as without this.

/// Which pairs of options have run together in a valid case, and how many cases are left.
#[derive(Debug, Clone)]
pub(in crate::diff) struct Pairs {
    options: usize,
    covered: Vec<bool>,
    missing: usize,
    left: usize,
}

impl Pairs {
    /// For `options` listed options and `cases` cases still to make.
    pub(in crate::diff) fn new(options: usize, cases: usize) -> Self {
        Pairs {
            options,
            covered: vec![false; options * options],
            missing: options * options.saturating_sub(1) / 2,
            left: cases,
        }
    }

    /// How many pairs there are, and how many have run together.
    pub(in crate::diff) fn counts(&self) -> (usize, usize) {
        let total = self.options * self.options.saturating_sub(1) / 2;
        (total, total - self.missing)
    }

    fn is_covered(&self, a: usize, b: usize) -> bool {
        self.covered[a * self.options + b]
    }

    fn cover(&mut self, chosen: &[usize]) {
        for (n, &a) in chosen.iter().enumerate() {
            for &b in &chosen[n + 1..] {
                if !self.is_covered(a, b) {
                    self.covered[a * self.options + b] = true;
                    self.missing -= 1;
                }
            }
        }
    }

    /// A group of options in which every pair is still missing, grown from the first missing pair.
    fn group_from(&self, covered: &[bool]) -> Vec<usize> {
        let missing = |a: usize, b: usize| !covered[a * self.options + b];
        for a in 0..self.options {
            for b in a + 1..self.options {
                if missing(a, b) {
                    let mut group = vec![a, b];
                    for c in b + 1..self.options {
                        if group.iter().all(|&m| missing(m, c)) {
                            group.push(c);
                        }
                    }
                    return group;
                }
            }
        }
        Vec::new()
    }

    /// How many cases the missing pairs need, one group at a time.
    fn cases_needed(&self) -> usize {
        let mut covered = self.covered.clone();
        let mut needed = 0;
        loop {
            let group = self.group_from(&covered);
            if group.is_empty() {
                return needed;
            }
            needed += 1;
            for (n, &a) in group.iter().enumerate() {
                for &b in &group[n + 1..] {
                    covered[a * self.options + b] = true;
                }
            }
        }
    }

    /// The options of the next case, given the random choice and whether the case is wrong on
    /// purpose (those don't count: a pair that only ran with a bad option shows little).
    pub(in crate::diff) fn choose(&mut self, random: Vec<usize>, wrong: bool) -> Vec<usize> {
        let left = self.left;
        self.left = left.saturating_sub(1);
        if wrong || self.missing == 0 {
            return random;
        }
        // Keep a quarter of the cases left, and at least one, spare for the ones that turn out
        // wrong. The group keeps the random options too: they cover pairs the estimate does not count.
        let needed = self.cases_needed();
        let chosen = if needed + 1 >= left || needed * 4 >= left * 3 {
            let mut all = self.group_from(&self.covered);
            all.extend(random);
            all.sort_unstable();
            all.dedup();
            all
        } else {
            random
        };
        self.cover(&chosen);
        chosen
    }
}

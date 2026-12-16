//! Finding the translated units that break a build.
//!
//! When a translated paper does not compile but the original does, some translations put
//! something TeX cannot take into the source (an unbalanced brace, a character the font
//! lacks…). [`find_culprits`] finds them by building with part of the translations kept in
//! the source language, so they can be left untranslated and reported instead of failing
//! the whole paper.

use std::collections::BTreeSet;
use std::future::Future;

/// The most culprits looked for: past that the problem is not a few bad units.
pub const MAX_CULPRITS: usize = 5;

/// The result of [`find_culprits`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bisection {
    /// Units (indices) to keep in the source language, in the order found.
    pub culprits: Vec<usize>,
    /// The build passed with the culprits kept in the source language. `false` when it
    /// still failed after `max` culprits, or when nothing translated was to blame.
    pub resolved: bool,
    /// Builds run.
    pub probes: usize,
}

/// Finds up to `max` of the `count` units whose translation makes the build fail.
///
/// `builds(reverted)` builds with the units in `reverted` kept in the source language and
/// all others translated, and says whether that compiled. The build with every unit
/// reverted (the original) is assumed to compile; check it first.
///
/// Each round looks for the shortest prefix of the remaining units whose translation
/// fails: its last unit is a culprit, which is reverted from then on. A round costs about
/// `log2(count)` builds.
pub async fn find_culprits<F, Fut, E>(
    count: usize,
    max: usize,
    mut builds: F,
) -> Result<Bisection, E>
where
    F: FnMut(BTreeSet<usize>) -> Fut,
    Fut: Future<Output = Result<bool, E>>,
{
    let mut culprits: Vec<usize> = Vec::new();
    let mut probes = 0;
    loop {
        let reverted: BTreeSet<usize> = culprits.iter().copied().collect();
        probes += 1;
        if builds(reverted.clone()).await? {
            return Ok(Bisection {
                culprits,
                resolved: true,
                probes,
            });
        }
        let active: Vec<usize> = (0..count).filter(|i| !reverted.contains(i)).collect();
        if culprits.len() >= max || active.is_empty() {
            return Ok(Bisection {
                culprits,
                resolved: false,
                probes,
            });
        }
        // Translating `active[..lo]` compiles, `active[..hi]` does not.
        let (mut lo, mut hi) = (0, active.len());
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            let mut probe = reverted.clone();
            probe.extend(&active[mid..]);
            probes += 1;
            if builds(probe).await? {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        culprits.push(active[hi - 1]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::convert::Infallible;

    /// Builds fail while any unit of `bad` is translated.
    fn run(count: usize, bad: &[usize], max: usize) -> Bisection {
        let bad: BTreeSet<usize> = bad.iter().copied().collect();
        let calls = RefCell::new(0);
        let result = block_on(find_culprits(count, max, |reverted| {
            *calls.borrow_mut() += 1;
            let ok = bad.iter().all(|b| reverted.contains(b));
            async move { Ok::<bool, Infallible>(ok) }
        }));
        let result = match result {
            Ok(r) => r,
            Err(never) => match never {},
        };
        assert_eq!(result.probes, *calls.borrow());
        result
    }

    fn block_on<T>(f: impl Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap_or_else(|e| panic!("{e}"))
            .block_on(f)
    }

    #[test]
    fn finds_one_bad_unit() {
        let r = run(100, &[37], MAX_CULPRITS);
        assert_eq!(r.culprits, [37]);
        assert!(r.resolved);
        assert!(r.probes <= 10, "{}", r.probes);
    }

    #[test]
    fn finds_several_bad_units() {
        let r = run(50, &[3, 4, 40], MAX_CULPRITS);
        let mut found = r.culprits.clone();
        found.sort_unstable();
        assert_eq!(found, [3, 4, 40]);
        assert!(r.resolved);
    }

    #[test]
    fn stops_after_max() {
        let r = run(20, &[1, 2, 3, 4, 5, 6, 7], 5);
        assert_eq!(r.culprits.len(), 5);
        assert!(!r.resolved);
    }

    #[test]
    fn a_build_that_passes_needs_nothing() {
        let r = run(10, &[], MAX_CULPRITS);
        assert_eq!(r.culprits, Vec::<usize>::new());
        assert!(r.resolved);
        assert_eq!(r.probes, 1);
    }

    #[test]
    fn a_failure_no_unit_causes_reverts_everything_then_gives_up() {
        // Fails even with all reverted: every round blames the last remaining unit.
        let calls = RefCell::new(0);
        let r = block_on(find_culprits(3, 5, |_| {
            *calls.borrow_mut() += 1;
            async { Ok::<bool, Infallible>(false) }
        }));
        let r = match r {
            Ok(r) => r,
            Err(never) => match never {},
        };
        assert!(!r.resolved);
        assert_eq!(r.culprits.len(), 3);
    }
}

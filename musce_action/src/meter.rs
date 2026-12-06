//! A work budget for bounded evaluation and planning. Each unit of work charges
//! one unit; when the budget cannot cover a charge, the work stops with
//! `Exhausted`, which says only that the budget ran out and never decides a
//! guard or a planning run. See `docs/architecture/affordance-contracts.md`.

/// The remaining work budget. A budget of `n` allows exactly `n` single charges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Meter {
    remaining: u64,
}

/// The budget could not cover a charge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exhausted;

/// Why metered work stopped before an answer: the budget ran out, or the work
/// hit an error of type `E`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Abort<E> {
    Exhausted,
    Error(E),
}

impl<E> From<Exhausted> for Abort<E> {
    fn from(_: Exhausted) -> Self {
        Abort::Exhausted
    }
}

impl Meter {
    pub fn new(budget: u64) -> Self {
        Meter { remaining: budget }
    }

    pub fn remaining(&self) -> u64 {
        self.remaining
    }

    /// Charge one unit.
    pub fn charge(&mut self) -> Result<(), Exhausted> {
        self.charge_n(1)
    }

    /// Charge `k` units at once. A charge larger than the remainder empties the
    /// meter and returns `Exhausted`.
    pub fn charge_n(&mut self, k: u64) -> Result<(), Exhausted> {
        match self.remaining.checked_sub(k) {
            Some(left) => {
                self.remaining = left;
                Ok(())
            }
            None => {
                self.remaining = 0;
                Err(Exhausted)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_budget_of_n_allows_exactly_n_charges() {
        let mut meter = Meter::new(3);
        for _ in 0..3 {
            assert_eq!(meter.charge(), Ok(()));
        }
        assert_eq!(meter.charge(), Err(Exhausted));
    }

    #[test]
    fn charge_n_succeeds_at_the_exact_remainder_and_fails_one_past_it() {
        let mut exact = Meter::new(5);
        assert_eq!(exact.charge_n(5), Ok(()));
        assert_eq!(exact.remaining(), 0);

        let mut over = Meter::new(5);
        assert_eq!(over.charge_n(6), Err(Exhausted));
        assert_eq!(over.remaining(), 0);
    }

    #[test]
    fn charge_n_of_zero_always_succeeds() {
        let mut meter = Meter::new(0);
        assert_eq!(meter.charge_n(0), Ok(()));
        assert_eq!(meter.charge(), Err(Exhausted));
    }

    #[test]
    fn exhausted_converts_into_abort() {
        fn run(meter: &mut Meter) -> Result<(), Abort<&'static str>> {
            meter.charge()?;
            Ok(())
        }
        assert_eq!(run(&mut Meter::new(0)), Err(Abort::Exhausted));
    }
}

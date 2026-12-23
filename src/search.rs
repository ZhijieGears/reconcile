//! Amounts that make a total.

/// Goes through all ways, as far as they can lead to it.
pub(crate) struct Search {
    /// The largest first.
    amounts: Vec<i64>,
    /// How many of them are above nought.
    above: usize,
    /// Of the first so many.
    totals: Vec<i64>,
    chosen: Vec<usize>,
    pub found: Vec<Vec<usize>>,
    pub most: usize,
    pub steps: u64,
}

impl Search {
    /// Of amounts of which the largest comes first; so many ways at most, and so many steps.
    pub fn new(amounts: Vec<i64>, most: usize, steps: u64) -> Self {
        // How much the next few make at most, and the last few at least.
        let mut totals = vec![0];
        for amount in &amounts {
            totals.push(totals.last().copied().unwrap_or(0) + amount);
        }
        Self {
            above: amounts.iter().filter(|a| **a > 0).count(),
            amounts,
            totals,
            chosen: Vec::new(),
            found: Vec::new(),
            most,
            steps,
        }
    }

    fn total(&self, from: usize, to: usize) -> i64 {
        let at = |n: usize| self.totals.get(n).copied().unwrap_or(0);
        at(to) - at(from)
    }

    /// Goes through all from this place on. False if it was cut short.
    pub fn from(&mut self, place: usize, rest: i64, parts: usize) -> bool {
        if rest == 0 && self.chosen.len() > 1 && !self.idle() {
            self.found.push(self.chosen.clone());
            if self.found.len() >= self.most {
                return false;
            }
        }
        if parts == 0 {
            return true;
        }
        let count = self.amounts.len();
        for n in place..count {
            let Some(left) = self.steps.checked_sub(1) else {
                return false;
            };
            self.steps = left;
            // What so many of these make at most, and at least.
            let high = self.total(n, (n + parts).min(self.above.max(n)));
            let low = self.total((count - parts.min(count)).max(self.above).max(n), count);
            if rest > high {
                return true;
            }
            if rest < low {
                continue;
            }
            let Some(amount) = self.amounts.get(n).copied() else {
                return true;
            };
            self.chosen.push(n);
            let whole = self.from(n + 1, rest - amount, parts - 1);
            self.chosen.pop();
            if !whole {
                return false;
            }
        }
        true
    }

    /// Whether some of the chosen ones make nought: they could as well be left out.
    fn idle(&self) -> bool {
        let chosen: Vec<i64> = self
            .chosen
            .iter()
            .filter_map(|n| self.amounts.get(*n))
            .copied()
            .collect();
        if chosen.iter().all(|a| *a > 0) {
            return false;
        }
        (1_u32..(1 << chosen.len()) - 1).any(|set| {
            let picked = chosen.iter().enumerate().filter(|(n, _)| set >> n & 1 == 1);
            picked.map(|(_, a)| a).sum::<i64>() == 0
        })
    }
}

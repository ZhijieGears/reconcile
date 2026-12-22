//! Things that belong together, by pairs.

/// Which group each is in.
pub(crate) struct Groups(Vec<u32>);

impl Groups {
    /// So many, each for itself.
    pub fn new(count: usize) -> Self {
        Self((0..count as u32).collect())
    }

    /// What stands for the group of this one.
    pub fn of(&mut self, mut item: u32) -> u32 {
        loop {
            let up = self.0.get(item as usize).copied().unwrap_or(item);
            if up == item {
                return item;
            }
            let over = self.0.get(up as usize).copied().unwrap_or(up);
            if let Some(place) = self.0.get_mut(item as usize) {
                *place = over;
            }
            item = over;
        }
    }

    pub fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.of(a), self.of(b));
        // The smallest stands for all, so that nothing depends on who joined first.
        if let Some(place) = self.0.get_mut(a.max(b) as usize) {
            *place = a.min(b);
        }
    }
}

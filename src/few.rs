//! A short list, which most of the time needs no memory of its own.

/// How many there is room for in it: with these it is as large as an empty `Vec`.
const ROOM: usize = 3;

#[derive(Clone)]
pub(crate) enum Few {
    Here(u8, [u32; ROOM]),
    There(Vec<u32>),
}

impl Default for Few {
    fn default() -> Self {
        Self::Here(0, [0; ROOM])
    }
}

impl From<Vec<u32>> for Few {
    fn from(mut list: Vec<u32>) -> Self {
        if list.len() > ROOM {
            list.shrink_to_fit();
            return Self::There(list);
        }
        let mut here = Self::default();
        list.into_iter().for_each(|n| here.push(n));
        here
    }
}

impl Few {
    pub fn push(&mut self, one: u32) {
        match self {
            Self::Here(count, list) => {
                if let Some(place) = list.get_mut(usize::from(*count)) {
                    *place = one;
                    *count += 1;
                } else {
                    let all = list.iter().copied().chain([one]);
                    *self = Self::There(all.collect());
                }
            }
            Self::There(list) => list.push(one),
        }
    }

    /// Puts one into a list in order, if it is not there.
    pub fn insert(&mut self, one: u32) {
        if !self.contains_sorted(one) {
            let mut all = self.to_vec();
            all.push(one);
            all.sort_unstable();
            *self = all.into();
        }
    }

    /// Whether it is in a list that is in order.
    pub fn contains_sorted(&self, one: u32) -> bool {
        self.binary_search(&one).is_ok()
    }

    pub fn retain(&mut self, keep: impl Fn(u32) -> bool) {
        match self {
            Self::Here(count, list) => {
                let mut kept = 0;
                for from in 0..usize::from(*count) {
                    let Some(one) = list.get(from).copied() else {
                        break;
                    };
                    if keep(one)
                        && let Some(place) = list.get_mut(kept)
                    {
                        *place = one;
                        kept += 1;
                    }
                }
                *count = kept as u8;
            }
            Self::There(list) => list.retain(|n| keep(*n)),
        }
    }
}

impl std::ops::Deref for Few {
    type Target = [u32];

    fn deref(&self) -> &[u32] {
        match self {
            Self::Here(count, list) => list.get(..usize::from(*count)).unwrap_or_default(),
            Self::There(list) => list,
        }
    }
}

impl PartialEq for Few {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl Eq for Few {}

impl PartialOrd for Few {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Few {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (**self).cmp(&**other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_a_list() {
        assert_eq!(size_of::<Few>(), size_of::<Vec<u32>>());
        for count in 0..8 {
            let all: Vec<u32> = (0..count).collect();
            let mut few = Few::default();
            all.iter().for_each(|n| few.push(*n));
            assert_eq!(
                (&few[..], &Few::from(all.clone())[..]),
                (&all[..], &all[..])
            );
            few.retain(|n| n % 2 == 1);
            let odd: Vec<u32> = all.into_iter().filter(|n| n % 2 == 1).collect();
            assert_eq!(&few[..], odd);
        }
    }
}

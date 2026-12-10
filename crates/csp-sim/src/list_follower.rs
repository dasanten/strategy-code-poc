//! Finds what came and went in one of the world's lists since it was last looked at, without
//! reading it whole: the lists only have items taken out and new ones put at their end, so behind
//! each one taken out every item stands one place further down than before.

use std::hash::Hasher;

use rustc_hash::FxHasher;

/// More than this many gone at once and the list is as good as another: read it whole.
const GONE_MOST: usize = 256;

/// A list's items as they were, by the hash of what tells them apart (`key`): their ids, and
/// whatever else the follower's owner keeps of them.
#[derive(Debug, Default)]
pub struct ListFollower {
    ids: Vec<u64>,
}

/// What changed in a list.
#[derive(Debug, PartialEq, Eq)]
pub struct Changes {
    /// Where those that are gone stood, in order.
    pub gone: Vec<usize>,
    /// Where the new ones begin, up to the list's end.
    pub new_from: usize,
}

impl Changes {
    /// Where the item that stood at `i` stands now; none if it is gone.
    pub fn now(&self, i: usize) -> Option<usize> {
        self.gone.binary_search(&i).err().map(|before| i - before)
    }
}

fn hash<T>(x: &T, key: impl Fn(&T, &mut FxHasher)) -> u64 {
    let mut h = FxHasher::default();
    key(x, &mut h);
    h.finish()
}

impl ListFollower {
    /// Follows a list read whole.
    pub fn of<T>(list: &[T], key: impl Fn(&T, &mut FxHasher)) -> Self {
        ListFollower { ids: list.iter().map(|x| hash(x, &key)).collect() }
    }

    /// What changed in the list since the last time; none when it is better read whole, and then
    /// follow it anew with [`ListFollower::of`].
    pub fn changes<T>(&mut self, list: &[T], key: impl Fn(&T, &mut FxHasher)) -> Option<Changes> {
        let mut gone: Vec<usize> = Vec::new();
        let mut from = 0;
        loop {
            let moved = gone.len();
            let same = |i: usize| list.get(i - moved).is_some_and(|x| hash(x, &key) == self.ids[i]);
            if from >= self.ids.len() || same(self.ids.len() - 1) {
                break;
            }
            // The first that does not stand where it would with no more gone: it is gone itself.
            let (mut low, mut high) = (from, self.ids.len() - 1);
            while low < high {
                let middle = usize::midpoint(low, high);
                if same(middle) {
                    low = middle + 1;
                } else {
                    high = middle;
                }
            }
            if gone.len() == GONE_MOST {
                return None;
            }
            gone.push(low);
            from = low + 1;
        }
        let new_from = self.ids.len() - gone.len();
        if !gone.is_empty() {
            let mut next = gone.iter().peekable();
            let mut i = 0;
            self.ids.retain(|_| {
                let goes = next.next_if(|&&g| g == i).is_some();
                i += 1;
                !goes
            });
        }
        self.ids.extend(list[new_from..].iter().map(|x| hash(x, &key)));
        Some(Changes { gone, new_from })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::hash::Hash;

    fn list(ids: &[u32]) -> Vec<String> {
        ids.iter().map(|i| format!("b{i}")).collect()
    }

    #[test]
    fn finds_what_came_and_went() {
        let mut all: Vec<u32> = (0..1000).collect();
        let mut follower = ListFollower::of(&list(&all), |x, h| x.hash(h));
        let mut next = 1000;
        // Ends, neighbours, nothing, many: whatever goes is found where it stood.
        for (gone, new) in [
            (vec![], 0),
            (vec![], 3),
            (vec![0], 0),
            (vec![999], 1),
            (vec![4, 5, 6], 0),
            (vec![0, 17, 18, 500, 900], 7),
        ] {
            for &i in gone.iter().rev() {
                all.remove(i);
            }
            let new_from = all.len();
            all.extend(next..next + new);
            next += new;
            let changes = follower.changes(&list(&all), |x, h| x.hash(h)).expect("few are gone");
            assert_eq!(changes, Changes { gone, new_from });
        }
        all.truncate(1);
        assert_eq!(follower.changes(&list(&all), |x, h| x.hash(h)), None);
    }

    #[test]
    fn an_item_is_found_again_behind_those_gone() {
        let changes = Changes { gone: vec![2, 5], new_from: 8 };
        let now: Vec<Option<usize>> = (0..8).map(|i| changes.now(i)).collect();
        assert_eq!(now, [Some(0), Some(1), None, Some(2), Some(3), None, Some(4), Some(5)]);
    }
}

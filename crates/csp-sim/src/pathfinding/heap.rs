//! The binary min-heap the path searches keep their open tiles in.

/// A binary min-heap of tile indices by priority, in growable arrays reused across searches.
#[derive(Default)]
pub(super) struct MinHeap {
    items: Vec<i32>,
    prio: Vec<f64>,
    size: usize,
}

impl MinHeap {
    pub(super) fn clear(&mut self) {
        self.size = 0;
    }

    /// The lowest priority waiting; infinity when empty.
    #[inline]
    pub(super) fn top(&self) -> f64 {
        if self.size > 0 {
            self.prio[0]
        } else {
            f64::INFINITY
        }
    }

    pub(super) fn push(&mut self, item: i32, priority: f64) {
        if self.size == self.items.len() {
            let grown = (self.items.len() * 2).max(1024);
            self.items.resize(grown, 0);
            self.prio.resize(grown, 0.0);
        }
        let mut i = self.size;
        self.size += 1;
        while i > 0 {
            let parent = (i - 1) >> 1;
            if self.prio[parent] <= priority {
                break;
            }
            self.items[i] = self.items[parent];
            self.prio[i] = self.prio[parent];
            i = parent;
        }
        self.items[i] = item;
        self.prio[i] = priority;
    }

    pub(super) fn pop(&mut self) -> Option<i32> {
        if self.size == 0 {
            return None;
        }
        let top = self.items[0];
        self.size -= 1;
        let last_item = self.items[self.size];
        let last_prio = self.prio[self.size];
        let mut i = 0;
        loop {
            let mut child = 2 * i + 1;
            if child >= self.size {
                break;
            }
            if child + 1 < self.size && self.prio[child + 1] < self.prio[child] {
                child += 1;
            }
            if self.prio[child] >= last_prio {
                break;
            }
            self.items[i] = self.items[child];
            self.prio[i] = self.prio[child];
            i = child;
        }
        self.items[i] = last_item;
        self.prio[i] = last_prio;
        Some(top)
    }
}

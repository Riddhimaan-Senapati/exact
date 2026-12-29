use super::{Built, SmallSort, Splice};

impl Built {
    /// Check that the removals are exactly the dropped rows and put them in host order.
    pub(super) fn order_removals(&mut self) -> bool {
        let replaced: usize = self.splices.iter().map(|s| s.end - s.at).sum();
        if replaced != self.removed.len() + self.splices.iter().map(Splice::held).sum::<usize>() {
            return false;
        }
        // Limit the linear search to a few runs. Moves can leave gaps within a run.
        if !self.held.is_empty() || self.splices.len() > 8 {
            if self.removed.iter().any(|&(i, ..)| !self.drops(i)) {
                return false;
            }
            self.removed.small_sort();
            return true;
        }
        // A row's rank is its position within the run plus all preceding lengths.
        let mut i = 0;
        while i < self.removed.len() {
            let old = self.removed[i].0;
            let mut rank = 0;
            for splice in &self.splices {
                if old < splice.end {
                    if old < splice.at {
                        return false;
                    }
                    rank += old - splice.at;
                    break;
                }
                rank += splice.end - splice.at;
            }
            if rank == i {
                i += 1;
            } else if rank == self.removed.len() || self.removed[rank].0 == old {
                return false;
            } else {
                self.removed.swap(i, rank);
            }
        }
        true
    }
    /// Whether the held item at `i` is replaced and kept by no run.
    fn drops(&self, i: usize) -> bool {
        // Splices do not overlap, and of two at one place the first is empty.
        let at = self.splices.partition_point(|s| s.at <= i);
        let within = at.checked_sub(1).is_some_and(|j| i < self.splices[j].end);
        within && self.holder(i).is_none()
    }
}

#[test]
fn removing_runs_checks_every_old_position_and_keeps_its_key() {
    let [a, b, c] = [(4, 7, 11), (5, 2, 9), (8, 3, 8)];
    let mut built = Built {
        splices: vec![Splice::new(4, 6, 0, vec![]), Splice::new(8, 9, 0, vec![])],
        removed: vec![c, a, b],
        ..Built::default()
    };
    assert!(built.order_removals());
    assert_eq!(built.removed, [a, b, c]);
    for bad in [a, (3, 4, 0), (7, 6, 0), (9, 6, 0)] {
        built.removed = vec![a, bad, b];
        assert!(!built.order_removals());
    }
}

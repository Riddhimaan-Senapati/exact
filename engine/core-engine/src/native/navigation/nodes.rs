use super::NavNode;
use std::{collections::BTreeMap, rc::Rc};

// Nearby host numbers usually belong to the same subtree. A staged
// projection copies the pages it edits and shares the others.
const WIDTH: u32 = 64;
const ABSENT: u8 = u8::MAX;

#[derive(Clone, Default)]
pub(crate) struct Nodes(BTreeMap<u32, Rc<Page>>);

#[derive(Clone)]
struct Page {
    index: [u8; WIDTH as usize],
    rows: Vec<(u8, NavNode)>,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            index: [ABSENT; WIDTH as usize],
            rows: Vec::new(),
        }
    }
}

impl Nodes {
    pub(crate) fn get(&self, key: &u32) -> Option<&NavNode> {
        let page = self.0.get(&(key / WIDTH))?;
        let i = page.index[(key % WIDTH) as usize];
        page.rows.get(i as usize).map(|(_, node)| node)
    }

    pub(super) fn ensure(&mut self, key: u32) -> &mut NavNode {
        let page = Rc::make_mut(self.0.entry(key / WIDTH).or_default());
        let slot = (key % WIDTH) as u8;
        let i = &mut page.index[slot as usize];
        if *i == ABSENT {
            *i = page.rows.len() as u8;
            page.rows.push((slot, NavNode::default()));
        }
        &mut page.rows[*i as usize].1
    }

    pub(super) fn remove(&mut self, key: &u32) -> Option<NavNode> {
        let block = key / WIDTH;
        let page = self.0.get_mut(&block)?;
        let slot = (key % WIDTH) as usize;
        let i = page.index[slot];
        if i == ABSENT {
            return None;
        }
        let page = Rc::make_mut(page);
        page.index[slot] = ABSENT;
        let (_, node) = page.rows.swap_remove(i as usize);
        if let Some(&(moved, _)) = page.rows.get(i as usize) {
            page.index[moved as usize] = i;
        }
        if page.rows.is_empty() {
            self.0.remove(&block);
        } else if page.rows.capacity() >= 4 * page.rows.len() {
            page.rows.shrink_to(2 * page.rows.len());
        }
        Some(node)
    }

    #[cfg(test)]
    pub(crate) fn values(&self) -> impl Iterator<Item = &NavNode> {
        self.0.values().flat_map(|page| {
            page.index
                .iter()
                .filter_map(|&i| page.rows.get(i as usize).map(|(_, node)| node))
        })
    }
}

impl std::ops::Index<&u32> for Nodes {
    type Output = NavNode;
    fn index(&self, key: &u32) -> &Self::Output {
        self.get(key).expect("a mounted navigation node")
    }
}

#[test]
fn a_staged_removal_moves_only_its_own_copy_of_the_last_row() {
    let mut held = Nodes::default();
    for key in [0, 1, WIDTH - 1, WIDTH, u32::MAX] {
        held.ensure(key).children = vec![key];
    }
    let mut staged = held.clone();
    assert!(Rc::ptr_eq(&staged.0[&0], &held.0[&0]));
    staged.remove(&1).unwrap();
    assert!(staged.get(&1).is_none());
    assert_eq!(staged[&(WIDTH - 1)].children, [WIDTH - 1]);
    staged.ensure(1).children.push(42);
    staged.remove(&u32::MAX).unwrap();
    assert!(!staged.0.contains_key(&(u32::MAX / WIDTH)));
    assert!(Rc::ptr_eq(&staged.0[&1], &held.0[&1]));
    assert_eq!(staged[&1].children, [42]);
    assert_eq!(held[&1].children, [1]);
    assert_eq!(held[&u32::MAX].children, [u32::MAX]);
}

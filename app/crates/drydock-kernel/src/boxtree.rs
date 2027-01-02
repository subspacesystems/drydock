// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! A flat box tree and ray traversal with a shrinking limit.

use std::ops::ControlFlow;

use glam::DVec3;

#[derive(Clone, Copy, Debug)]
struct Node {
    min: DVec3,
    max: DVec3,
    left: Option<usize>,
    right: Option<usize>,
    start: usize,
    end: usize,
}

/// Axis-aligned boxes in a tree stored in one flat `Vec` of nodes.
#[derive(Clone, Debug, Default)]
pub(crate) struct BoxTree {
    nodes: Vec<Node>,
    items: Vec<usize>,
    boxes: Vec<(DVec3, DVec3)>,
    root: Option<usize>,
    max_coord: f64,
}

impl BoxTree {
    pub(crate) fn new(boxes: Vec<(DVec3, DVec3)>) -> BoxTree {
        let mut max_coord = 0.0f64;
        for &(lo, hi) in &boxes {
            for axis in 0..3 {
                max_coord = max_coord.max(lo[axis].abs()).max(hi[axis].abs());
            }
        }
        let mut tree = BoxTree {
            boxes,
            max_coord,
            ..BoxTree::default()
        };
        if !tree.boxes.is_empty() {
            let mut items: Vec<usize> = (0..tree.boxes.len()).collect();
            let root = tree.build(&mut items);
            tree.root = Some(root);
        }
        tree
    }

    fn build(&mut self, items: &mut [usize]) -> usize {
        let mut min = DVec3::splat(f64::INFINITY);
        let mut max = DVec3::splat(f64::NEG_INFINITY);
        for &i in items.iter() {
            let (lo, hi) = self.boxes[i];
            min = min.min(lo);
            max = max.max(hi);
        }
        let index = self.nodes.len();
        self.nodes.push(Node {
            min,
            max,
            left: None,
            right: None,
            start: 0,
            end: 0,
        });
        if items.len() <= 4 {
            let start = self.items.len();
            self.items.extend_from_slice(items);
            let end = self.items.len();
            let node = &mut self.nodes[index];
            node.start = start;
            node.end = end;
            return index;
        }

        let center = |i: usize| {
            let (lo, hi) = self.boxes[i];
            lo * 0.5 + hi * 0.5
        };
        let mut c_min = DVec3::splat(f64::INFINITY);
        let mut c_max = DVec3::splat(f64::NEG_INFINITY);
        for &i in items.iter() {
            let c = center(i);
            c_min = c_min.min(c);
            c_max = c_max.max(c);
        }
        let spread = c_max - c_min;
        let mut axis = 0;
        if spread[1] > spread[axis] {
            axis = 1;
        }
        if spread[2] > spread[axis] {
            axis = 2;
        }
        let mid = items.len() / 2;
        items.select_nth_unstable_by(mid, |&a, &b| center(a)[axis].total_cmp(&center(b)[axis]));
        let (left_items, right_items) = items.split_at_mut(mid);
        let left = self.build(left_items);
        let right = self.build(right_items);
        let node = &mut self.nodes[index];
        node.left = Some(left);
        node.right = Some(right);
        index
    }

    /// Calls `visit` with the index of every box the ray may pass at some `0 <= t <= limit`.
    /// `visit` returns the new limit, or `ControlFlow::Break` stops the search.
    pub(crate) fn along_ray(
        &self,
        origin: DVec3,
        dir: DVec3,
        limit: f64,
        mut visit: impl FnMut(usize) -> ControlFlow<(), f64>,
    ) {
        let Some(root) = self.root else {
            return;
        };
        let origin_coord = origin
            .to_array()
            .into_iter()
            .fold(0.0f64, |acc, v| acc.max(v.abs()));
        let pad = 1e-9 * (1.0 + self.max_coord + origin_coord);
        let mut limit = limit;
        self.visit_node(root, origin, dir, pad, &mut limit, &mut visit);
    }

    /// Calls `visit` with every pair of overlapping boxes once, lower index first.
    pub(crate) fn overlapping_pairs(&self, mut visit: impl FnMut(usize, usize)) {
        let Some(root) = self.root else {
            return;
        };
        self.visit_pairs(root, &mut visit);
    }

    fn visit_pairs(&self, index: usize, visit: &mut impl FnMut(usize, usize)) {
        let node = &self.nodes[index];
        if let (Some(left), Some(right)) = (node.left, node.right) {
            self.visit_pairs(left, visit);
            self.visit_pairs(right, visit);
            self.visit_between(left, right, visit);
            return;
        }
        for a in node.start..node.end {
            for b in a + 1..node.end {
                let i = self.items[a];
                let j = self.items[b];
                if boxes_overlap(self.boxes[i], self.boxes[j]) {
                    visit_pair(i, j, visit);
                }
            }
        }
    }

    fn visit_between(&self, a: usize, b: usize, visit: &mut impl FnMut(usize, usize)) {
        let na = &self.nodes[a];
        let nb = &self.nodes[b];
        if !boxes_overlap((na.min, na.max), (nb.min, nb.max)) {
            return;
        }
        if let (Some(left), Some(right)) = (na.left, na.right) {
            self.visit_between(left, b, visit);
            self.visit_between(right, b, visit);
        } else if let (Some(left), Some(right)) = (nb.left, nb.right) {
            self.visit_between(a, left, visit);
            self.visit_between(a, right, visit);
        } else {
            for pa in na.start..na.end {
                for pb in nb.start..nb.end {
                    let i = self.items[pa];
                    let j = self.items[pb];
                    if boxes_overlap(self.boxes[i], self.boxes[j]) {
                        visit_pair(i, j, visit);
                    }
                }
            }
        }
    }

    fn visit_node(
        &self,
        index: usize,
        origin: DVec3,
        dir: DVec3,
        pad: f64,
        limit: &mut f64,
        visit: &mut impl FnMut(usize) -> ControlFlow<(), f64>,
    ) -> bool {
        let node = &self.nodes[index];
        if !ray_hits_box(origin, dir, *limit, node.min, node.max, pad) {
            return true;
        }
        if let (Some(left), Some(right)) = (node.left, node.right) {
            if !self.visit_node(left, origin, dir, pad, limit, visit) {
                return false;
            }
            return self.visit_node(right, origin, dir, pad, limit, visit);
        }
        for pos in node.start..node.end {
            let item = self.items[pos];
            let (lo, hi) = self.boxes[item];
            if !ray_hits_box(origin, dir, *limit, lo, hi, pad) {
                continue;
            }
            match visit(item) {
                ControlFlow::Continue(next) => *limit = next,
                ControlFlow::Break(()) => return false,
            }
        }
        true
    }
}

fn visit_pair(i: usize, j: usize, visit: &mut impl FnMut(usize, usize)) {
    let (i, j) = if i < j { (i, j) } else { (j, i) };
    visit(i, j);
}

fn boxes_overlap(a: (DVec3, DVec3), b: (DVec3, DVec3)) -> bool {
    a.0.x <= b.1.x
        && b.0.x <= a.1.x
        && a.0.y <= b.1.y
        && b.0.y <= a.1.y
        && a.0.z <= b.1.z
        && b.0.z <= a.1.z
}

fn ray_hits_box(origin: DVec3, dir: DVec3, limit: f64, min: DVec3, max: DVec3, pad: f64) -> bool {
    let lo = min - DVec3::splat(pad);
    let hi = max + DVec3::splat(pad);
    let mut enter = f64::NEG_INFINITY;
    let mut exit = f64::INFINITY;
    for axis in 0..3 {
        let o = origin[axis];
        let d = dir[axis];
        if d.abs() < 1e-12 {
            if o < lo[axis] || o > hi[axis] {
                return false;
            }
        } else {
            let mut t1 = (lo[axis] - o) / d;
            let mut t2 = (hi[axis] - o) / d;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            if t1 > enter {
                enter = t1;
            }
            if t2 < exit {
                exit = t2;
            }
            if enter > exit {
                return false;
            }
        }
    }
    exit >= 0.0 && enter <= limit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_pairs_match_a_double_loop() {
        let boxes: Vec<(DVec3, DVec3)> = (0..97)
            .map(|i| {
                let x = f64::from((i * 37) % 23) * 0.5;
                let y = f64::from((i * 17) % 19) * 0.5;
                let z = f64::from((i * 13) % 11) * 0.5;
                let size = DVec3::new(0.4, 0.7, 0.3);
                (DVec3::new(x, y, z), DVec3::new(x, y, z) + size)
            })
            .collect();
        let tree = BoxTree::new(boxes.clone());
        let mut got = Vec::new();
        tree.overlapping_pairs(|i, j| got.push((i, j)));
        got.sort_unstable();
        let mut want = Vec::new();
        for i in 0..boxes.len() {
            for j in i + 1..boxes.len() {
                if boxes_overlap(boxes[i], boxes[j]) {
                    want.push((i, j));
                }
            }
        }
        assert_eq!(got, want);
    }
}

//! openDJ FM's ALGO view on the instrument deck: the six operators as boxes
//! wired the way the patch's algorithm wires them, the carriers (the ones
//! heard) on the bottom row and their modulators stacked above. The synth
//! reports its algorithm and each operator's glow as
//! `[InstrumentN],fm_algorithm` and `fm_op1` to `fm_op6`; this lays out
//! all 32 algorithms once, and each deck picks its slot's and reads the
//! glow.

use opendj_engine::plugins::fm;
use slint::{ComponentHandle, ModelRc};

use crate::{AppWindow, FmLayout, FmOperator, InstrumentsUi};

/// Where the boxes and lines go, in a 1000 by 1000 box.
#[derive(Debug, Default, PartialEq)]
pub struct Layout {
    pub operators: Vec<FmOperator>,
    pub links: String,
    pub feedback: String,
    pub rows: usize,
    pub columns: usize,
}

/// Lays out algorithm `n` (1 to 32): each carrier with its modulators above
/// it, side by side in operator order; an operator that modulates several
/// sits between them.
pub fn layout(n: usize) -> Layout {
    let w = fm::wiring(n);
    let mods = |op: u8| -> Vec<u8> {
        let mut m: Vec<u8> = w.links.iter().filter(|l| l.1 == op).map(|l| l.0).collect();
        m.sort_unstable();
        m
    };
    // Rows: carriers at 0, each modulator one above the highest it feeds.
    let mut depth = [0usize; 7];
    for _ in 0..6 {
        for &(from, to) in &w.links {
            depth[from as usize] = depth[from as usize].max(depth[to as usize] + 1);
        }
    }
    // Columns: a leaf takes the next free column, an operator sits over
    // the middle of what it is modulated by.
    let mut x: [Option<f32>; 7] = [None; 7];
    let mut next = 0.0f32;
    fn place(op: u8, mods: &dyn Fn(u8) -> Vec<u8>, x: &mut [Option<f32>; 7], next: &mut f32) {
        let mut below = Vec::new();
        for m in mods(op) {
            if x[m as usize].is_none() {
                place(m, mods, x, next);
                below.push(x[m as usize].unwrap_or(0.0));
            }
        }
        x[op as usize] = Some(if below.is_empty() {
            *next += 1.0;
            *next - 1.0
        } else {
            below.iter().sum::<f32>() / below.len() as f32
        });
    }
    for &c in &w.carriers {
        place(c, &mods, &mut x, &mut next);
    }
    // An operator feeding several sits between them.
    for op in 1..=6u8 {
        let feeds: Vec<f32> = w
            .links
            .iter()
            .filter(|l| l.0 == op)
            .filter_map(|l| x[l.1 as usize])
            .collect();
        if feeds.len() > 1 {
            x[op as usize] = Some(feeds.iter().sum::<f32>() / feeds.len() as f32);
        }
    }
    let rows = depth.iter().max().copied().unwrap_or(0) + 1;
    let columns = (next as usize).max(1);
    let centre = |op: u8| -> (f32, f32) {
        let cx = (x[op as usize].unwrap_or(0.0) + 0.5) / columns as f32;
        let cy = ((rows - 1 - depth[op as usize]) as f32 + 0.5) / rows as f32;
        (cx, cy)
    };
    let operators = (1..=6u8)
        .map(|op| {
            let (cx, cy) = centre(op);
            FmOperator {
                op: op as i32,
                x: cx,
                y: cy,
                carrier: w.carriers.contains(&op),
            }
        })
        .collect();
    let at = |v: f32| (v * 1000.0).round();
    let links = w
        .links
        .iter()
        .map(|&(from, to)| {
            let ((x1, y1), (x2, y2)) = (centre(from), centre(to));
            format!("M {} {} L {} {} ", at(x1), at(y1), at(x2), at(y2))
        })
        .collect::<String>();
    // The loop leaves the source's right side and comes down into the top
    // of the operator it feeds (the same box for a loop on itself).
    let (dx, dy) = (0.36 / columns as f32, 0.42 / rows as f32);
    let ((sx, sy), (tx, ty)) = (centre(w.feedback.0), centre(w.feedback.1));
    let feedback = format!(
        "M {} {} L {} {} L {} {} L {} {} L {} {}",
        at(sx),
        at(sy),
        at(sx + dx),
        at(sy),
        at(sx + dx),
        at(ty - dy),
        at(tx),
        at(ty - dy),
        at(tx),
        at(ty),
    );
    Layout {
        operators,
        links: links.trim_end().to_string(),
        feedback,
        rows,
        columns,
    }
}

/// Hands the deck all 32 layouts once; each deck picks the one its slot's
/// `[InstrumentN],fm_algorithm` names.
pub fn install(app: &AppWindow) {
    let layouts: Vec<FmLayout> = (1..=32)
        .map(|n| {
            let l = layout(n);
            FmLayout {
                operators: ModelRc::from(l.operators.as_slice()),
                links: l.links.into(),
                feedback: l.feedback.into(),
                rows: l.rows as i32,
                columns: l.columns as i32,
            }
        })
        .collect();
    app.global::<InstrumentsUi>()
        .set_fm_layouts(ModelRc::from(layouts.as_slice()));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(l: &Layout, op: i32) -> (f32, f32) {
        let o = l.operators.iter().find(|o| o.op == op).unwrap();
        (o.x, o.y)
    }

    #[test]
    fn algorithm_one_is_a_stack_of_four_beside_a_pair() {
        let l = layout(1);
        assert_eq!((l.rows, l.columns), (4, 2));
        // 3 carries 4, 5, 6 straight up; 1 carries 2.
        for op in [4, 5, 6] {
            assert_eq!(at(&l, op).0, at(&l, 3).0);
            assert!(at(&l, op).1 < at(&l, op - 1).1);
        }
        assert_eq!(at(&l, 2).0, at(&l, 1).0);
        assert!(l.operators.iter().filter(|o| o.carrier).count() == 2);
    }

    #[test]
    fn a_shared_modulator_sits_between_what_it_feeds() {
        // Algorithm 22: 6 modulates 3, 4 and 5.
        let l = layout(22);
        let mid = (at(&l, 3).0 + at(&l, 5).0) / 2.0;
        assert!((at(&l, 6).0 - mid).abs() < 1e-6);
        assert!(at(&l, 6).1 < at(&l, 4).1);
    }

    #[test]
    fn no_two_boxes_overlap_in_any_algorithm() {
        for n in 1..=32 {
            let l = layout(n);
            for a in &l.operators {
                for b in &l.operators {
                    if a.op < b.op {
                        assert!(
                            (a.x - b.x).abs() > 1e-3 || (a.y - b.y).abs() > 1e-3,
                            "algorithm {n}: {} and {} overlap",
                            a.op,
                            b.op
                        );
                    }
                }
            }
        }
    }
}

//! A growth trace in cells relative to the root. Neither viewport nor styling
//! affects the random stream, so a resize only needs to project the same prefix.

use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Wood(&'static str),
    Leaf(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub x: i32,
    pub y: i32,
    pub mark: Mark,
    pub light: bool,
}

struct Shoot {
    x: i32,
    y: i32,
}

struct Tree<'a> {
    state: u64,
    multiplier: i32,
    life: i32,
    trace: &'a mut Vec<Step>,
}

impl Tree<'_> {
    // SplitMix64: a fixed stream, including for seed zero.
    fn roll(&mut self, sides: u32) -> i32 {
        self.state = self.state.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((z ^ (z >> 31)) % u64::from(sides)) as i32
    }

    fn wood(&mut self, at: &Shoot, shape: &'static str) {
        let light = self.roll(2) == 0;
        self.trace.push(Step {
            x: at.x,
            y: at.y,
            mark: Mark::Wood(shape),
            light,
        });
    }

    // Start each spray at the tip, then fan out into shorter, ragged rows.
    fn foliage(&mut self, tip: &Shoot) {
        let radius = 3 + self.roll(4) + self.multiplier / 5;
        let skew = self.roll(3) - 1;
        for dy in [0i32, 1, -1, 2, -2, 3] {
            let width = radius - dy.abs() - self.roll(2);
            for i in 0..=2 * width {
                let dx = if i % 2 == 0 { i / 2 } else { -(i + 1) / 2 };
                if i > 0 && self.roll(10) < 1 + dy.abs() {
                    continue;
                }
                let light = self.roll(6) < 2 + dy;
                let leaf = self.roll(1 << 30) as u32;
                self.trace.push(Step {
                    x: tip.x + dx + dy * skew,
                    y: (tip.y + dy).max(1),
                    mark: Mark::Leaf(leaf),
                    light,
                });
            }
        }
    }

    fn branch(&mut self, root: &Shoot, side: i32, length: i32) {
        let mut tip = Shoot {
            x: root.x,
            y: root.y,
        };
        for i in 0..length {
            let rise = match self.roll(10) {
                0 if tip.y > 3 => -1,
                1..=3 => 1,
                _ => 0,
            };
            tip.y += rise;
            tip.x += side * if rise == 0 && self.roll(3) == 0 { 2 } else { 1 };
            // The tip is the outermost cell, not the start of the glyph.
            match rise * side {
                1 => self.wood(&tip, "/"),
                -1 => self.wood(&tip, "\\"),
                _ if side < 0 => self.wood(&tip, "\\_"),
                _ => self.wood(
                    &Shoot {
                        x: tip.x - 1,
                        y: tip.y,
                    },
                    "_/",
                ),
            }
            if i == length / 2 && length >= 10 && self.roll(2) == 0 {
                let fork = Shoot {
                    x: tip.x,
                    y: tip.y + 1,
                };
                self.wood(&fork, "/|");
                self.branch(&fork, side, length / 3);
            }
        }
        self.foliage(&tip);
    }

    fn spacing(&mut self) -> i32 {
        // Default multiplier 5 keeps the old 2..5 spacing.
        ((2 + self.roll(3)) * 5 / self.multiplier.max(1)).max(1)
    }

    fn trunk(&mut self) {
        let mut tip = Shoot { x: 0, y: 0 };
        let height = (self.life * 3 / 8).clamp(3, 90) + self.roll(5);
        let mut side = 2 * self.roll(2) - 1;
        let mut next = self.spacing();
        let mut lean = self.roll(3) - 1;
        self.wood(&tip, "/~");
        while tip.y < height {
            if self.roll(3) == 0 {
                lean = self.roll(3) - 1;
            }
            let dx = if self.roll(2) == 0 {
                lean
            } else {
                self.roll(3) - 1
            };
            tip.x += dx;
            tip.y += 1;
            self.wood(
                &tip,
                match dx {
                    -1 => "\\|",
                    0 => "/|\\",
                    _ => "|/",
                },
            );
            if self.roll(3) != 0 {
                tip.x += self.roll(3) - 1;
                self.wood(&tip, "/~");
            }
            if tip.y == next && tip.y < height - 1 {
                let length = height - tip.y + 2 + self.roll(6);
                self.branch(&tip, side, length);
                side = -side;
                next += self.spacing();
            }
            if tip.y == height * 2 / 3 && self.roll(3) != 0 {
                let mut fork = Shoot { x: tip.x, y: tip.y };
                while fork.y < height {
                    fork.x += side * self.roll(2);
                    fork.y += 1;
                    self.wood(&fork, if side < 0 { "\\|" } else { "|/" });
                }
                self.foliage(&fork);
            }
        }
        self.foliage(&tip);
    }
}

pub fn grow(seed: u64, multiplier: i32, life: i32, trace: &mut Vec<Step>) {
    trace.clear();
    Tree { state: seed, multiplier, life, trace }.trunk();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_including_leaf_choices_after_reusing_storage() {
        let mut first = Vec::new();
        let mut replay = Vec::new();
        for seed in [0, 1, 42, u64::MAX] {
            grow(seed, 5, 32, &mut first);
            grow(!seed, 5, 32, &mut replay);
            assert_ne!(first, replay);
            grow(seed, 5, 32, &mut replay);
            assert_eq!(first, replay);
        }
    }

    #[test]
    fn multiplier_and_life_change_growth() {
        let mut small = Vec::new();
        let mut big = Vec::new();
        grow(42, 1, 1, &mut small);
        grow(42, 20, 200, &mut big);
        assert!(big.len() > small.len() * 4, "{} vs {}", big.len(), small.len());
        assert!(small.iter().all(|s| s.y >= 0));
    }

    #[test]
    fn wood_always_attaches_to_existing_growth() {
        let mut trace = Vec::new();
        for seed in 0..128 {
            grow(seed, 5, 32, &mut trace);
            let mut cells = std::collections::HashSet::from([(0, 0)]);
            for step in &trace {
                if let Mark::Wood(shape) = step.mark {
                    let end = step.x + shape.len() as i32;
                    assert!(
                        (step.x - 1..=end)
                            .any(|x| (step.y - 1..=step.y + 1).any(|y| cells.contains(&(x, y)))),
                        "seed {seed}: {step:?}"
                    );
                    cells.extend((step.x..end).map(|x| (x, step.y)));
                }
            }
        }
    }

    #[test]
    fn branches_reach_both_sides_and_never_grow_under_the_root() {
        let mut trace = Vec::new();
        let mut total = 0;
        for seed in 0..1024 {
            grow(seed, 5, 32, &mut trace);
            assert_eq!((trace[0].x, trace[0].y), (0, 0));
            assert!(trace.iter().all(|s| s.y >= 0));
            for side in [-1, 1] {
                assert!(
                    trace
                        .iter()
                        .any(|s| matches!(s.mark, Mark::Leaf(_)) && s.x * side > 0),
                    "seed {seed}"
                );
            }
            total += trace.len();
        }
        println!("1024 seeds, {total} steps");
    }
}

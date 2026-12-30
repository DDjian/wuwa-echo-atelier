use super::*;
#[derive(Clone)]
pub struct Signal {
    pub training: bool,
    ink: Vec<Vec<u8>>,
}
impl Signal {
    pub fn detect(images: &[RgbImage; 2], s: f32) -> Option<Self> {
        // The full character XP rule spans the name and MAX columns, unlike
        // the short enhancement level label. Check before either card ROI.
        if (114..122).any(|y| {
            (30..375)
                .step_by(4)
                .filter(|&x| {
                    let [r, g, b] = images[1]
                        .get_pixel((x as f32 * s) as u32, (y as f32 * s) as u32)
                        .0;
                    r > 180 && g > 170 && b > 130
                })
                .count()
                >= 78
        }) {
            return None;
        }
        for (i, im) in images.iter().enumerate() {
            let training = i == 1;
            let mut ink = vec![];
            // Page anchors are sampled in the reference viewport.
            let bands = if training {
                [
                    (14, 12, 245, 40),
                    (14, 65, 76, 32),
                    (50, 129, 188, 32),
                    (350, 129, 135, 32),
                    (380, 174, 105, 32),
                ]
            } else {
                [
                    (15, 12, 232, 38),
                    (295, 14, 72, 32),
                    (16, 57, 119, 28),
                    (275, 104, 107, 32),
                    (302, 142, 80, 32),
                ]
            };
            let mut band = |x, y, w, h| {
                let mut pixels = Vec::with_capacity((w * h) as usize);
                for yy in y..y + h {
                    for xx in x..x + w {
                        let p = im.get_pixel((xx as f32 * s) as u32, (yy as f32 * s) as u32);
                        let [r, g, b] = p.0;
                        let white = r > 197 && g > 197 && b > 155;
                        // SDR gold (including COST) can peak at only 153 blue.
                        let gold = r > 180 && g > 170 && b > 105 && r >= g && g - 20 > b;
                        pixels.push((white || gold) as u8)
                    }
                }
                let count = pixels.iter().map(|&v| v as usize).sum::<usize>();
                ink.push(pixels);
                count
            };
            let counts = bands.map(|(x, y, w, h)| band(x, y, w, h));
            let hits = counts.map(|n| n > 42);
            // Material previews can shift one value out of its ordinary column.
            // Training has a compact +level on the left, not a wide row of text.
            if training && counts[1] > 1100 {
                continue;
            }
            if !hits[..3].iter().all(|v| *v)
                || !(hits[3] && hits[4] || training && (hits[3] || hits[4]))
            {
                // One dim/missing anchor on the right is not evidence that the
                // inventory grid on the left is an enhancement panel.
                if !training && hits.iter().filter(|&&hit| hit).count() == 4 {
                    return None;
                }
                continue;
            }
            for j in 0..5 {
                let y = if training { 234 + 45 * j } else { 196 + 36 * j };
                // Wings move behind detail labels. Use the five right-aligned
                // rolls plus the header and main stat to detect a new card.
                if training {
                    // Locked labels are grey. Their empty value column contains
                    // only animated scenery, never evidence of a card change.
                    let active = band(60, y - 10, 117, 20) > 42;
                    // A wing can also pass behind an unlocked value. Digits do
                    // not extend into the gutters between consecutive rows.
                    let wing = [y - 17, y + 17].into_iter().any(|yy| {
                        (380..480)
                            .filter(|&xx| {
                                let [r, g, b] = im
                                    .get_pixel((xx as f32 * s) as u32, (yy as f32 * s) as u32)
                                    .0;
                                r > 180 && g > 170 && b > 105
                            })
                            .count()
                            >= 12
                    });
                    // Keep an empty slot so later rows retain their positions.
                    band(380, y - 10, if active && !wing { 100 } else { 0 }, 20);
                } else {
                    band(283, y - 10, 100, 20);
                }
            }
            if !training {
                band(58, 107, 139, 24);
                band(18, 836, 225, 28);
            }
            return Some(Self { training, ink });
        }
        None
    }
    pub fn changed(&self, other: &Self) -> bool {
        if self.training != other.training {
            return true;
        }
        let mut changed = 0;
        for (a, b) in self.ink.iter().zip(&other.ink) {
            // No comparison is possible through an occluded column. The gate
            // requests a fresh read when a masked baseline becomes visible.
            if a.is_empty() || b.is_empty() {
                continue;
            }
            let (mut lost, mut gained) = (0usize, 0usize);
            for (&x, &y) in a.iter().zip(b) {
                lost += usize::from(x > y);
                gained += usize::from(y > x);
            }
            // A cursor mostly adds white. Replaced glyphs lose and gain ink together.
            let delta = lost + gained;
            if delta >= 220 || (lost.min(gained) >= 28 && delta >= 88 && delta * 100 >= a.len() * 2)
            {
                return true;
            }
            if delta >= 65 && delta * 100 >= a.len() * 2 {
                changed += 1;
            }
        }
        changed >= 2
    }
}
#[derive(Default)]
pub struct Gate {
    baseline: Option<Signal>,
    detail_misses: Option<u8>,
    candidate: Option<(Signal, u8)>,
    missing: Option<std::time::Instant>,
}
#[derive(PartialEq, Debug)]
pub enum Action {
    Wait,
    Hide,
    Read,
    Stable,
}
impl Gate {
    // Keep the change guard armed: two later contradictory reads still expire
    // the old card even if the pixel signature has not changed again.
    pub fn confirm_occlusion(&mut self) {
        self.detail_misses = Some(0);
    }
    // Only count fresh OCR results after a confirmed equipment signature change.
    pub fn discard_stale_detail(&mut self, parsed: bool) -> bool {
        if parsed {
            self.detail_misses = None;
        }
        if let Some(misses) = &mut self.detail_misses {
            *misses += 1;
            if *misses == 2 {
                self.detail_misses = None;
                return true;
            }
        }
        false
    }
    pub fn observe(&mut self, signal: Option<&Signal>, now: std::time::Instant) -> Action {
        let Some(signal) = signal else {
            self.candidate = None;
            if self.baseline.is_some()
                && now.duration_since(*self.missing.get_or_insert(now))
                    >= std::time::Duration::from_millis(180)
            {
                self.baseline = None;
                self.detail_misses = None;
                return Action::Hide;
            }
            return Action::Wait;
        };
        self.missing = None;
        if self.baseline.as_ref().is_some_and(|b| {
            !b.changed(signal)
                && !b
                    .ink
                    .iter()
                    .zip(&signal.ink)
                    .any(|(old, new)| old.is_empty() && !new.is_empty())
        }) {
            self.candidate = None;
            return Action::Stable;
        }
        let count = match &self.candidate {
            Some((c, n)) if !c.changed(signal) => n + 1,
            _ => 1,
        };
        if count < if self.baseline.is_none() { 2 } else { 3 } {
            self.candidate = Some((signal.clone(), count));
            return Action::Wait;
        }
        self.detail_misses = (!signal.training && self.baseline.is_some()).then_some(0);
        self.baseline = Some(signal.clone());
        self.candidate = None;
        Action::Read
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    #[test]
    fn sdr_detail_beats_inventory_and_ignores_moving_wings() {
        for s in [0.96, 1.28, 1.92] {
            let mut images = [DETAIL, TRAIN].map(|roi| {
                let Region(_, _, w, h) = roi.scale(s);
                RgbImage::new(w, h)
            });
            let paint = |im: &mut RgbImage, x, y, w, h, rgb| {
                for j in y..y + h {
                    for i in x..x + w {
                        im.put_pixel(
                            (i as f32 * s) as u32,
                            (j as f32 * s) as u32,
                            image::Rgb(rgb),
                        );
                    }
                }
            };
            let white = [245; 3];
            for (x, y) in [(25, 20), (22, 70), (55, 136), (360, 136), (390, 180)] {
                paint(&mut images[1], x, y, 15, 12, white);
            }
            assert!(Signal::detect(&images, s).unwrap().training);
            for (x, y) in [(25, 20), (304, 20), (310, 110), (310, 150)] {
                paint(&mut images[0], x, y, 15, 12, white);
            }
            assert!(Signal::detect(&images, s).is_none());
            paint(&mut images[0], 25, 62, 18, 12, [224, 215, 153]);
            let detail = Signal::detect(&images, s).unwrap();
            assert!(!detail.training);
            paint(&mut images[0], 50, 180, 150, 180, white);
            assert!(!detail.changed(&Signal::detect(&images, s).unwrap()));
            paint(&mut images[0], 316, 188, 25, 15, white);
            assert!(detail.changed(&Signal::detect(&images, s).unwrap()));
        }
    }

    #[test]
    fn only_confirmed_equipment_changes_expire_on_two_failed_reads() {
        let mut g = Gate::default();
        let t = Instant::now();
        let mut signal = Signal {
            training: false,
            ink: vec![vec![0; 2400]; 5],
        };
        for (training, ink, parsed, expire) in [
            (false, 0, true, false),
            (false, 1, false, true),
            (false, 0, true, false),
            (true, 1, false, false),
        ] {
            signal.training = training;
            for band in &mut signal.ink {
                band[..150].fill(ink);
            }
            let mut action = Action::Wait;
            for _ in 0..3 {
                action = g.observe(Some(&signal), t);
                if action == Action::Read {
                    break;
                }
            }
            assert_eq!(action, Action::Read);
            assert!(!g.discard_stale_detail(false));
            assert_eq!(g.observe(Some(&signal), t), Action::Stable);
            assert_eq!(g.discard_stale_detail(parsed), expire);
            assert!(!g.discard_stale_detail(false));
        }
    }
    #[test]
    fn cursor_noise_and_frame_confirmation() {
        let mut g = Gate::default();
        let t = Instant::now();
        let a = Signal {
            training: true,
            ink: vec![vec![0; 2400]; 5],
        };
        assert_eq!(g.observe(Some(&a), t), Action::Wait);
        assert_eq!(g.observe(Some(&a), t), Action::Read);
        let mut cursor = a.clone();
        for y in 0..12 {
            cursor.ink[3][100 * y..100 * y + 12].fill(1);
        }
        assert_eq!(g.observe(Some(&cursor), t), Action::Stable);
        let mut next = a.clone();
        next.ink[1][..150].fill(1);
        next.ink[3][..150].fill(1);
        assert_eq!(g.observe(Some(&next), t), Action::Wait);
        assert_eq!(g.observe(Some(&a), t), Action::Stable);
        for expected in [Action::Wait, Action::Wait, Action::Read, Action::Stable] {
            assert_eq!(g.observe(Some(&next), t), expected);
        }
        assert_eq!(g.observe(None, t), Action::Wait);
        assert_eq!(g.observe(Some(&next), t), Action::Stable);
        assert_eq!(g.observe(None, t), Action::Wait);
        assert_eq!(
            g.observe(None, t + Duration::from_millis(190)),
            Action::Hide
        );
    }
}

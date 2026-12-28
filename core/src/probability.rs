use super::{rolls, Profile};
use serde::Serialize;
use std::collections::BTreeMap;

pub const TYPES: [&str; 13] = [
    "暴击",
    "暴击伤害",
    "攻击",
    "生命",
    "防御",
    "小攻击",
    "小生命",
    "小防御",
    "共鸣效率",
    "解放伤害",
    "普攻伤害",
    "重击伤害",
    "技能伤害",
];
// Common denominator: lcm(103,300). Equal total mass for every type, including 4-tier flats.
const ONE: u128 = 30900;
fn weights(k: &str) -> (&'static [u128], u128) {
    match k {
        "暴击" | "暴击伤害" => (&[70, 70, 70, 24, 24, 24, 9, 9], 103),
        "小攻击" => (&[7, 54, 39, 3], 300),
        "小防御" => (&[15, 46, 33, 9], 300),
        _ => (&[7, 8, 21, 25, 18, 15, 6, 3], 300),
    }
}
fn choose(n: usize, k: usize) -> u128 {
    if k > n {
        return 0;
    }
    (0..k).fold(1, |c, i| c * (n - i) as u128 / (i + 1) as u128)
}
fn pct(h: u128, n: u128) -> String {
    let v = (1000 * h + n / 2) / n;
    match v {
        0 if h > 0 => "<0.1%".into(),
        1000 if h < n => ">99.9%".into(),
        _ => format!("{}.{:01}%", v / 10, v % 10),
    }
}
#[derive(Serialize, Debug, Clone)]
pub struct Forecast {
    pub chance: String,
    pub ratio: Option<String>,
    pub ceiling: String,
    pub crit: String,
    pub effective: String,
    pub advice: &'static str,
}
impl Forecast {
    pub fn conclusion(&self) -> String {
        match (self.advice, self.ratio.as_deref()) {
            ("继续", Some("1.0×")) => "继续 · 持平白胚".into(),
            ("继续", Some(r)) => format!("继续 · 超白胚 {r}"),
            ("偏低 · 慎继续", Some(r)) => format!("偏低 · 仅白胚 {r}"),
            ("建议停手 · 不如换胚", Some(r)) => format!("建议停手 · 仅白胚 {r}"),
            _ => self.advice.into(),
        }
    }
}
// Descending slot count makes selecting a type twice impossible. Scores are raw numerators.
fn distribution(pool: &[(&str, u64)], k: usize) -> BTreeMap<u64, u128> {
    let mut dp = vec![BTreeMap::new(); k + 1];
    dp[0].insert(0, 1);
    for &(name, w) in pool {
        let (prob, scale) = weights(name);
        let mut outcomes = BTreeMap::<u64, u128>::new();
        for (&v, &m) in rolls(name).iter().zip(prob) {
            *outcomes.entry(v as u64 * w * 100).or_default() += m * scale;
        }
        for j in (1..=k).rev() {
            let (prev, next) = dp.split_at_mut(j);
            for (&a, &mass) in &prev[j - 1] {
                for (&b, &p) in &outcomes {
                    *next[0].entry(a + b).or_default() += mass * p;
                }
            }
        }
    }
    dp.pop().unwrap()
}
fn odds(pool: &[(&str, u64)], k: usize, raw: u64, base: u64, target: u64) -> (u128, u64) {
    let dist = distribution(pool, k);
    let upper = (raw + dist.last_key_value().unwrap().0) / base;
    let hits = dist
        .iter()
        .rev()
        .take_while(|(x, _)| (raw + **x) / base >= target)
        .map(|(_, v)| *v)
        .sum();
    (hits, upper)
}

// Cache only the two scalars, keyed by actual scoring inputs so a rules update
// or a different variant cannot reuse stale probabilities. No lock on the OCR path.
fn fresh_odds(weights: [u64; 13], mains: u64, base: u64, target: u64) -> (u128, u64) {
    type Key = ([u64; 13], u64, u64, u64);
    thread_local! {
        static CACHE: std::cell::RefCell<BTreeMap<Key, (u128,u64)>> = const { std::cell::RefCell::new(BTreeMap::new()) };
    }
    CACHE.with_borrow_mut(|cache| {
        let key = (weights, mains, base, target);
        if let Some(&result) = cache.get(&key) {
            return result;
        }
        let pool = TYPES.into_iter().zip(weights).collect::<Vec<_>>();
        let result = odds(&pool, 5, mains, base, target);
        if cache.len() >= 256 {
            cache.clear();
        }
        cache.insert(key, result);
        result
    })
}

fn relative(opened: usize, hits: u128, fresh: u128) -> (u128, u128) {
    // Cancel ONE^k before cross multiplication. Unreduced products exceed u128.
    let k = 5 - opened;
    let cur = hits * choose(13, 5) * ONE.pow(opened as u32);
    let baseline = fresh * choose(13 - opened, k);
    (cur, baseline)
}
fn ratio(cur: u128, baseline: u128) -> Option<String> {
    if baseline == 0 || cur == 0 {
        return None;
    }
    if cur > 99 * baseline {
        return Some(">99×".into());
    }
    let tenths = (cur * 10 + baseline / 2) / baseline;
    Some(if tenths == 0 {
        "<0.1×".into()
    } else {
        format!("{}.{}×", tenths / 10, tenths % 10)
    })
}
fn compare(opened: usize, cur: u128, baseline: u128) -> &'static str {
    if cur >= baseline {
        "继续"
    } else if opened == 1 && cur * 2 >= baseline {
        "偏低 · 慎继续"
    } else {
        "建议停手 · 不如换胚"
    }
}

pub fn forecast(
    p: &Profile,
    base: u64,
    opened: &[(&str, u32)],
    raw: u64,
    target: u64,
) -> Option<Forecast> {
    let k = 5 - opened.len();
    let mut pool = vec![];
    let mut weights = [0; 13];
    for (i, name) in TYPES.into_iter().enumerate() {
        let &weight = p.sub.get(name)?;
        if weight > 100000000 {
            return None;
        }
        weights[i] = weight;
        if !opened.iter().any(|r| r.0 == name) {
            pool.push((name, weight))
        }
    }
    let n = pool.len();
    let total = choose(n, k) * ONE.pow(k as u32);
    let (hits, upper) = if opened.is_empty() {
        fresh_odds(weights, raw, base, target)
    } else {
        odds(&pool, k, raw, base, target)
    };
    let missing: Vec<_> = pool
        .iter()
        .filter(|(s, _)| matches!(*s, "暴击" | "暴击伤害"))
        .collect();
    let crit = match missing.as_slice() {
        [] => "已双暴 ✓".into(),
        [(name, _)] => format!(
            "下条{} {}",
            if *name == "暴击" {
                "暴击"
            } else {
                "暴伤"
            },
            pct(1, n as u128)
        ),
        _ if k >= 2 => format!("下条出暴 {}", pct(2, n as u128)),
        _ => "余槽不足双暴".into(),
    };
    let invalid = pool.iter().filter(|(_, w)| *w == 0).count();
    // Subtract unrounded rolls, retaining projected mains and cent rounding.
    let (cur, baseline) = if opened.is_empty() || hits == 0 {
        (0, 0)
    } else {
        let mains = opened.iter().try_fold(raw, |acc, &(key, v)| {
            acc.checked_sub(v as u64 * p.sub[key] * 100)
        })?;
        let (fresh, _) = fresh_odds(weights, mains, base, target);
        relative(opened.len(), hits, fresh)
    };
    let advice = if raw / base >= target {
        "已达标 · 保留"
    } else if upper < target {
        "建议停手 · 上限不足"
    } else if opened.is_empty() {
        "可开胚"
    } else if opened.len() >= 2 && opened.iter().all(|(key, _)| p.sub[*key] == 0) {
        "建议停手 · 前二全歪"
    } else {
        compare(opened.len(), cur, baseline)
    };
    Some(Forecast {
        chance: pct(hits, total),
        ratio: ratio(cur, baseline),
        ceiling: super::number(upper),
        crit,
        effective: pct((n - invalid) as u128, n as u128),
        advice,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Rules, View};
    #[test]
    fn falcon_stop_loss() {
        let rules = Rules::baseline();
        let evaluate = |sub: &[(&str, u32)]| {
            let mut rows = vec![("攻击", 156), ("小攻击", 520)];
            rows.extend_from_slice(sub);
            let View::Growing { forecast, .. } = rules.sample(1210, 3, sub.len(), &rows) else {
                panic!()
            };
            forecast
        };
        assert_eq!(evaluate(&[("小攻击", 300)]).advice, "偏低 · 慎继续");
        let fresh = evaluate(&[]);
        assert_eq!(fresh.advice, "可开胚");
        assert!(fresh.ratio.is_none());
        let missed = evaluate(&[("重击伤害", 64), ("防御", 100)]);
        assert!(missed.ratio.is_some());
        assert_eq!(missed.crit, "下条出暴 18.2%");
        assert_eq!(missed.chance, "<0.1%");
        assert_eq!(missed.ceiling, "40.12");
        assert_eq!(missed.conclusion(), "建议停手 · 前二全歪");
        let good = evaluate(&[("暴击伤害", 162), ("小攻击", 400)]);
        assert_eq!(good.advice, "继续");
        assert_eq!(
            evaluate(&[("暴击", 63), ("小攻击", 400), ("攻击", 86)]).crit,
            "下条暴伤 10.0%"
        );
        assert_eq!(evaluate(&[("重击伤害", 64)]).advice, "建议停手 · 不如换胚");
    }

    #[test]
    fn conclusion_preserves_specific_reasons() {
        let View::Growing { mut forecast, .. } =
            Rules::baseline().sample(1210, 3, 0, &[("攻击", 60), ("小攻击", 200)])
        else {
            panic!()
        };
        assert_eq!(forecast.conclusion(), "可开胚");
        for (advice, ratio, expected) in [
            ("继续", "5.3×", "继续 · 超白胚 5.3×"),
            ("继续", "1.0×", "继续 · 持平白胚"),
            ("偏低 · 慎继续", "0.7×", "偏低 · 仅白胚 0.7×"),
            ("建议停手 · 不如换胚", "<0.1×", "建议停手 · 仅白胚 <0.1×"),
            ("主词条不对 · 建议停手", "0.3×", "主词条不对 · 建议停手"),
        ] {
            forecast.advice = advice;
            forecast.ratio = Some(ratio.into());
            assert_eq!(forecast.conclusion(), expected);
        }
    }
    #[test]
    fn exact_half_and_equality() {
        // One opened slot: 1287 / 495 = 13 / 5, and one fewer roll denominator.
        let compare = |opened, hits, fresh| {
            let (cur, base) = relative(opened, hits, fresh);
            compare(opened, cur, base)
        };
        assert_eq!(ratio(0, 1), None);
        assert_eq!(ratio(1, 0), None);
        assert_eq!(ratio(105, 20).as_deref(), Some("5.3×"));
        assert_eq!(ratio(100, 1).as_deref(), Some(">99×"));
        let fresh = 26 * ONE;
        assert_eq!(compare(1, 4, fresh), "建议停手 · 不如换胚");
        assert_eq!(compare(1, 5, fresh), "偏低 · 慎继续");
        assert_eq!(compare(1, 9, fresh), "偏低 · 慎继续");
        assert_eq!(compare(1, 10, fresh), "继续");
        for opened in 1..=4 {
            let max = choose(13 - opened, 5 - opened) * ONE.pow((5 - opened) as u32);
            let full = choose(13, 5) * ONE.pow(5);
            assert_eq!(compare(opened, max, full), "继续");
            if opened >= 2 {
                assert_eq!(compare(opened, max - 1, full), "建议停手 · 不如换胚");
            }
        }
    }

    #[test]
    fn exhaustive_pairs() {
        let pool = [
            ("小攻击", 500),
            ("小防御", 0),
            ("暴击", 10000),
            ("攻击", 5500),
        ];
        // Ordered draw paths, independent of the subset recurrence.
        let mut brute = BTreeMap::<u64, u128>::new();
        for &(a, wa) in &pool {
            for &(b, wb) in &pool {
                if a == b {
                    continue;
                }
                let (pa, sa) = weights(a);
                let (pb, sb) = weights(b);
                for (i, &x) in rolls(a).iter().enumerate() {
                    for (j, &y) in rolls(b).iter().enumerate() {
                        *brute
                            .entry((x as u64 * wa + y as u64 * wb) * 100)
                            .or_default() += pa[i] * sa * pb[j] * sb;
                    }
                }
            }
        }
        let dp = distribution(&pool, 2);
        assert_eq!(dp.len(), brute.len());
        for (s, p) in dp {
            assert_eq!(brute[&s], p * 2)
        }
        for k in 1..=5 {
            let types = TYPES.map(|s| (s, 0));
            assert_eq!(
                distribution(&types, k)[&0],
                choose(13, k) * ONE.pow(k as u32)
            );
        }
    }
    #[test]
    fn three_slots_open() {
        let mut r = Rules::baseline();
        let View::Growing { forecast: f, .. } = r.samples().pop().unwrap() else {
            panic!()
        };
        println!("{f:?}");
        assert_eq!(f.crit, "下条暴击 10.0%");
        assert_eq!(f.effective, "40.0%"); // 4 positive types among 10 remaining
        assert_eq!(f.advice, "继续");
        // 19.20 + max crit + max flat ATK or ATK%. Efficiency alone cannot bridge the gap.
        let initial = 180u64 * 2000 + 138 * 5000 + 116 * 3575;
        let mut chance = 0.;
        for (i, cp) in [70., 70., 70., 24., 24., 24., 9., 9.].iter().enumerate() {
            for (vals, weights, w) in [
                (vec![300, 400, 500, 600], vec![7, 54, 39, 3], 500),
                (
                    vec![64, 71, 79, 86, 94, 101, 109, 116],
                    vec![7, 8, 21, 25, 18, 15, 6, 3],
                    5500,
                ),
            ] {
                for (v, m) in vals.iter().zip(weights) {
                    if initial + (63 + i as u64 * 6) * 10000 + v * w >= 35 * 76254 {
                        chance += cp * m as f64 / (300. * 103. * 45.)
                    }
                }
            }
        }
        assert_eq!(f.chance, format!("{:.1}%", chance * 100.));
        assert_eq!(
            f.ceiling,
            crate::number(((initial + 1050000 + 116 * 5500) * 100 / 76254) as u64)
        );
        r.profiles
            .iter_mut()
            .find(|p| p.role == 1410)
            .unwrap()
            .grades[0][3] = 4500;
        let View::Growing { forecast: f, .. } = r.samples().pop().unwrap() else {
            panic!()
        };
        assert!(f.advice.contains("上限不足"));
    }
    #[test]
    fn terminal_cases() {
        let r = Rules::baseline();
        let p = &r.profiles[0];
        let mut rows = vec![
            ("小生命", 4700),
            ("攻击", 64),
            ("小攻击", 300),
            ("防御", 81),
        ];
        let f = forecast(p, p.base[0], &rows, 0, 3500).unwrap();
        assert_eq!(f.crit, "余槽不足双暴");
        rows[0] = ("暴击", 63);
        rows[1] = ("暴击伤害", 138);
        let f = forecast(p, p.base[0], &rows, p.base[0] * 3500, 3500).unwrap();
        assert_eq!(f.crit, "已双暴 ✓");
        assert_eq!(f.advice, "已达标 · 保留");
        assert_eq!(f.chance, "100.0%");
    }
}

pub mod context;
pub mod desktop;
pub mod layout;
pub mod overview;
pub mod probability;
pub mod swap;
pub mod sync;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap as Map, BTreeSet as Set};
mod catalog;
pub mod update;
pub use catalog::*;
pub const GRADES: [&str; 6] = ["C", "B", "A", "S", "SS", "SSS"];
#[derive(Clone, Serialize, Deserialize)]
pub struct Item {
    pub role: u16,
    pub set: u16,
    pub cost: u8,
    pub phantom: bool,
    pub feather: bool,
    pub rows: Vec<(String, u32)>,
}
impl Item {
    pub fn wrong(&self, role: &Role) -> bool {
        self.rows.first().is_some_and(|(k, _)| {
            self.cost == 3 && k.ends_with("伤害") && !k.starts_with(&role.element)
        })
    }
}
#[derive(Serialize, Clone, Debug)]
pub struct Row {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<String>,
    pub label: String,
    pub value: String,
    pub class: &'static str,
    pub tier: usize,
    pub count: usize,
    pub score: String,
}
#[derive(Serialize, Clone, Debug)]
pub struct Card {
    pub role: String,
    pub cost: u8,
    pub score: String,
    pub grade: &'static str,
    pub rows: Vec<Row>,
}
#[derive(Serialize, Clone, Debug)]
#[serde(tag = "kind")]
pub enum View {
    Finished {
        card: Card,
    },
    Growing {
        card: Card,
        target: String,
        forecast: probability::Forecast,
    },
    Uncertain {
        reason: &'static str,
    },
}
// Values in tenths, including flat attributes. Only observed, supported rolls are accepted.
pub fn rolls(k: &str) -> &'static [u32] {
    match k {
        "暴击" => &[63, 69, 75, 81, 87, 93, 99, 105],
        "暴击伤害" => &[126, 138, 150, 162, 174, 186, 198, 210],
        "小生命" => &[3200, 3600, 3900, 4300, 4700, 5100, 5400, 5800],
        "小攻击" => &[300, 400, 500, 600],
        "小防御" => &[400, 500, 600, 700],
        "共鸣效率" => &[68, 76, 84, 92, 100, 108, 116, 124],
        "防御" => &[81, 90, 100, 109, 118, 128, 138, 147],
        "攻击" | "生命" | "重击伤害" | "技能伤害" | "解放伤害" | "普攻伤害" => {
            &[64, 71, 79, 86, 94, 101, 109, 116]
        }
        _ => &[],
    }
}
// Five-star +25, in tenths. XWUID role_info_change.phantom_main_value
// supplies percentages; fixed rows use the workbench's fully levelled values.
fn max_main(cost: u8, key: &str) -> Option<u32> {
    Some(match (cost, key) {
        (1, "攻击" | "防御") => 180,
        (1, "生命") => 228,
        (1, "小生命") => 22800,
        (
            3,
            "攻击" | "生命" | "冷凝伤害" | "热熔伤害" | "导电伤害" | "气动伤害" | "衍射伤害"
            | "湮灭伤害",
        ) => 300,
        (3, "防御") => 380,
        (3, "共鸣效率") => 320,
        (3, "小攻击") => 1000,
        (4, "攻击" | "生命") => 330,
        (4, "防御") => 418,
        (4, "暴击") => 220,
        (4, "暴击伤害") => 440,
        (4, "治疗效果") => 264,
        (4, "小攻击") => 1500,
        _ => return None,
    })
}
fn number(c: u64) -> String {
    format!("{}.{:02}", c / 100, c % 100)
}
impl Rules {
    pub fn profile(&self, x: &Item) -> Option<&Profile> {
        let modal = if x.phantom { "phantom" } else { "frost" };
        let variant = self
            .roles
            .get(&x.role)
            .and_then(|r| {
                r.conditions.iter().find(|c| {
                    c.modal.as_deref().is_none_or(|m| m == modal)
                        && c.set5.is_none_or(|id| id == 33 && x.feather)
                })
            })
            .map_or("calc", |c| c.variant.as_str());
        self.profiles
            .iter()
            .find(|p| p.role == x.role && p.variant == variant)
    }
    pub fn evaluate(&self, x: &Item, patch: &Patch) -> View {
        // Workbench items have no OCR level; opened rolls still rule out tuning.
        self.evaluate_at_level(x, patch, 0)
    }
    pub fn evaluate_at_level(&self, x: &Item, patch: &Patch, level: u8) -> View {
        self.compute(x, patch, level).unwrap_or(View::Uncertain {
            reason: "词条或模板待确认",
        })
    }
    fn compute(&self, x: &Item, patch: &Patch, level: u8) -> Option<View> {
        let (card, raw, p, line) = self.card(x)?;
        let observed = x.rows.len() - 2;
        if observed == 5 {
            return Some(View::Finished { card });
        }
        let goal = patch.goal(x.role);
        let s = line[GRADES.iter().position(|v| *v == goal)?];
        let opened = x.rows[2..]
            .iter()
            .map(|(k, v)| (k.as_str(), *v))
            .collect::<Vec<_>>();
        let base = p.base[[1, 3, 4].iter().position(|c| *c == x.cost)?];
        let mut forecast = probability::forecast(p, base, &opened, raw, s)?;
        if card.rows[0].class == "wrong_main" {
            forecast.advice = if level == 0 && observed == 0 {
                "主词条不对 · 先调频"
            } else {
                "主词条不对 · 建议停手"
            };
        }
        Some(View::Growing {
            card,
            target: format!("已开 {observed}/5 · 目标 {goal}（{} 分）", number(s)),
            forecast,
        })
    }
    fn card(&self, x: &Item) -> Option<(Card, u64, &Profile, [u64; 6])> {
        self.score_card(x, true)
    }
    fn score_card(&self, x: &Item, project: bool) -> Option<(Card, u64, &Profile, [u64; 6])> {
        let cost = x.cost;
        let ci = [1, 3, 4].iter().position(|c| *c == cost)?;
        let p = self.profile(x)?;
        let base = p.base[ci];
        let line = p.grades[ci];
        let role = self.roles.get(&x.role)?;
        if !(2..=7).contains(&x.rows.len())
            || x.rows[1].0 != if cost == 1 { "小生命" } else { "小攻击" }
            || base == 0
        {
            return None;
        }
        let input = x
            .rows
            .iter()
            .map(|(k, v)| (k.as_str(), *v))
            .collect::<Vec<_>>();
        let mut rows = vec![];
        let mut raw = 0;
        let mut seen = Set::new();
        for (i, &(k, v)) in input.iter().enumerate() {
            let main = i < 2;
            let Some(w) = (if main { p.main.get(&cost)? } else { &p.sub }).get(k) else {
                return None;
            };
            if v == 0 || v > 100000 || *w > 100000000 || !seen.insert((main, k)) {
                return None;
            }
            let (tier, count) = if main {
                (0, 0)
            } else {
                let t = rolls(k);
                let Some(j) = t.iter().position(|&n| n == v) else {
                    return None;
                };
                (j + 1, t.len())
            };
            let value = if k.starts_with('小') {
                (v / 10).to_string()
            } else {
                format!("{}.{:01}%", v / 10, v % 10)
            };
            let label = k.to_owned();
            let class = if i == 0 && (*w == 0 || x.wrong(role)) {
                "wrong_main"
            } else if p.s.contains(&label) {
                "valid_s"
            } else if p.a.contains(&label) {
                "valid_a"
            } else if p.b.contains(&label) {
                "valid_b"
            } else {
                "neutral"
            };
            // coefficient = weight / 5000000; base in 1/1000000. Normalize to 50 and truncate cents once.
            let final_value = if project && main && input.len() < 7 {
                max_main(cost, k)?.max(v)
            } else {
                v
            };
            let contribution = u64::from(final_value) * w * 100;
            let current = (final_value > v && contribution >= base)
                .then(|| number(u64::from(v) * w * 100 / base));
            raw += contribution;
            rows.push(Row {
                label,
                value,
                class,
                tier,
                count,
                score: number(if current.is_some() {
                    (contribution + base / 2) / base
                } else {
                    contribution / base
                }),
                current,
            });
        }
        // Apply the same cent boundary to projected totals, grades and probability.
        // Fully observed 151 cards keep the original truncation.
        if rows.iter().any(|r| r.current.is_some()) {
            raw += base / 2;
        }
        let cents = raw / base;
        let grade = GRADES[line.iter().rposition(|&v| cents >= v)?];
        Some((
            Card {
                role: role.name.clone(),
                cost,
                score: number(cents),
                grade,
                rows,
            },
            raw,
            p,
            line,
        ))
    }
    fn sample(&self, role: u16, cost: u8, observed: usize, rows: &[(&str, u32)]) -> View {
        assert_eq!(observed + 2, rows.len());
        self.evaluate(
            &Item {
                role,
                cost,
                set: 0,
                phantom: false,
                feather: false,
                rows: rows.iter().map(|&(k, v)| (k.to_owned(), v)).collect(),
            },
            &Patch::default(),
        )
    }
    pub fn samples(&self) -> Vec<View> {
        let a = [
            ("攻击", 180),
            ("小生命", 22800),
            ("暴击伤害", 138),
            ("小生命", 4700),
            ("解放伤害", 116),
            ("普攻伤害", 86),
            ("暴击", 93),
        ];
        vec![
            self.sample(1410, 1, 5, &a),
            self.sample(
                1306,
                1,
                5,
                &[
                    ("攻击", 180),
                    ("小生命", 22800),
                    ("小攻击", 400),
                    ("暴击", 75),
                    ("小防御", 600),
                    ("共鸣效率", 108),
                    ("暴击伤害", 138),
                ],
            ),
            self.sample(1407, 1, 5, &a),
            self.sample(
                1210,
                4,
                5,
                &[
                    ("暴击伤害", 440),
                    ("小攻击", 1500),
                    ("暴击", 81),
                    ("解放伤害", 94),
                    ("攻击", 79),
                    ("暴击伤害", 174),
                    ("普攻伤害", 109),
                ],
            ),
            self.sample(1410, 1, 3, &a[..5]),
        ]
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn references() {
        let r = crate::update::candidate();
        let samples = r.samples();
        for (v, (expected, g, lines, colors)) in samples.iter().zip([
            (
                "31.40",
                "A",
                ["4.72", "0.00", "9.04", "0.00", "5.43", "0.00", "12.19"],
                "snsnans",
            ),
            (
                "27.16",
                "B",
                ["4.63", "0.00", "2.57", "9.66", "0.00", "1.39", "8.89"],
                "snnsnbs",
            ),
            (
                "34.04",
                "A",
                ["4.78", "0.00", "9.17", "0.00", "4.83", "2.89", "12.36"],
                "snsnaas",
            ),
            (
                "37.52",
                "S",
                ["6.42", "2.18", "9.45", "4.22", "5.07", "10.15", "0.00"],
                "snsassn",
            ),
        ]) {
            let View::Finished { card: c } = v else {
                panic!("{v:?}")
            };
            assert_eq!(
                c.rows.iter().map(|r| r.score.as_str()).collect::<Vec<_>>(),
                lines
            );
            assert!(c.rows.iter().all(|row| row.current.is_none()));
            assert_eq!((&*c.score, c.grade), (expected, g));
            assert_eq!(
                c.rows
                    .iter()
                    .map(|r| match r.class {
                        "valid_s" => 's',
                        "valid_a" => 'a',
                        "valid_b" => 'b',
                        _ => 'n',
                    })
                    .collect::<String>(),
                colors
            );
            let json = serde_json::to_value(v).unwrap();
            assert_eq!(json.as_object().unwrap().len(), 2);
            assert_eq!(json["card"].as_object().unwrap().len(), 5);
        }
        for (i, tiers) in [
            (0, [2, 5, 8, 4, 6]),
            (1, [2, 3, 3, 6, 2]),
            (2, [2, 5, 8, 4, 6]),
        ] {
            let View::Finished { card } = &samples[i] else {
                panic!()
            };
            assert_eq!(
                card.rows.iter().map(|r| r.tier).collect::<Vec<_>>(),
                [vec![0, 0], tiers.to_vec()].concat()
            );
            assert_eq!(
                card.rows.iter().map(|r| r.count).collect::<Vec<_>>(),
                if i == 1 {
                    [0, 0, 4, 8, 4, 8, 8]
                } else {
                    [0, 0, 8, 8, 8, 8, 8]
                }
            );
        }
        let View::Growing { card, target, .. } = &samples[4] else {
            panic!()
        };
        assert_eq!(card.score, "19.20");
        assert!(target.contains("S（35.00 分）"));
        assert_eq!((card.rows[4].tier, card.rows[4].count), (8, 8));
    }
}
#[cfg(test)]
mod coverage {
    use super::*;
    #[test]
    fn weightless_main_overrides_positive_forecast() {
        let mut rules = Rules::baseline();
        let p = rules
            .profiles
            .iter_mut()
            .find(|p| p.role == 1210 && p.variant == "calc")
            .unwrap();
        p.main.get_mut(&3).unwrap().insert("攻击".into(), 0);
        for n in 0..=1 {
            let rows = [("攻击", 60), ("小攻击", 200), ("暴击", 105)];
            let View::Growing { card, forecast, .. } = rules.sample(1210, 3, n, &rows[..2 + n])
            else {
                panic!()
            };
            assert_eq!(card.rows[0].class, "wrong_main");
            assert_eq!(
                forecast.advice,
                if n == 0 {
                    "主词条不对 · 先调频"
                } else {
                    "主词条不对 · 建议停手"
                }
            );
        }
    }
    #[test]
    fn growing_all_roles() {
        let r = Rules::baseline();
        let mut p = Patch::default();
        p.target = Some("SS".into());
        for &role in r.roles.keys() {
            let mut x = Item {
                role,
                phantom: true,
                feather: false,
                set: 0,
                cost: 1,
                rows: vec![("攻击".into(), 180), ("小生命".into(), 22800)],
            };
            for key in probability::TYPES.iter().take(5) {
                let View::Growing {
                    target, forecast, ..
                } = r.evaluate(&x, &p)
                else {
                    panic!("role {role}")
                };
                assert!(target.contains("SS（39.00"));
                assert!(!forecast.ceiling.is_empty());
                x.rows.push((key.to_string(), rolls(key)[0]));
            }
            assert!(matches!(r.evaluate(&x, &p), View::Finished { .. }));
        }
    }
    #[test]
    fn cost_thresholds() {
        let mut r = Rules::baseline();
        for (i, cost) in [1, 3, 4].into_iter().enumerate() {
            let x = Item {
                role: 1410,
                cost,
                set: 20,
                phantom: false,
                feather: false,
                rows: vec![
                    ("攻击".into(), 180),
                    ((if cost == 1 { "小生命" } else { "小攻击" }).into(), 1000),
                ],
            };
            let (c, ..) = r.card(&x).unwrap();
            let score: u64 = c.score.replace('.', "").parse().unwrap();
            for diff in [-1, 0, 1] {
                let t = r.profiles.iter_mut().find(|p| p.role == 1410).unwrap();
                t.grades[i] = [0, 1, 2, score.checked_add_signed(diff).unwrap(), 4000, 4500];
                assert_eq!(
                    r.card(&x).unwrap().0.grade,
                    if diff > 0 { "A" } else { "S" }
                );
            }
        }
    }

    #[test]
    fn shadow_and_partial_forecast_use_both_final_mains() {
        let r = Rules::baseline();
        let View::Growing { card, forecast, .. } =
            r.sample(1210, 1, 0, &[("攻击", 36), ("小生命", 4560)])
        else {
            panic!()
        };
        println!("+0 {} {:?}", card.score, forecast);
        assert_eq!(
            (&*card.score, &*card.rows[0].score, &*forecast.ceiling),
            ("4.61", "4.61", "50.00")
        );
        assert_eq!(card.grade, "C");
        assert_eq!(card.rows[0].current.as_deref(), Some("0.92"));
        assert_eq!(card.rows[0].value, "3.6%");
        assert!(card.rows[1].current.is_none());
        assert_eq!(forecast.chance, "0.6%");
        assert_eq!(forecast.effective, "46.2%"); // 6/13, next slot only
        let partial = [
            ("热熔伤害", 204),
            ("小攻击", 680),
            ("共鸣效率", 116),
            ("防御", 109),
            ("小生命", 4300),
        ];
        let mut full = partial;
        full[0].1 = 300;
        full[1].1 = 1000;
        let View::Growing {
            card: a,
            forecast: f,
            ..
        } = r.sample(1213, 3, 3, &partial)
        else {
            panic!()
        };
        let View::Growing {
            card: b,
            forecast: g,
            ..
        } = r.sample(1213, 3, 3, &full)
        else {
            panic!()
        };
        println!("+15 {} {:?}", a.score, f);
        assert!(a.rows[..2].iter().all(|r| r.current.is_some()));
        assert!(b.rows.iter().all(|r| r.current.is_none()));
        assert_eq!(f.ceiling, "33.87");
        assert!((a.score.parse::<f32>().unwrap() - b.score.parse::<f32>().unwrap()).abs() < 0.011);
        assert_eq!((f.chance, f.ceiling), (g.chance, g.ceiling));
        for p in &r.profiles {
            for (&cost, keys) in &p.main {
                for k in keys.keys() {
                    assert!(max_main(cost, k).is_some(), "{cost} {k}");
                }
            }
        }
    }
}

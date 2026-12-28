use super::*;
use crate::swap::{counts, parse};
use serde_json::Value;

pub(crate) fn short_name(name: &str, limit: usize) -> String {
    let name = crate::swap::base(name).trim_start_matches("共鸣回响·");
    if name.chars().count() <= limit {
        name.into()
    } else {
        format!("{}…", name.chars().take(limit - 1).collect::<String>())
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub name: String,
    pub cost: u8,
    pub score: u64,
    pub grade: &'static str,
    pub issue: String,
    pub double: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Overview {
    pub role: String,
    pub total: Option<(u64, &'static str)>,
    pub sets: String,
    pub warning: bool,
    pub slots: Vec<Option<Slot>>,
    pub weakest: Option<usize>,
    pub advice: Vec<String>,
    pub stamp: String,
    pub panel: Option<(String, String)>,
    pub energy: Option<(String, bool)>,
}
fn total(cents: u64) -> (u64, &'static str) {
    let n = if cents > 24990 { 25000 } else { cents };
    (
        n,
        GRADES[[0, 12000, 15000, 17500, 19500, 21000]
            .iter()
            .rposition(|&k| n >= k)
            .unwrap()],
    )
}
fn set_id(e: &Value) -> u16 {
    e["set"]["groupId"]
        .as_u64()
        .and_then(|n| n.try_into().ok())
        .unwrap_or(0)
}
fn item(e: &Value, role: u16) -> Option<Item> {
    parse(
        e,
        &Item {
            role,
            set: set_id(e),
            cost: 0,
            phantom: true,
            feather: false,
            rows: vec![],
        },
    )
}
impl Rules {
    pub fn overview(&self, v: &Value, patch: &Patch) -> Option<Overview> {
        let id: u16 = v["roleId"].as_u64()?.try_into().ok()?;
        let spec = self.roles.get(&id)?;
        let role = &spec.name;
        let v = spec.preview(id, patch, v);
        let v = v.as_ref();
        let raw = v["slots"]
            .as_array()
            .filter(|a| a.len() == 5 && a.iter().any(|e| !e.is_null()))?;
        let ids = raw
            .iter()
            .map(|e| {
                (
                    self.canonical(set_id(e)),
                    e["name"].as_str().unwrap_or_default().to_owned(),
                )
            })
            .collect::<Vec<_>>();
        let (groups, dup) = counts(&ids);
        let mut complete = 0;
        let mut lines = vec![];
        for (g, names) in &groups {
            let Some(set) = self.sets.get(g) else {
                continue;
            };
            let n = names.len();
            let size = set.effects.keys().map(|&n| n as usize).max()?;
            let used = set
                .effects
                .keys()
                .map(|&n| n as usize)
                .filter(|&t| t <= n)
                .max()
                .unwrap_or(0);
            complete += used;
            lines.push((
                n,
                format!(
                    "{} {n}/{}",
                    set.name,
                    if used == n && groups.len() > 1 {
                        used
                    } else {
                        size
                    }
                ),
            ));
        }
        lines.sort_by(|a, b| b.0.cmp(&a.0));
        let missing = raw.iter().position(Value::is_null);
        let warning = dup || complete < 5 || missing.is_some();
        let mut sets = lines
            .iter()
            .take(2)
            .map(|x| x.1.as_str())
            .collect::<Vec<_>>()
            .join(" · ");
        if sets.is_empty() {
            sets = "合鸣待确认".into()
        }
        sets.push_str(if dup {
            " · 同名冲突"
        } else if missing.is_some() {
            " · 未装满"
        } else if warning {
            " · 未成套"
        } else {
            " ✓"
        });
        let mut crit_core = true;
        let slots = raw
            .iter()
            .map(|e| {
                let mut x = item(e, id)?;
                self.contextualize(&mut x, patch, v);
                x.feather = groups.get(&33).is_some_and(|names| names.len() == 5);
                let (card, raw, p, _) = self.score_card(&x, false)?;
                let score = raw / p.base[[1, 3, 4].iter().position(|&c| c == x.cost)?];
                let has = |key: &str| x.rows[2..].iter().any(|(k, _)| k == key);
                // Secondary A-tier crit on healers is not a target. Compare maximum
                // roll contributions because damage and rate use different scales.
                let peak = p
                    .sub
                    .iter()
                    .map(|(k, w)| w * u64::from(rolls(k).last().copied().unwrap_or(0)))
                    .max()
                    .unwrap_or(0);
                let core = ["暴击", "暴击伤害"].iter().all(|&k| {
                    (p.s.iter().chain(&p.a).any(|v| v == k))
                        && p.sub.get(k).is_some_and(|w| {
                            *w > 0 && w * 2 * u64::from(*rolls(k).last().unwrap()) >= peak
                        })
                });
                crit_core &= core;
                let double = has("暴击") && has("暴击伤害");
                let issue = if card.rows[0].class == "wrong_main" {
                    "主词条不适配".into()
                } else if let Some(l) = e["level"].as_u64().filter(|&l| l < 25) {
                    format!("尚未升满 +{l}")
                } else if !core {
                    "得分最低".into()
                } else if !has("暴击") && !has("暴击伤害") {
                    "缺双暴".into()
                } else if !has("暴击") {
                    "缺暴击".into()
                } else if !has("暴击伤害") {
                    "缺暴伤".into()
                } else {
                    "得分最低".into()
                };
                Some(Slot {
                    name: e["name"].as_str()?.into(),
                    cost: x.cost,
                    score,
                    grade: card.grade,
                    issue,
                    double,
                })
            })
            .collect::<Vec<_>>();
        if slots.iter().all(Option::is_none) {
            return None;
        }
        let total = slots
            .iter()
            .map(|s| Some(s.as_ref()?.score))
            .sum::<Option<u64>>()
            .map(total);
        let weakest = slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| Some((i, s.as_ref()?.score)))
            .min_by_key(|x| x.1)
            .map(|x| x.0);
        let mut advice = vec![];
        if let Some(i) = missing {
            advice.push(format!("先补齐第 {} 个空槽", i + 1))
        } else if let Some(i) = weakest {
            let slot = slots[i].as_ref()?;
            advice.push(format!(
                "{} ({}C) · {}",
                short_name(&slot.name, 5),
                slot.cost,
                slot.issue
            ));
        }
        if crit_core {
            let pieces = slots.iter().flatten().count();
            let lack = slots
                .iter()
                .flatten()
                .filter(|s| !s.double)
                .collect::<Vec<_>>();
            let mut msg = format!("双暴 {}/{}", pieces - lack.len(), pieces);
            if let Some(first) = lack.first() {
                msg.push_str(&format!(" · {}", short_name(&first.name, 5)));
                if lack.len() > 1 {
                    msg.push_str(&format!("等{}件", lack.len()));
                }
                msg.push_str("缺项");
            }
            advice.push(msg);
        }
        let ps = &v["panelScore"];
        let panel = ps["score"]
            .as_f64()
            .zip(ps["grade"].as_str())
            .map(|(n, g)| (format!("综合 {n:.1}"), g.to_owned()));
        let energy = energy_current(v)
            .zip(spec.goal_bp(id, patch, v).map(|g| g as f64 / 100.))
            .map(|(cur, goal)| {
                let status = if cur >= goal {
                    "✓".into()
                } else {
                    format!("差 {:.1}%", goal - cur)
                };
                (
                    format!(
                        "共效 {cur:.1}% / {} {goal}%  {status}",
                        if patch.energy.contains_key(&id) {
                            "目标"
                        } else {
                            "推荐"
                        }
                    ),
                    cur >= goal,
                )
            });
        if let Some(dir) = ps["improveDirs"].as_array().and_then(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .find(|k| crit_core || !k.contains('暴'))
        }) {
            advice.push(format!("提升 {}", dir.chars().take(12).collect::<String>()));
        }
        let stamp = v["snapshotMtime"]
            .as_u64()
            .and_then(|ms| {
                time::OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000).ok()
            })
            .and_then(|utc| utc.checked_add(time::Duration::hours(8)))
            .map(|t| {
                format!(
                    "{:02}-{:02} {:02}:{:02}",
                    t.month() as u8,
                    t.day(),
                    t.hour(),
                    t.minute()
                )
            })
            .unwrap_or_else(|| "时间未知".into());
        let role = match v["chainUnlockNum"].as_u64().filter(|&n| n <= 6) {
            Some(n) => format!("{role} · {n}链"),
            None => role.clone(),
        };
        let label = spec.branch_label(id, patch, v);
        let role = if label.is_empty() {
            role
        } else {
            format!("{role} · {label}")
        };
        Some(Overview {
            panel,
            energy,
            role,
            total,
            sets,
            warning,
            slots,
            weakest,
            advice,
            stamp,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn row(k: &str, v: &str) -> Value {
        json!({"attributeName":k,"attributeValue":v})
    }
    fn sample() -> Value {
        let slots=[4,3,3,1,1].into_iter().enumerate().map(|(i,c)|{
            let main=match c {4=>[row("暴击","22%"),row("攻击","150")],3=>[row("热熔伤害加成","30%"),row("攻击","100")],_=>[row("攻击","18%"),row("生命","2280")]};
            json!({"name":format!("测试{i}"),"cost":c,"level":25,"quality":5,"set":{"groupId":39},"main":main,"sub":[row("暴击","6.3%"),row("暴击伤害","12.6%")]})
        }).collect::<Vec<_>>();
        json!({"roleId":1213,"level":90,"breach":6,"chainUnlockNum":0,"weapon":{"level":90,"breach":6,"weaponId":21050126},"slots":slots,"panel":[row("共鸣效率","115.6%")],"snapshotMtime":0})
    }
    #[test]
    fn guide_without_panel_score() {
        let r = Rules::baseline();
        let mut v = sample();
        v["roleId"] = json!(1209);
        let mut p = Patch::default();
        let o = r.overview(&v, &p).unwrap();
        assert!(o.panel.is_none());
        assert_eq!(
            o.energy.unwrap(),
            ("共效 115.6% / 推荐 260%  差 144.4%".into(), false)
        );
        p.energy.insert(1209, 11500);
        assert!(r.overview(&v, &p).unwrap().energy.unwrap().1);
        assert_eq!(r.roles[&1102].goal_bp(1102, &p, &v), Some(13000));
        v["chainUnlockNum"] = json!(5);
        assert_eq!(r.roles[&1102].goal_bp(1102, &p, &v), Some(11000));
    }
    #[test]
    fn support_energy_without_crit_advice() {
        let mut v = sample();
        v["roleId"] = json!(1512);
        for e in v["slots"].as_array_mut().unwrap() {
            e["sub"] = json!([row("生命", "6.4%")]);
        }
        v["panelScore"] = json!({"score":114.2,"grade":"S","energyCurrent":111.6,"energyRecommended":125,"improveDirs":["暴击","共鸣效率"]});
        let o = Rules::baseline().overview(&v, &Patch::default()).unwrap();
        assert!(!o.advice.join("").contains('暴'), "{:?}", o.advice);
        assert_eq!(o.panel.unwrap().0, "综合 114.2");
        assert!(o.energy.unwrap().0.contains("差 13.4%"));
    }
    #[test]
    fn thresholds() {
        for (n, g) in [
            (0, "C"),
            (11999, "C"),
            (12000, "B"),
            (15000, "A"),
            (17500, "S"),
            (19500, "SS"),
            (21000, "SSS"),
            (24990, "SSS"),
        ] {
            assert_eq!(total(n), (n, g));
        }
        assert_eq!(total(24991), (25000, "SSS"));
    }
    #[test]
    fn current_scores_and_issues() {
        let r = Rules::baseline();
        let mut v = sample();
        let mut p = Patch::default();
        let o = r.overview(&v, &p).unwrap();
        assert!(!o.warning);
        assert_eq!(o.role, "安娜 · 0链 · 恒谐·默认");
        assert_eq!(o.stamp, "01-01 08:00");
        assert_eq!(o.advice[1], "双暴 5/5");
        assert_eq!(o.advice.len(), 2);
        let calc = |main: u64| (main + 63 * 12000000 + 126 * 5000000) * 100 / 93274000;
        assert_eq!(
            o.total,
            Some(total(
                calc(220 * 1721330 + 1500 * 120635)
                    + 2 * calc(300 * 1408440 + 1000 * 137115)
                    + 2 * calc(180 * 3109135)
            ))
        );
        v["slots"][2]["main"][0] = row("冷凝伤害加成", "30%");
        v["slots"][2]["sub"] = json!([row("暴击", "6.3%")]);
        p.energy.insert(1213, 12000);
        let o = r.overview(&v, &p).unwrap();
        assert_eq!(o.weakest, Some(2));
        assert!(o.advice[0].contains("不适配"));
        assert!(o.advice[1].contains("4/5 · 测试2缺项"));
        assert!(o.energy.unwrap().0.contains("差 4.4%"));
        v["panel"] = Value::Null;
        v["slots"][2]["main"][0] = row("热熔伤害加成", "6%");
        let o = r.overview(&v, &p).unwrap();
        assert_eq!(o.advice.len(), 2);
        assert!(o.advice[0].contains("缺暴伤"));
        v["slots"][2]["level"] = json!(0);
        v["slots"][2]["sub"] = Value::Null;
        let o = r.overview(&v, &p).unwrap();
        assert!(o.advice[0].contains("尚未升满"));
        assert_eq!(
            o.slots[2].as_ref().unwrap().score,
            (60 * 1408440u64 + 1000 * 137115) * 100 / 93274000
        );
    }
    #[test]
    fn partial_and_duplicate() {
        let r = Rules::baseline();
        let mut v = sample();
        let p = Patch::default();
        v["slots"][4]["name"] = json!("异相·测试1");
        let o = r.overview(&v, &p).unwrap();
        assert!(o.warning && o.sets.contains("4/5 · 同名冲突"));
        v["slots"][4] = Value::Null;
        let o = r.overview(&v, &p).unwrap();
        assert!(o.warning && o.total.is_none() && o.advice[0].contains("第 5"));
        assert!(r.overview(&Value::Null, &p).is_none());
    }
    #[test]
    fn named_issues_and_midnight() {
        let mut v = sample();
        v["snapshotMtime"] = json!(57600000);
        for i in [1, 2] {
            v["slots"][i]["sub"] = json!([row("暴击伤害", "12.6%")]);
        }
        let o = Rules::baseline().overview(&v, &Patch::default()).unwrap();
        assert_eq!(o.stamp, "01-02 00:00");
        assert_eq!(o.advice[1], "双暴 3/5 · 测试1等2件缺项");
        assert!(o.advice[0].contains("测试"));
    }
}

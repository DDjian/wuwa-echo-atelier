use super::*;
use serde_json::{json, Value};

pub(crate) fn base(name: &str) -> &str {
    let n = name.trim();
    n.strip_prefix("异相")
        .unwrap_or(n)
        .trim_start_matches('·')
        .trim()
}
pub(crate) fn prop(row: &Value) -> Option<(String, u32)> {
    let label = row["attributeName"]
        .as_str()?
        .trim()
        .trim_end_matches("加成");
    let key = match label {
        "共鸣解放伤害" => "解放伤害",
        "共鸣技能伤害" => "技能伤害",
        "普通攻击伤害" => "普攻伤害",
        "生命值" => "生命",
        "攻击力" => "攻击",
        "防御力" => "防御",
        "暴击率" => "暴击",
        "暴伤" => "暴击伤害",
        k => k,
    };
    let value = &row["attributeValue"];
    let text = value
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| value.to_string());
    let x = text.trim().trim_end_matches('%').parse::<f64>().ok()? * 10.;
    if !(0.0..=100000.).contains(&x) || (x - x.round()).abs() > 0.001 {
        return None;
    }
    let key = if !text.trim().ends_with('%') && matches!(key, "生命" | "攻击" | "防御") {
        format!("小{key}")
    } else {
        key.into()
    };
    Some((key, x.round() as u32))
}
pub(crate) fn parse(e: &Value, template: &Item) -> Option<Item> {
    let main = e["main"].as_array()?;
    if main.len() != 2 || e["quality"].as_u64().is_some_and(|q| q != 5) {
        return None;
    }
    let sub = match &e["sub"] {
        Value::Null if e["level"] == 0 => &[][..],
        v => v.as_array()?.as_slice(),
    };
    let rows = main.iter().chain(sub).map(prop).collect::<Option<_>>()?;
    Some(Item {
        cost: e["cost"].as_u64()?.try_into().ok()?,
        rows,
        ..template.clone()
    })
}
pub(crate) fn stats(x: &Item, k: &str) -> i64 {
    x.rows
        .iter()
        .filter(|(key, _)| key == k)
        .map(|(_, v)| i64::from(*v))
        .sum()
}

type Names = Map<u16, Set<String>>;
pub(crate) fn counts(slots: &[(u16, String)]) -> (Names, bool) {
    let mut groups = Names::new();
    let mut all = Set::new();
    let mut dup = false;
    for (id, name) in slots {
        let key = base(name);
        if key.is_empty() {
            continue;
        }
        if !all.insert(key) {
            dup = true;
            continue;
        }
        if *id != 0 {
            groups.entry(*id).or_default().insert(key.into());
        }
    }
    (groups, dup)
}
#[derive(Clone, Debug, PartialEq)]
pub struct QuickSwap {
    pub branch: String,
    pub margin_bp: Option<i64>,
    pub energy_delta_bp: i64,
    pub cost: u8,
    pub panel: Option<(i64, i64)>,
    pub thresholds: [u64; 6],
    pub same_name: bool,
    pub slot: usize,
    pub name: String,
    pub old: i64,
    pub delta: i64,
    pub changes: String,
}
impl QuickSwap {
    pub fn goal_status(&self) -> String {
        let Some(margin) = self.margin_bp else {
            return String::new();
        };
        let after = margin + self.energy_delta_bp;
        if after >= 0 {
            "共效✓".into()
        } else {
            format!("共效差{:.2}%", -after as f64 / 100.)
        }
    }
    pub fn grades(&self) -> [&'static str; 2] {
        [self.old, self.old + self.delta].map(|n| {
            GRADES[self
                .thresholds
                .partition_point(|&v| v <= n as u64)
                .saturating_sub(1)]
        })
    }
    // Validate the entire winning trial before replacing the local estimate.
    pub fn resolved(&self, v: &Value) -> Option<Self> {
        let cents = |key: &str| Some((v[key].as_f64()? * 100.).round() as i64);
        let panel = match v["mode"].as_str()? {
            "panel" => Some((cents("oldPanelScore")?, cents("newPanelScore")?)),
            "echo" => None,
            _ => return None,
        };
        let same_name = match v["matchMode"].as_str()? {
            "same_name" => true,
            "dynamic_cost" => false,
            _ => return None,
        };
        let slot = v["replacedSlot"].as_u64().filter(|i| (1..=5).contains(i))? as usize;
        let name = v["replacedName"]
            .as_str()
            .filter(|n| !n.is_empty())?
            .to_owned();
        let old = cents("oldEchoScore")?;
        let delta = cents("newEchoScore")? - old;
        let mut changes = Vec::new();
        for (key, label) in [
            ("critDelta", "暴击"),
            ("critDmgDelta", "暴伤"),
            ("energyDelta", "共效"),
        ] {
            let diff = v[key].as_f64()?;
            if diff.abs() >= 0.05 {
                changes.push(format!("{label} {diff:+.1}%"));
            }
        }
        let changes = if changes.is_empty() {
            "双暴/共效持平".into()
        } else {
            changes.join("  ")
        };
        Some(Self {
            energy_delta_bp: cents("energyDelta")?,
            slot,
            same_name,
            name,
            old,
            delta,
            panel,
            changes,
            ..self.clone()
        })
    }
}
impl Rules {
    pub fn quick_swap(
        &self,
        snapshot: &Value,
        x: &Item,
        name: &str,
        owner: Option<u16>,
    ) -> Option<QuickSwap> {
        if owner.is_some() || snapshot["roleId"] != x.role {
            return None;
        }
        let slots = snapshot["slots"].as_array().filter(|a| a.len() == 5)?;
        let mut prior_context = x.clone();
        prior_context.feather = self.feather_set(snapshot);
        let mut choices = vec![];
        for (i, slot) in slots
            .iter()
            .enumerate()
            .filter(|(_, s)| s["cost"] == x.cost)
        {
            let Some(old) = parse(slot, &prior_context) else {
                continue;
            };
            // The server may return substats in a different order.
            if old.rows[..2] == x.rows[..2]
                && old.rows.len() == x.rows.len()
                && x.rows[2..].iter().all(|row| old.rows[2..].contains(row))
            {
                return None;
            }
            let Some(n) = slot["name"].as_str().filter(|s| !s.is_empty()) else {
                continue;
            };
            if let Some(score) = self.current(&old) {
                choices.push((base(n) != base(name), score, n, old, i + 1));
            }
        }
        let (different, old, n, prior, slot) = choices.into_iter().min_by_key(|v| (v.0, v.1))?;
        let mut future = snapshot.clone();
        future["slots"][slot - 1]["set"] = json!({"groupId":x.set});
        future["slots"][slot - 1]["name"] = json!(name);
        let mut incoming = x.clone();
        incoming.feather = self.feather_set(&future);
        let new = self.current(&incoming)?;
        let changes = [("暴击", "暴击"), ("暴击伤害", "暴伤"), ("共鸣效率", "共效")]
            .into_iter()
            .filter_map(|(key, label)| {
                let delta = stats(x, key) - stats(&prior, key);
                (delta != 0).then(|| format!("{label} {:+.1}%", delta as f64 / 10.))
            })
            .collect::<Vec<_>>()
            .join("  ");
        let thresholds = self.profile(x)?.grades[[1, 3, 4].iter().position(|&c| c == x.cost)?];
        Some(QuickSwap {
            branch: String::new(),
            margin_bp: None,
            energy_delta_bp: 10 * (stats(x, "共鸣效率") - stats(&prior, "共鸣效率")),
            thresholds,
            same_name: !different,
            slot,
            cost: x.cost,
            panel: None,
            name: n.to_owned(),
            old,
            delta: new - old,
            changes: if changes.is_empty() {
                "双暴/共效持平".into()
            } else {
                changes
            },
        })
    }

    fn current(&self, x: &Item) -> Option<i64> {
        let (_, raw, p, _) = self.score_card(x, false)?;
        Some((raw / p.base[[1, 3, 4].iter().position(|&c| c == x.cost)?]) as i64)
    }
    pub fn compare(
        &self,
        snapshot: &Value,
        x: &Item,
        name: &str,
        patch: &Patch,
    ) -> Result<Vec<Value>, String> {
        self.merge(patch)?;
        if snapshot["roleId"] != x.role {
            return Err("角色与快照不符".into());
        }
        let slots = snapshot["slots"]
            .as_array()
            .filter(|a| a.len() == 5)
            .ok_or("快照槽位不完整")?;
        let ids = slots
            .iter()
            .map(|e| {
                (
                    self.canonical(
                        e["set"]["groupId"]
                            .as_u64()
                            .and_then(|n| n.try_into().ok())
                            .unwrap_or(0),
                    ),
                    e["name"].as_str().unwrap_or_default().to_owned(),
                )
            })
            .collect::<Vec<_>>();
        let (before_sets, duplicate) = counts(&ids);
        let mut prior = x.clone();
        self.contextualize(&mut prior, patch, snapshot);
        prior.feather = self.feather_set(snapshot);
        let scores = slots
            .iter()
            .map(|e| parse(e, &prior).and_then(|i| self.current(&i)))
            .collect::<Vec<_>>();
        let before: Option<i64> = scores.iter().copied().sum();

        let mut out = vec![];
        for (i, e) in slots.iter().enumerate() {
            let cost: Option<u64> = slots
                .iter()
                .enumerate()
                .filter(|(j, e)| *j != i && !e.is_null())
                .map(|(_, s)| s["cost"].as_u64().filter(|v| matches!(v, 1 | 3 | 4)))
                .sum();
            let cost = cost.map(|v| v + u64::from(x.cost));
            let same = e["cost"] == x.cost;
            let mut notes = vec![];
            if i == 0 {
                notes.push("首位主动技能变化请确认".to_owned())
            }
            let mut next = ids.clone();
            next[i] = (self.canonical(x.set), name.into());
            let mut ordered = next.clone();
            ordered[i..].rotate_left(1);
            let (after_sets, conflict) = counts(&ordered);
            if conflict {
                notes.push("同名重复（含异相）".into())
            }
            if base(name).is_empty()
                || ids
                    .iter()
                    .enumerate()
                    .any(|(j, (id, n))| !slots[j].is_null() && (*id == 0 || base(n).is_empty()))
                || next.iter().enumerate().any(|(j, (id, n))| {
                    (j == i || !slots[j].is_null()) && (*id == 0 || base(n).is_empty())
                })
            {
                notes.push("名称或套装缺失，合鸣待确认".into())
            } else {
                if duplicate && !conflict {
                    notes.push("已消除同名冲突".into())
                }
                for (id, set) in &self.sets {
                    let a = before_sets.get(id).map_or(0, Set::len);
                    let b = after_sets.get(id).map_or(0, Set::len);
                    for &threshold in set.effects.keys() {
                        let t = threshold as usize;
                        let tag = if a >= t && b < t {
                            "破套"
                        } else if a < t && b >= t {
                            "成套激活"
                        } else if conflict && b < t && *id == next[i].0 {
                            "无法成套"
                        } else {
                            continue;
                        };
                        notes.push(format!("{} {a}/{t} → {b}/{t} {tag}", set.name));
                    }
                }
            }
            let valid = cost.is_some_and(|v| v <= 12);
            if !valid {
                notes.push(
                    if cost.is_some() {
                        "总 COST 超过 12"
                    } else {
                        "总 COST 未知"
                    }
                    .into(),
                )
            }
            let mut incoming = prior.clone();
            incoming.feather = after_sets.get(&33).is_some_and(|ns| ns.len() == 5);
            let new = self.current(&incoming).ok_or("新件词条待确认")?;
            let after = valid
                .then(|| {
                    slots
                        .iter()
                        .enumerate()
                        .map(|(j, s)| {
                            if i == j {
                                Some(new)
                            } else {
                                parse(s, &incoming).and_then(|it| self.current(&it))
                            }
                        })
                        .sum::<Option<i64>>()
                })
                .flatten();
            let delta = before
                .zip(after)
                .map(|(a, b)| b - a)
                .or_else(|| scores[i].filter(|_| valid).map(|old| new - old));
            if before.is_none() || after.is_none() {
                notes.push("空槽或数据不全，五件总分待确认".into())
            }
            let mut changes = vec![];
            if let Some(old) = parse(e, x).filter(|_| delta.is_some()) {
                for k in ["暴击", "暴击伤害", "共鸣效率"] {
                    let diff = stats(x, k) - stats(&old, k);
                    let estimate = snapshot["panel"]
                        .as_array()
                        .and_then(|rows| rows.iter().filter_map(prop).find(|(key, _)| key == k))
                        .map(|(_, v)| i64::from(v) + diff);
                    if k == "共鸣效率" {
                        if let (Some(cur), Some(bp)) = (
                            energy_current(snapshot),
                            self.roles[&x.role].goal_bp(x.role, patch, snapshot),
                        ) {
                            let gap = bp as f64 / 100. - cur - diff as f64 / 10.;
                            notes.push(if gap <= 0. {
                                "共效达标".into()
                            } else {
                                format!("共效差 {gap:.2}%")
                            });
                        }
                    }
                    changes.push(json!({"key":k,"diff":diff,"estimate":estimate}));
                }
            }
            out.push(json!({"slot":i+1,"same":same,"cost":cost,"old":ids[i].1,"before":before,"after":after,"delta":delta,"changes":changes,"notes":notes}));
        }
        out.sort_by_key(|v| v["same"] != true);
        Ok(out)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> (Rules, Value, Item) {
        let r = Rules::baseline();
        let slots=[4,3,3,1,1].into_iter().enumerate().map(|(i,c)|json!({"name":(["甲","冠顶苍隼","乙","丙","丁"][i]),"set":{"groupId":1},"cost":c,"main":[{"attributeName":"攻击","attributeValue":"18%"},{"attributeName":if c==1{"生命"}else{"攻击"},"attributeValue":"100"}],"sub":[{"attributeName":"暴击","attributeValue":"6.3%"}]})).collect::<Vec<_>>();
        let x = Item {
            role: 1210,
            set: 1,
            cost: 4,
            phantom: false,
            feather: false,
            rows: vec![
                ("攻击".into(), 66),
                ("小攻击".into(), 300),
                ("暴击".into(), 75),
                ("暴击伤害".into(), 126),
                ("共鸣效率".into(), 68),
            ],
        };
        (
            r,
            json!({"roleId":1210,"slots":slots,"panel":[{"attributeName":"暴击率","attributeValue":"54%"}]}),
            x,
        )
    }
    #[test]
    fn quick_old_by_name_then_score_and_hide_equipped() {
        let (r, mut snap, mut x) = sample();
        x.cost = 3;
        snap["slots"][1]["sub"][0]["attributeValue"] = json!("9.3%");
        let pick = |name: &str| r.quick_swap(&snap, &x, name, None).unwrap();
        assert_eq!(pick("异相·冠顶苍隼").name, "冠顶苍隼");
        assert_eq!(pick("新件").name, "乙");
        assert!(pick("异相·冠顶苍隼").same_name);
        let remote = json!({"mode":"panel","matchMode":"dynamic_cost","replacedName":"冠顶苍隼","replacedSlot":2,"oldPanelScore":101.1,"newPanelScore":101.2,"oldEchoScore":37.5,"newEchoScore":31.2,"critDelta":1.8,"critDmgDelta":-15.0,"energyDelta":0});
        let win = pick("新件").resolved(&remote).unwrap();
        assert_eq!(
            (win.slot, win.name.as_str(), win.old, win.delta, win.panel),
            (2, "冠顶苍隼", 3750, -630, Some((10110, 10120)))
        );
        assert_eq!(win.changes, "暴击 +1.8%  暴伤 -15.0%");
        assert!(r.quick_swap(&snap, &x, "新件", Some(x.role)).is_none());
        assert!(r.quick_swap(&Value::Null, &x, "新件", None).is_none());
        assert!(r.quick_swap(&snap, &x, "新件", Some(1409)).is_none());
        let old = parse(&snap["slots"][1], &x).unwrap();
        assert!(r.quick_swap(&snap, &old, "旧件", None).is_none());
        x.rows.truncate(3);
        x.rows[2].1 = 63;
        assert_eq!(
            r.quick_swap(&snap, &x, "新件", None).unwrap().changes,
            "双暴/共效持平"
        );
    }
    #[test]
    fn kelpie_reference_delta() {
        let (r, mut snap, mut x) = sample();
        x.role = 1409;
        x.set = 17;
        snap["roleId"] = json!(1409);
        let attrs = |rows: &[(&str, &str)]| {
            rows.iter()
                .map(|(k, v)| json!({"attributeName":k,"attributeValue":v}))
                .collect::<Vec<_>>()
        };
        snap["slots"][0] = json!({"name":"梦魇·凯尔匹","cost":4,"main":attrs(&[("暴击伤害","44%"),("攻击","150")]),"sub":attrs(&[("生命","11.6%"),("暴击","8.1%"),("共鸣技能伤害加成","9.4%"),("攻击","50"),("暴击伤害","13.8%")])});
        x.rows = [
            ("暴击伤害", 440),
            ("小攻击", 1500),
            ("暴击伤害", 186),
            ("暴击", 69),
            ("技能伤害", 116),
            ("防御", 128),
            ("生命", 94),
        ]
        .map(|(k, v)| (k.to_owned(), v))
        .to_vec();
        let v = r.quick_swap(&snap, &x, "梦魇·凯尔匹", None).unwrap();
        assert_eq!((v.old, v.delta), (3371, -1));
        assert_eq!(v.changes, "暴击 -1.2%  暴伤 +4.8%");
    }
    #[test]
    fn duplicate_and_recovery() {
        let (r, mut s, x) = sample();
        let p = Patch::default();
        let a = &r.compare(&s, &x, "异相·冠顶苍隼", &p).unwrap()[0];
        for t in ["同名重复（含异相）", "5/5 → 4/5 破套", "首位主动技能变化"] {
            assert!(a.to_string().contains(t), "{a}")
        }
        s["slots"][0]["name"] = json!("异相冠顶苍隼");
        let b = &r.compare(&s, &x, "甲", &p).unwrap()[0];
        assert!(b.to_string().contains("4/5 → 5/5 成套激活"));
    }
    #[test]
    fn current_stats_and_capacity() {
        let (r, mut s, x) = sample();
        let p = Patch::default();
        assert_ne!(
            number(r.current(&x).unwrap() as u64),
            r.card(&x).unwrap().0.score
        );
        let a = r.compare(&s, &x, "甲", &p).unwrap();
        let v = &a[0];
        assert_eq!(
            v["after"].as_i64().unwrap() - v["before"].as_i64().unwrap(),
            v["delta"].as_i64().unwrap()
        );
        assert_eq!(v["changes"][0]["estimate"], 552);
        for (i, d) in [12, 126, 68].iter().enumerate() {
            assert_eq!(v["changes"][i]["diff"], *d)
        }
        assert_eq!(a[1]["cost"], 13);
        assert!(a[1]["delta"].is_null());
        s["slots"][4] = Value::Null;
        let a = r.compare(&s, &x, "甲", &p).unwrap();
        assert!(a[0]["before"].is_null() && a[0]["after"].is_null() && a[0]["delta"].is_number());
    }
}

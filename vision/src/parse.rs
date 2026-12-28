use super::*;
use echo_core::{rolls, Item, Patch, Rules};
#[derive(Clone, Debug, PartialEq)]
pub struct CardRead {
    pub name: String,
    pub level: u8,
    pub rows: Vec<(String, u32)>,
    pub cost: u8,
    pub set: Option<u16>,
    pub training: bool,
    pub owner: Option<u16>,
}
fn stat(label: &str, value: &str) -> Option<(String, u32)> {
    let label = label
        .trim_start_matches(|c: char| !('\u{4e00}'..='\u{9fff}').contains(&c))
        .trim_start_matches('十')
        .trim_end_matches("加成");
    let tail = label.get(label.chars().next()?.len_utf8()..)?;
    let label = if matches!(tail, "攻击" | "生命" | "生命值" | "防御") {
        tail
    } else {
        label
    };
    let key = match label {
        "共鸣解放伤害" => "解放伤害",
        "共鸣技能伤害" => "技能伤害",
        "生命值" => "生命",
        x => x,
    };
    let value = value.trim_start_matches(['-', '+']);
    let pct = value.ends_with('%');
    let num = value.trim_end_matches('%');
    let v = if let Some((whole, fraction)) = num.split_once('.') {
        if !pct || fraction.len() != 1 {
            return None;
        }
        whole
            .parse::<u32>()
            .ok()?
            .checked_mul(10)?
            .checked_add(fraction.parse().ok()?)?
    } else {
        num.parse::<u32>().ok()?.checked_mul(10)?
    };
    if v == 0 || pct && v > 600 || !pct && !matches!(key, "攻击" | "生命" | "防御") {
        return None;
    }
    Some((if pct { key.into() } else { format!("小{key}") }, v))
}
pub fn material_preview(words: &[Word], s: f32) -> bool {
    let near = |y: f32| {
        words
            .iter()
            .filter(move |w| w.confidence >= 0.65 && (w.y / s - y).abs() < 15.)
    };
    let level = near(222.).map(|w| w.text.as_str()).collect::<String>();
    if level.matches('+').count() >= 2 || level.contains(['>', '→', '＞', '➜']) {
        return true;
    }
    [285., 329.79].iter().any(|&y| {
        near(y)
            .filter(|w| w.x / s > 400.)
            .map(|w| {
                w.text
                    .split(['/', '>', '→', '＞'])
                    .filter(|t| t.chars().any(|c| c.is_ascii_digit()))
                    .count()
            })
            .sum::<usize>()
            >= 2
    })
}
impl CardRead {
    pub fn unchanged(&self, next: &Self) -> bool {
        self.training == next.training
            && self.name == next.name
            && self.cost == next.cost
            && self.level == next.level
            && self.rows == next.rows
            && (next.set.is_none() || self.set == next.set)
            && self.owner == next.owner
    }
}
pub fn parse(words: &[Word], training: bool, s: f32, rules: &Rules) -> Option<CardRead> {
    read_card(words, training, s, rules, None)
}

// A fallback may confirm an existing display, never publish a new score. Only
// labels can be obscured: the ordered numeric column must still match in full.
pub fn obscured_detail(
    shown: &CardRead,
    words: &[Word],
    training: bool,
    s: f32,
    rules: &Rules,
) -> bool {
    if training
        || shown.training
        || words.iter().any(|w| {
            w.confidence >= 0.68
                && (w.text.contains("属性详情")
                    || w.text.contains("战斗风格")
                    || w.text.contains("声骸强化")
                    || w.text.starts_with("Lv"))
        })
    {
        return false;
    }
    read_card(words, false, s, rules, Some(shown)).is_some_and(|card| card == *shown)
}

fn read_card(
    words: &[Word],
    training: bool,
    s: f32,
    rules: &Rules,
    previous: Option<&CardRead>,
) -> Option<CardRead> {
    if training && material_preview(words, s) {
        return None;
    }
    let near = |y: f32| {
        words
            .iter()
            .filter(move |a| a.confidence >= 0.68 && (a.y / s - y).abs() < 15.)
    };
    // The name may be split at either middle dot. Stop before the level or
    // training shortcuts, and prefer a real skin entry over its base echo.
    let end = if training {
        500.
    } else {
        near(170.)
            .filter(|w| w.text.starts_with('+'))
            .map(|w| w.x / s)
            .fold(1900., f32::min)
    };
    let mut parts = near(170.).filter(|w| w.x / s < end).collect::<Vec<_>>();
    parts.sort_by(|a, b| a.x.total_cmp(&b.x));
    let normalize = |text: &str| text.replace(['・', '•', '·'], "");
    let title = parts.iter().map(|w| w.text.as_str()).collect::<String>();
    let mut levels =
        near(if training { 222. } else { 170. }).filter_map(|w| w.text.strip_prefix('+'));
    let (name, raw_level) = match title.rsplit_once('+') {
        Some(pair) if !training => pair,
        _ => (title.as_str(), levels.next()?),
    };
    let digits = raw_level.strip_suffix("MAX").unwrap_or(raw_level);
    if levels.next().is_some() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let level = digits.parse::<u8>().ok()?;
    if level > 25 {
        return None;
    }
    let name = normalize(name);
    let lookup = |name: &str| rules.echoes.values().find(|e| normalize(&e.name) == name);
    let e = lookup(&name).or_else(|| lookup(name.strip_prefix("异相")?))?;
    if let Some(old) = previous {
        if e.name != old.name
            || level != old.level
            || e.cost != old.cost
            || near(170.).any(|w| {
                w.x / s > end
                    && rules
                        .echoes
                        .values()
                        .any(|other| normalize(&other.name) == normalize(&w.text))
            })
            || near(210.).filter(|w| w.text.contains("COST")).count() != 1
        {
            return None;
        }
    }
    let count = 2 + level as usize / 5;
    let mut rows = vec![];
    for i in 0..7 {
        let y = if training {
            285. + 44.79 * i as f32
        } else {
            [260., 298., 336., 372., 409., 445., 481.][i]
        };
        let split = if training { 500. } else { 1800. };
        let val = near(y).find(|a| a.x / s > split && a.text.chars().any(|c| c.is_ascii_digit()));
        if i >= count {
            if training {
                if val.is_some() || !near(y).any(|a| a.text.contains("激活")) {
                    return None;
                }
            } else if val.is_some()
                || (level < 5 && !near(y + 7.).any(|a| a.text.contains("声骸技能")))
            {
                return None;
            } else {
                break;
            }
            continue;
        }
        let v = val?;
        if v.confidence < 0.85 {
            return None;
        }
        if let Some(old) = previous {
            let (key, value) = old.rows.get(i)?;
            let raw = key.strip_prefix('小').unwrap_or(key);
            if stat(raw, &v.text).is_none_or(|(k, n)| k != *key || n != *value)
                || near(y).filter(|a| a.x / s < split).any(|a| {
                    stat(&a.text, &v.text).is_some_and(|(k, _)| {
                        k != *key
                            && (!rolls(&k).is_empty()
                                || rules
                                    .profiles
                                    .first()
                                    .and_then(|p| p.main.get(&e.cost))
                                    .is_some_and(|m| m.contains_key(&k)))
                    })
                })
                || near(y)
                    .filter(|a| a.x / s > split && a.text.chars().any(|c| c.is_ascii_digit()))
                    .count()
                    != 1
            {
                return None;
            }
        }
        let row = near(y)
            .filter(|a| a.x / s < split)
            .find_map(|a| {
                stat(&a.text, &v.text).filter(|(k, v)| {
                    if i < 2 {
                        rules
                            .profiles
                            .first()
                            .and_then(|p| p.main.get(&e.cost))
                            .is_some_and(|m| m.contains_key(k))
                    } else {
                        rolls(k).contains(v)
                    }
                })
            })
            .or_else(|| previous?.rows.get(i).cloned())?;
        if i == 0 && row.0.starts_with('小')
            || i == 1
                && row.0
                    != if e.cost == 1 {
                        "小生命"
                    } else {
                        "小攻击"
                    }
            || i >= 2 && rows.iter().skip(2).any(|(k, _)| *k == row.0)
        {
            return None;
        }
        rows.push(row)
    }
    let set = if training {
        None
    } else {
        let cost = near(210.).find_map(|a| {
            match a
                .text
                .trim_start_matches(|c: char| !c.is_ascii_alphanumeric())
            {
                "COST1" => Some(1),
                "COST3" => Some(3),
                "COST4" => Some(4),
                _ => None,
            }
        })?;
        if cost != e.cost {
            return None;
        }
        let matched = rules
            .sets
            .iter()
            .find(|(_, v)| {
                words
                    .iter()
                    .any(|a| a.y / s > 400. && a.confidence > 0.8 && a.text.contains(&v.name))
            })
            .map(|(&id, _)| id);
        if matched.is_some_and(|id| !e.groups.contains(&id)) {
            return None;
        }
        matched
    };
    Some(CardRead {
        name: e.name.clone(),
        level,
        rows,
        cost: e.cost,
        set,
        training,
        owner: if training { None } else { owner(words, rules) },
    })
}
// Require multiple character-panel anchors and an unambiguous full name.
pub fn panel_role(words: &[Word], rules: &Rules) -> Option<u16> {
    let text = || {
        words
            .iter()
            .filter(|w| w.confidence >= 0.94)
            .map(|w| w.text.as_str())
    };
    if !words.iter().filter(|w| w.confidence >= 0.89).any(|word| {
        word.text.strip_prefix("Lv").is_some_and(|tail| {
            tail.trim_start_matches([' ', '.'])
                .starts_with(|c: char| c.is_ascii_digit())
        })
    }) || ["生命", "攻击", "防御"]
        .iter()
        .filter(|k| text().any(|w| w == **k))
        .count()
        < 2
    {
        return None;
    }
    // Only accept full labels. Never fold a one-glyph suffix (鉴心 → 心)
    // or infer a role from its element alone.
    let mut ids = rules.roles.iter().filter(|(_, r)| {
        words.iter().any(|w| {
            let (name, threshold) = match w.text.as_str() {
                "奧古斯塔" => ("奥古斯塔", 0.89),
                "洛瑟拉" | "洛瑟芬" | "洛瑟菈" | "洛瑟莅" | "洛瑟苙" => {
                    ("洛瑟菈", 0.72)
                }
                other => (other, 0.94),
            };
            w.confidence >= threshold && name == r.name
        })
    });
    let id = *ids.next()?.0;
    ids.next().is_none().then_some(id)
}
// Accept only an explicit equipment label, never incidental names in skill descriptions.
fn owner(words: &[Word], rules: &Rules) -> Option<u16> {
    let mut matches = rules.roles.iter().filter(|(_, role)| {
        words.iter().any(|w| {
            if w.confidence < 0.94 {
                return false;
            }
            let name = &role.name;
            [
                format!("{name}已装备"),
                format!("{name}装备中"),
                format!("{name}装配中"),
                format!("装备于{name}"),
                format!("已装备:{name}"),
                format!("已装备：{name}"),
            ]
            .contains(&w.text)
                || (matches!(w.text.as_str(), "已装备" | "装备中" | "装配中" | "装备于")
                    && words.iter().any(|n| {
                        n.text == *name
                            && n.confidence >= 0.94
                            && (n.y - w.y).abs() < w.b * 0.5
                            && (n.x - w.x).abs() < w.b * 7.
                    }))
        })
    });
    let id = *matches.next()?.0;
    matches.next().is_none().then_some(id)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Locked,
    Owner,
    Set,
    Default,
    Inherited,
}
impl Source {
    pub fn footer(self, set: &str, role: &str, branch: Option<&str>) -> String {
        let Some(mode) = branch else {
            return self.label(set, role);
        };
        let short: String = set.chars().take(4).collect();
        match self {
            Self::Locked => format!("{short} · {role}·{mode}(已锁)"),
            Self::Inherited => format!("继承 · {short} · {role}({mode})"),
            _ => format!("{short} · {role}({mode})"),
        }
    }
    pub fn label(self, set: &str, role: &str) -> String {
        let short: String = set.chars().take(4).collect();
        let tag = match self {
            Self::Locked => "已锁",
            Self::Owner => "自动",
            Self::Set => "套装",
            Self::Default => "默认",
            Self::Inherited => return format!("继承 · {short} · {role}"),
        };
        format!("{short} · {role}({tag})")
    }
}
#[derive(Default)]
pub struct Context {
    prior: Option<(CardRead, Option<u16>)>,
    window: Option<usize>,
}
impl Context {
    // A focus change ends capture, not the equipment session. Card matching
    // below remains mandatory regardless of time spent outside the game.
    pub fn begin_window(&mut self, window: usize) {
        if self.window != Some(window) {
            self.prior = None;
            self.window = Some(window);
        }
    }
    pub fn resolve(
        &mut self,
        card: CardRead,
        rules: &Rules,
        patch: &Patch,
        locked: Option<u16>,
    ) -> Option<(Item, Source)> {
        self.resolve_with_panel(card, rules, patch, locked, None)
    }
    pub fn equipped_owner(&self, card: &CardRead) -> Option<u16> {
        if !card.training {
            return card.owner;
        }
        let (last, _) = self.prior.as_ref()?;
        (last.name == card.name && last.cost == card.cost && last.rows == card.rows)
            .then_some(last.owner)
            .flatten()
    }
    pub fn resolve_with_panel(
        &mut self,
        mut card: CardRead,
        rules: &Rules,
        patch: &Patch,
        locked: Option<u16>,
        panel: Option<u16>,
    ) -> Option<(Item, Source)> {
        if card.rows.len() < 2 {
            return None;
        }
        if !card.training && card.set.is_none() {
            // A transient missing set label is not evidence for a different set.
            // Never use the old set to score an ambiguous equipment screen.
            if self.prior.as_ref().is_some_and(|(p, _)| {
                p.name != card.name
                    || p.cost != card.cost
                    || p.rows != card.rows
                    || p.level != card.level
            }) {
                self.prior = None;
            }
        }
        let prior = self.prior.as_ref().filter(|(p, _)| {
            card.training
                && card.name == p.name
                && card.cost == p.cost
                && card.level >= p.level
                && card.rows[1].0 == p.rows[1].0
                && card.rows[1].1 >= p.rows[1].1
                // Tuning a +0 echo can replace the entire first main stat.
                && ((p.level == 0 && p.rows.len() == 2)
                    || (card.rows[0].0 == p.rows[0].0 && card.rows[0].1 >= p.rows[0].1))
                && card.rows[2..].starts_with(&p.rows[2..])
        });
        let groups = &rules.echoes.values().find(|e| e.name == card.name)?.groups;
        let idx = rules.merge(patch).ok()?;
        let known = card
            .set
            .or_else(|| prior?.0.set)
            .or_else(|| match groups.as_slice() {
                [id] => Some(*id),
                _ => None,
            });
        let mut item = Item {
            set: known.unwrap_or(0),
            role: 0,
            cost: card.cost,
            rows: card.rows.clone(),
            phantom: true,
            feather: false,
        };
        // An explicit equipment label is evidence, not a recommendation. Preserve it
        // through training even when the character has no build for this set.
        card.owner = card
            .owner
            .or_else(|| prior?.0.owner)
            .filter(|id| rules.roles.contains_key(id));
        let Some(set) = known else {
            if locked.is_none() {
                item.role = card.owner?;
                let source = if prior.is_some() {
                    Source::Inherited
                } else {
                    Source::Owner
                };
                self.prior = Some((card, Some(item.role)));
                return Some((item, source));
            }
            // A manual choice permits scoring without claiming an observed set.
            // Do not carry inferred groups into automatic mode after unlocking.
            let role = locked?;
            let mut compatible = groups.iter().copied().filter(|id| {
                idx.sets
                    .get(id)
                    .into_iter()
                    .flatten()
                    .any(|build| idx.builds[build].role_id == role)
            });
            if let (Some(id), None) = (compatible.next(), compatible.next()) {
                item.set = id;
            }
            item.role = role;
            return Some((item, Source::Locked));
        };
        card.set = Some(set);
        let hits = rules.candidates(patch, &idx, &item, true);
        let eligible = |r: &u16| hits.iter().any(|h| h.0 == *r);
        let carried = prior.and_then(|p| p.1).filter(eligible);
        let owner = card.owner.or_else(|| panel.filter(eligible));
        let auto = owner.or(carried).or_else(|| hits.first().map(|h| h.0));
        let source = if locked.is_some() {
            Source::Locked
        } else if prior.is_some() {
            Source::Inherited
        } else if owner.is_some() {
            Source::Owner
        } else if rules.sets[&set].bound_only
            && idx
                .sets
                .get(&set)?
                .iter()
                .filter_map(|id| {
                    let b = &idx.builds[id];
                    (b.parts[0] == set).then_some(b.role_id)
                })
                .all(|r| Some(r) == auto)
        {
            Source::Set
        } else {
            Source::Default
        };
        // Retain the unlocked choice independently so unlocking in training restores it.
        if !card.training || prior.is_some() {
            self.prior = Some((card, auto));
        }
        item.role = locked.or(auto)?;
        Some((item, source))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn observed(level: u8, training: bool) -> Vec<Word> {
        let mut words = vec![];
        let mut add = |x: f32, y: f32, text: &str| {
            words.push(Word {
                x: x * 1.92,
                y: y * 1.92,
                b: 55.,
                text: text.into(),
                confidence: 0.98,
            })
        };
        let x = if training { 218. } else { 1569. };
        add(x, 170., "异相・沉舰圣女");
        if training {
            add(
                x,
                222.,
                &format!("+{level}{}", if level == 25 { "MAX" } else { "" }),
            )
        } else {
            add(1845., 170., &format!("+{level}"));
            add(x, 210., "COST3");
            add(x, 750., "血棘权欲之路")
        }
        for (i, (label, val)) in [
            ("热熔伤害加成", "30.0%"),
            ("攻击", "100"),
            ("攻击", "50"),
            ("共鸣效率", "12.4%"),
            ("攻击", "6.4%"),
            ("暴击伤害", "18.6%"),
            ("防御", "50"),
        ]
        .into_iter()
        .enumerate()
        {
            let y = if training {
                285. + 44.79 * i as f32
            } else {
                260. + 37. * i as f32
            };
            if i < 2 + level as usize / 5 {
                add(x, y, label);
                add(if training { 600. } else { 1845. }, y, val)
            } else if training {
                add(x, y, "强化至+25并激活辅音属性")
            } else {
                add(x, y + 7., "声骸技能");
                break;
            }
        }
        words
    }
    #[test]
    fn no_missing_rows_or_false_forecast() {
        let rules = Rules::baseline();
        for training in [true, false] {
            for level in [0, 5, 10, 15, 20, 25] {
                let words = observed(level, training);
                let card = parse(&words, training, 1.92, &rules).unwrap();
                assert_eq!(card.rows.len(), 2 + level as usize / 5);
                for i in 0..card.rows.len() {
                    let mut partial = words.clone();
                    partial.remove(if training { 3 } else { 5 } + 2 * i);
                    assert!(
                        parse(&partial, training, 1.92, &rules).is_none(),
                        "{training} {level} {i}"
                    )
                }
            }
        }
    }
    #[test]
    fn merged_long_equipment_title() {
        let rules = Rules::baseline();
        let mut words = observed(25, false);
        words[2].text = "COST4".into();
        words[3].text = "流云逝尽之空".into();
        words[5].text = "22.0%".into();
        for (prefix, suffix) in [("☆", "+25"), ("*", "+25MAX")] {
            words[4].text = format!("{prefix}暴击");
            words[0].text = format!("共鸣回响·芙露德莉斯{suffix}");
            assert!(parse(&words, false, 1.92, &rules).is_none());
            let mut merged = words.clone();
            merged.remove(1);
            let card = parse(&merged, false, 1.92, &rules).unwrap();
            assert_eq!(card.name, "共鸣回响·芙露德莉斯");
            assert_eq!((card.level, card.rows[0].0.as_str()), (25, "暴击"));
            for bad in ["+26", "+25?", "+10>+15"] {
                merged[0].text = format!("共鸣回响·芙露德莉斯{bad}");
                assert!(parse(&merged, false, 1.92, &rules).is_none());
            }
        }
    }
    #[test]
    fn reject_conflicting_level_and_units() {
        let rules = Rules::baseline();
        let mut w = observed(25, false);
        w[1].text = "+15".into();
        assert!(parse(&w, false, 1.92, &rules).is_none());
        w[1].text = "+25".into();
        w[11].text = "124%".into();
        assert!(parse(&w, false, 1.92, &rules).is_none());
        assert_eq!(stat("攻击", "50"), Some(("小攻击".into(), 500)));
        assert_eq!(stat("攻击", "6.4%"), Some(("攻击".into(), 64)));
        assert_eq!(stat("攻击", "6.4"), None);
        assert_eq!(stat("叉攻击", "100"), Some(("小攻击".into(), 1000)));
    }
    #[test]
    fn ambiguous_set_requires_matching_detail() {
        let rules = Rules::baseline();
        let mut ctx = Context::default();
        let p = Patch::default();
        let mut card = CardRead {
            name: "先锋幼岩".into(),
            level: 0,
            cost: 1,
            rows: vec![("攻击".into(), 36), ("小生命".into(), 4560)],
            training: true,
            owner: None,
            set: None,
        };
        assert!(ctx.resolve(card.clone(), &rules, &p, None).is_none());
        card.training = false;
        card.set = Some(3);
        ctx.resolve(card.clone(), &rules, &p, Some(1213)).unwrap();
        card.training = true;
        card.set = None;
        let (x, inherited) = ctx.resolve(card.clone(), &rules, &p, Some(1210)).unwrap();
        assert_eq!(inherited, Source::Locked);
        assert_eq!((x.set, x.role), (3, 1210));
        card.rows[1].1 -= 1;
        assert!(ctx.resolve(card, &rules, &p, None).is_none());
    }

    #[test]
    fn long_skin_exact_then_base_on_both_pages() {
        let mut rules = Rules::baseline();
        for expected in ["异相·双极·渊陨重锋", "双极·渊陨重锋"] {
            for training in [false, true] {
                let mut words = observed(0, training);
                words[0].text = "异相・".into();
                let main = if training { 2 } else { 4 };
                if !training {
                    words[3].text = "长路启航之星".into();
                }
                words[main].text = "导电伤害加成".into();
                words[main + 1].text = "6.0%".into();
                words[main + 3].text = "20".into();
                for (dx, text) in [(140., "渊陨重锋"), (70., "双极•")] {
                    let mut part = words[0].clone();
                    part.x += dx * 1.92;
                    part.text = text.into();
                    words.push(part);
                }
                let card = parse(&words, training, 1.92, &rules).unwrap();
                assert_eq!(card.name, expected);
                let (item, _) = Context::default()
                    .resolve(card, &rules, &Patch::default(), Some(1210))
                    .unwrap();
                let echo_core::View::Growing { forecast, .. } =
                    rules.evaluate(&item, &Patch::default())
                else {
                    panic!()
                };
                assert_eq!(forecast.advice, "主词条不对 · 先调频");
            }
            rules.echoes.retain(|_, e| e.name != expected);
        }
    }

    #[test]
    fn tuning_before_first_upgrade_preserves_the_set_and_role() {
        let rules = Rules::baseline();
        let patch = Patch::default();
        let mut ctx = Context::default();
        ctx.begin_window(1);
        let mut card = CardRead {
            name: "异相·冠顶苍隼".into(),
            cost: 3,
            level: 0,
            training: false,
            set: Some(27),
            owner: None,
            rows: vec![("气动伤害".into(), 60), ("小攻击".into(), 200)],
        };
        ctx.resolve(card.clone(), &rules, &patch, None).unwrap();
        card.training = true;
        card.set = None;
        let (wrong, _) = ctx.resolve(card.clone(), &rules, &patch, None).unwrap();
        assert_eq!(wrong.role, 1210);
        for (level, warning) in [(0, "主词条不对 · 先调频"), (1, "主词条不对 · 建议停手")]
        {
            let echo_core::View::Growing { card, forecast, .. } =
                rules.evaluate_at_level(&wrong, &patch, level)
            else {
                panic!()
            };
            assert_eq!(card.rows[0].class, "wrong_main");
            assert_eq!(forecast.advice, warning);
        }
        // Re-enter the same window after tuning. No wall-clock expiry.
        ctx.begin_window(1);
        card.rows[0] = ("热熔伤害".into(), 60);
        let (tuned, source) = ctx.resolve(card.clone(), &rules, &patch, None).unwrap();
        assert_eq!(
            (tuned.role, tuned.set, source),
            (1210, 27, Source::Inherited)
        );
        assert_eq!(
            source.label(&rules.sets[&27].name, &rules.roles[&1210].name),
            "继承 · 长路启航 · 爱弥斯"
        );
        let echo_core::View::Growing {
            card: shown,
            forecast,
            ..
        } = rules.evaluate(&tuned, &patch)
        else {
            panic!()
        };
        assert_ne!(shown.rows[0].class, "wrong_main");
        assert_eq!(forecast.advice, "可开胚");
        card.level = 5;
        card.rows.push(("暴击".into(), 63));
        assert_eq!(
            ctx.resolve(card.clone(), &rules, &patch, None).unwrap().1,
            Source::Inherited
        );
        card.rows[0].0 = "攻击".into();
        assert!(ctx.resolve(card, &rules, &patch, None).is_none());
    }

    #[test]
    fn locked_falcon_without_equipment_history() {
        let rules = Rules::baseline();
        let mut ctx = Context::default();
        let mut patch = Patch::default();
        let card = CardRead {
            name: "冠顶械隼".into(),
            level: 10,
            cost: 3,
            training: true,
            owner: None,
            set: None,
            rows: vec![
                ("攻击".into(), 156),
                ("小攻击".into(), 520),
                ("重击伤害".into(), 64),
                ("防御".into(), 100),
            ],
        };
        let (x, source) = ctx
            .resolve(card.clone(), &rules, &patch, Some(1210))
            .unwrap();
        assert_eq!((x.role, x.set, source), (1210, 27, Source::Locked));
        assert!(matches!(
            rules.evaluate(&x, &patch),
            echo_core::View::Growing { .. }
        ));
        assert!(ctx.resolve(card.clone(), &rules, &patch, None).is_none());
        patch.block_relation.insert([1210, 27]);
        let (x, source) = ctx.resolve(card, &rules, &patch, Some(1210)).unwrap();
        assert_eq!((x.role, x.set, source), (1210, 0, Source::Locked));
        assert!(matches!(
            rules.evaluate(&x, &patch),
            echo_core::View::Growing { .. }
        ));
    }

    #[test]
    fn cartethyia_main_set_and_explicit_owner() {
        let rules = Rules::baseline();
        let mut ctx = Context::default();
        let mut patch = Patch::default();
        patch.star.insert(1410, true);
        let mut card = CardRead {
            name: "小翼龙·衍射".into(),
            level: 25,
            cost: 1,
            set: Some(17),
            training: false,
            owner: None,
            rows: vec![
                ("生命".into(), 228),
                ("小生命".into(), 22800),
                ("暴击伤害".into(), 162),
                ("暴击".into(), 99),
                ("攻击".into(), 86),
                ("共鸣效率".into(), 68),
                ("小生命".into(), 4300),
            ],
        };
        let (item, source) = ctx.resolve(card.clone(), &rules, &patch, None).unwrap();
        assert_eq!((item.role, source), (1409, Source::Default));
        let echo_core::View::Finished { card: scored } = rules.evaluate(&item, &patch) else {
            panic!()
        };
        assert_eq!(
            (
                scored.score.as_str(),
                scored.rows[0].score.as_str(),
                scored.rows[0].class
            ),
            ("32.43", "4.32", "valid_s")
        );
        patch.block_relation.insert([1409, 17]);
        // A previous character screen is only a hint. An equipment label is definitive.
        let (item, _) = ctx
            .resolve_with_panel(card.clone(), &rules, &patch, None, Some(1409))
            .unwrap();
        assert_eq!(item.role, 1410);
        card.owner = Some(1409);
        let (item, source) = ctx.resolve(card.clone(), &rules, &patch, None).unwrap();
        assert_eq!(item.role, 1409);
        assert_eq!(
            source.label(&rules.sets[&17].name, &rules.roles[&1409].name),
            "愿戴荣光 · 卡提希娅(自动)"
        );
        card.owner = Some(1210);
        let (item, source) = ctx.resolve(card.clone(), &rules, &patch, None).unwrap();
        assert_eq!((item.role, source), (1210, Source::Owner));
        let (item, source) = ctx
            .resolve(card.clone(), &rules, &patch, Some(1410))
            .unwrap();
        assert_eq!((item.role, source), (1410, Source::Locked));
        card.training = true;
        card.set = None;
        card.owner = None;
        let (item, source) = ctx.resolve(card, &rules, &patch, None).unwrap();
        assert_eq!((item.role, source), (1210, Source::Inherited));
    }

    #[test]
    fn ownership_and_live_priority() {
        let rules = Rules::baseline();
        let mut p = Patch::default();
        let mut ctx = Context::default();
        let mut c = parse(&observed(25, false), false, 1.92, &rules).unwrap();
        let (x, src) = ctx.resolve(c.clone(), &rules, &p, None).unwrap();
        assert_eq!((x.role, src), (1213, Source::Set));
        assert_eq!(src.label("血棘权欲之路", "安娜"), "血棘权欲 · 安娜(套装)");
        p.block_relation.insert([1213, 39]);
        assert!(ctx.resolve(c.clone(), &rules, &p, None).is_none());
        p = Patch::default();
        c.name = rules
            .echoes
            .values()
            .find(|e| e.cost == 3 && e.groups.contains(&20))
            .unwrap()
            .name
            .clone();
        c.set = Some(20);
        for (k, r) in [("气动伤害", 1410), ("导电伤害", 1306)] {
            c.rows[0].0 = k.into();
            let (x, src) = ctx.resolve(c.clone(), &rules, &p, None).unwrap();
            assert_eq!((x.role, src), (r, Source::Default));
        }
        c.rows[0].0 = "攻击".into();
        let first = ctx.resolve(c.clone(), &rules, &p, None).unwrap().0.role;
        let other = if first == 1410 { 1306 } else { 1410 };
        p.star.insert(other, true);
        assert_eq!(
            ctx.resolve(c.clone(), &rules, &p, None).unwrap().0.role,
            other
        );
        c.owner = Some(first);
        let (x, src) = ctx.resolve(c.clone(), &rules, &p, None).unwrap();
        assert_eq!((x.role, src), (first, Source::Owner));
        let (x, src) = ctx.resolve(c.clone(), &rules, &p, Some(other)).unwrap();
        assert_eq!((x.role, src), (other, Source::Locked));
        c.training = true;
        c.set = None;
        c.owner = None;
        let (x, src) = ctx.resolve(c.clone(), &rules, &p, Some(other)).unwrap();
        assert_eq!((x.role, src), (other, Source::Locked));
        let (x, src) = ctx.resolve(c, &rules, &p, None).unwrap();
        assert_eq!((x.role, x.set, src), (first, 20, Source::Inherited));
        assert_eq!(src.label("荣斗铸锋之冠", "尤诺"), "继承 · 荣斗铸锋 · 尤诺");
    }
    #[test]
    fn falcon_equipped_owner_combined_or_split() {
        let rules = Rules::baseline();
        let mut words = observed(25, false);
        for (w, text) in words.iter_mut().zip([
            "异相·冠顶苍隼",
            "+25",
            "COST3",
            "长路启航之星",
            "攻击",
            "30.0%",
            "攻击",
            "100",
            "暴击伤害",
            "16.2%",
            "攻击",
            "8.6%",
            "生命",
            "7.9%",
            "攻击",
            "40",
            "暴击",
            "6.3%",
        ]) {
            w.text = text.into();
        }
        let mut footer = words[0].clone();
        footer.y = 991. * 1.92;
        footer.text = "爱弥斯装配中".into();
        words.push(footer.clone());
        let card = parse(&words, false, 1.92, &rules).unwrap();
        assert_eq!(card.owner, Some(1210));
        let (item, source) = Context::default()
            .resolve(card, &rules, &Patch::default(), None)
            .unwrap();
        assert_eq!((item.role, item.set, source), (1210, 27, Source::Owner));
        words.last_mut().unwrap().text = "装配中".into();
        assert_eq!(owner(&words, &rules), None);
        footer.text = "爱弥斯".into();
        footer.x -= footer.b * 3.;
        words.push(footer);
        assert_eq!(owner(&words, &rules), Some(1210));
    }

    #[test]
    fn owner_requires_unambiguous_evidence() {
        let r = Rules::baseline();
        let mut w = observed(25, false);
        w[0].text = "尤诺已装备".into();
        assert_eq!(owner(&w, &r), Some(1410));
        w[0].text = "尤诺".into();
        assert_eq!(owner(&w, &r), None);
        assert_eq!(panel_role(&w, &r), None);
        for (a, t) in w.iter_mut().zip(["尤诺", "Lv.90", "攻击", "生命"]) {
            a.text = t.into();
        }
        assert_eq!(panel_role(&w, &r), Some(1410));
        w[1].text = "Lv 90 / 90".into();
        assert_eq!(panel_role(&w, &r), Some(1410));

        w[0].confidence = 0.8;
        assert_eq!(panel_role(&w, &r), None);
    }

    #[test]
    fn panel_name_variants_require_anchors_and_unique_full_names() {
        let rules = Rules::baseline();
        let mut words = observed(25, false);
        words.truncate(4);
        for (a, t) in words.iter_mut().zip(["心", "Lv90/90", "生命", "攻击"]) {
            a.text = t.into();
        }
        for (text, id) in [
            ("心", 1311),
            ("鉴心", 1405),
            ("奧古斯塔", 1306),
            ("洛瑟菈", 1109),
            ("洛瑟拉", 1109),
            ("洛瑟芬", 1109),
        ] {
            words[0].text = text.into();
            assert_eq!(panel_role(&words, &rules), Some(id));
            assert_eq!(panel_role(&words[..3], &rules), None);
        }
        let mut other = words[0].clone();
        other.text = "心".into();
        words.push(other);
        assert_eq!(panel_role(&words, &rules), None);
    }

    #[test]
    fn echo_summary_without_character_name_never_opens_overview() {
        let mut w = observed(25, false);
        w.truncate(6);
        for (a, t) in w
            .iter_mut()
            .zip(["声骸技能", "合鸣效果", "生命", "攻击", "防御", "共鸣效率"])
        {
            a.text = t.into();
        }
        assert_eq!(panel_role(&w, &Rules::baseline()), None);
    }
    #[test]
    fn shadow_transition_and_continuous_levels() {
        let r = Rules::baseline();
        let p = Patch::default();
        let mut ctx = Context::default();
        ctx.begin_window(1);
        let mut w = observed(0, false);
        for (a, t) in w.iter_mut().zip([
            "影烁者",
            "+0",
            "·COST1",
            "长路启航之星",
            "X攻击",
            "3.6%",
            "生命",
            "456",
        ]) {
            a.text = t.into();
        }
        let mut c = parse(&w, false, 1.92, &r).unwrap();
        assert_eq!(c.cost, 1);
        for invalid in ["·COST3", "COST11", "ABCOST1"] {
            w[2].text = invalid.into();
            assert!(parse(&w, false, 1.92, &r).is_none());
        }
        let (x, _) = ctx.resolve(c.clone(), &r, &p, None).unwrap();
        assert_eq!((x.set, x.role), (27, 1210));

        c.set = None;
        assert!(ctx.resolve(c.clone(), &r, &p, None).is_none());
        c.training = true;
        for (i, sub) in [
            None,
            Some(("暴击", 63)),
            Some(("小攻击", 500)),
            Some(("生命", 64)),
            Some(("暴击伤害", 138)),
            Some(("攻击", 86)),
        ]
        .into_iter()
        .enumerate()
        {
            c.level = 5 * i as u8;
            c.rows[0].1 = [36, 65, 94, 122, 151, 180][i];
            c.rows[1].1 = [4560, 8210, 11860, 15500, 19150, 22800][i];
            if let Some((k, v)) = sub {
                c.rows.push((k.into(), v));
            }
            // Only a prior +0 can change mains; once +5 was seen this is a new card.
            if i >= 2 {
                let mut bad = c.clone();
                bad.rows[0].0 = "防御".into();
                assert!(ctx.resolve(bad, &r, &p, None).is_none());
            }
            let (x, source) = ctx.resolve(c.clone(), &r, &p, None).unwrap();
            assert_eq!((x.role, x.set, x.cost), (1210, 27, 1));
            assert_eq!(
                source.label(&r.sets[&x.set].name, &r.roles[&x.role].name),
                "继承 · 长路启航 · 爱弥斯"
            );
            if i > 0 {
                let mut bad = c.clone();
                bad.level -= 1;
                assert!(ctx.resolve(bad, &r, &p, None).is_none());
                let mut bad = c.clone();
                bad.rows[2].1 = 69;
                assert!(ctx.resolve(bad, &r, &p, None).is_none());
            }
        }
        let mut bad = c.clone();
        bad.rows[1].1 -= 1;
        assert!(ctx.resolve(bad, &r, &p, None).is_none());
        ctx.begin_window(1);
        assert_eq!(
            ctx.resolve(c.clone(), &r, &p, None).unwrap().1,
            Source::Inherited
        );
        ctx.begin_window(2);
        assert!(ctx.resolve(c.clone(), &r, &p, None).is_none());
        let mut detail = c.clone();
        detail.training = false;
        detail.set = Some(27);
        ctx.resolve(detail, &r, &p, None).unwrap();
        let other = parse(&observed(25, false), false, 1.92, &r).unwrap();
        ctx.resolve(other, &r, &p, None).unwrap();
        assert!(ctx.resolve(c, &r, &p, None).is_none());
    }

    #[test]
    fn soft_review_and_material_preview() {
        let rules = Rules::baseline();
        let mut words = observed(10, true);
        let card = parse(&words, true, 1.92, &rules).unwrap();
        words[4].text = "丫攻击".into();
        let reread = parse(&words, true, 1.92, &rules).unwrap();
        assert!(card.unchanged(&reread));
        assert_eq!(stat("甲生命值", "456"), Some(("小生命".into(), 4560)));
        assert_eq!(stat("丫防御", "8.1%"), Some(("防御".into(), 81)));
        words[1].text = "+10>+15".into();
        assert!(material_preview(&words, 1.92));
        assert!(parse(&words, true, 1.92, &rules).is_none());
        words[1].text = "+10".into();
        words[3].text = "9.3%/12.2%".into();
        assert!(material_preview(&words, 1.92));
        assert!(!card.unchanged(&parse(&observed(15, true), true, 1.92, &rules).unwrap()));
    }
}

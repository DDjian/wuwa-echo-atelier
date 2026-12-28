use super::*;
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase", default)]
#[derive(Default)]
pub struct Role {
    pub major: u8,
    pub group: String,
    pub released_on: Option<String>,
    pub star_level: u8,
    pub energy_source: Option<String>,
    pub energy_recommended_bp: Option<u32>,
    pub energy_rules: Vec<EnergyRule>,
    pub branches: Vec<Branch>,
    pub panel_fallback: Option<String>,
    pub wiki_default: Option<String>,
    pub conditions: Vec<Condition>,
    pub name: String,
    pub element: String,
    pub search: String,
    #[serde(rename = "releaseOrder")]
    pub release_order: u32,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Sonata {
    pub name: String,
    pub effects: Map<u8, String>,
    pub bound_only: bool,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Echo {
    pub name: String,
    pub cost: u8,
    pub groups: Vec<u16>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    #[serde(rename = "roleBase", default)]
    pub role_base: Map<u16, Map<u16, [u32; 3]>>,
    #[serde(rename = "weaponBase", default)]
    pub weapon_base: Map<u32, Map<u16, u32>>,
    pub revision: u64,
    pub aliases: Map<u16, u16>,
    pub roles: Map<u16, Role>,
    pub sets: Map<u16, Sonata>,
    pub builds: Vec<Build>,
    pub profiles: Vec<Profile>,
    pub echoes: Map<String, Echo>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub role: u16,
    pub name: String,
    pub variant: String,
    pub base: [u64; 3],
    pub grades: [[u64; 6]; 3],
    pub main: Map<u8, Map<String, u64>>,
    pub sub: Map<String, u64>,
    pub s: Vec<String>,
    pub a: Vec<String>,
    pub b: Vec<String>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Build {
    pub id: String,
    pub role_id: u16,
    pub parts: Vec<u16>,
    pub scenario: String,
    pub alternative: bool,
}
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Override {
    pub parts: Option<Vec<u16>>,
    pub scenario: Option<String>,
    pub alternative: Option<bool>,
    pub energy_bp: Option<u32>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Patch {
    pub based_on: u64,
    pub star: Map<u16, bool>,
    pub pin: Map<u16, bool>,
    // Runtime only: never export account membership in user_patch.json.
    #[serde(skip)]
    pub synced: Set<u16>,
    #[serde(skip)]
    pub synced_branches: Map<u16, String>,
    pub enabled: Map<u16, bool>,
    pub only_mine: bool,
    pub add_build: Vec<Build>,
    pub hide_build: Set<String>,
    pub block_relation: Set<[u16; 2]>,
    pub build_override: Map<String, Override>,
    pub set_override: Map<u16, bool>,
    pub order: Map<u16, Vec<String>>,
    pub target: Option<String>,
    pub targets: Map<u16, String>,
    pub energy: Map<u16, u32>,
    pub branches: Map<u16, String>,
    pub zoom: Option<u16>,
    pub offsets: [[i32; 2]; 2],
    pub updates: crate::update::Sources,
    pub sources: Vec<String>,
}
#[derive(Default, Serialize)]
pub struct Index {
    pub builds: Map<String, Build>,
    pub roles: Map<u16, Vec<String>>,
    pub sets: Map<u16, Vec<String>>,
}
impl Patch {
    pub fn goal(&self, r: u16) -> &str {
        self.targets
            .get(&r)
            .or(self.target.as_ref())
            .map_or("S", String::as_str)
    }
    pub fn valid(&self) -> bool {
        self.targets
            .values()
            .chain(&self.target)
            .all(|s| GRADES[2..].contains(&s.as_str()))
            && self.zoom.is_none_or(|z| (80..=160).contains(&z))
            && self
                .offsets
                .iter()
                .flatten()
                .all(|x| (-2000..=2000).contains(x))
            && self.sources.len() <= 2
            && self
                .sources
                .iter()
                .all(|s| s.is_empty() || s.starts_with("https://"))
    }
}
impl Rules {
    pub fn baseline() -> Self {
        serde_json::from_str(include_str!("../../data/baseline.json")).unwrap()
    }
    pub fn canonical(&self, s: u16) -> u16 {
        self.aliases.get(&s).copied().unwrap_or(s)
    }
    pub fn legal(&self, b: &Build) -> bool {
        let need: &[u8] = match b.parts.len() {
            1 => &[5],
            2 => &[3, 2],
            3 => &[1, 2, 2],
            _ => return false,
        };
        !b.id.is_empty()
            && self.roles.contains_key(&b.role_id)
            && b.parts.iter().collect::<Set<_>>().len() == need.len()
            && b.parts
                .iter()
                .zip(need)
                .all(|(s, n)| self.sets.get(s).is_some_and(|v| v.effects.contains_key(n)))
    }
    pub fn merge(&self, p: &Patch) -> Result<Index, String> {
        if !p.valid() {
            return Err("个人设置无效".into());
        }
        let mut idx = Index::default();
        let mut seen = Set::new();
        let mut combinations = Set::new();
        for mut b in self.builds.iter().chain(&p.add_build).cloned() {
            if !seen.insert(b.id.clone()) {
                return Err("方案编号冲突".into());
            }
            if let Some(o) = p.build_override.get(&b.id) {
                if let Some(x) = &o.parts {
                    b.parts = x.clone()
                }
                if let Some(x) = &o.scenario {
                    b.scenario = x.clone()
                }
                if let Some(x) = o.alternative {
                    b.alternative = x
                }
            }
            for s in &mut b.parts {
                *s = self.canonical(*s)
            }
            if !self.legal(&b) {
                return Err(format!("方案 {} 组合或引用无效", b.id));
            }
            let r = b.role_id;
            if p.hide_build.contains(&b.id)
                || p.block_relation
                    .iter()
                    .any(|&[role, s]| r == role && b.parts.contains(&self.canonical(s)))
            {
                continue;
            }
            let mut parts = b.parts.clone();
            parts[1..].sort();
            if !combinations.insert((r, parts, b.scenario.clone())) {
                continue;
            }
            idx.roles.entry(r).or_default().push(b.id.clone());
            for s in &b.parts {
                idx.sets.entry(*s).or_default().push(b.id.clone())
            }
            idx.builds.insert(b.id.clone(), b);
        }
        for (&r, ids) in &mut idx.roles {
            if let Some(order) = p.order.get(&r) {
                ids.sort_by_key(|id| order.iter().position(|v| v == id).unwrap_or(usize::MAX))
            }
        }
        Ok(idx)
    }
    pub fn recommend(&self, p: &Patch, idx: &Index, item: &Item) -> Vec<(u16, String, String)> {
        self.candidates(p, idx, item, false)
            .into_iter()
            .take(3)
            .collect()
    }
    // Live selection needs all eligible roles, including owners outside the UI top three.
    pub fn candidates(
        &self,
        p: &Patch,
        idx: &Index,
        item: &Item,
        live: bool,
    ) -> Vec<(u16, String, String)> {
        let s = self.canonical(item.set);
        let mut hits = vec![];
        if !self
            .echoes
            .values()
            .any(|e| e.cost == item.cost && e.groups.contains(&s))
        {
            return hits;
        }
        let bound = p
            .set_override
            .get(&s)
            .copied()
            .unwrap_or(self.sets[&s].bound_only);
        let mut best = Map::new();
        for id in idx.sets.get(&s).into_iter().flatten() {
            let b = &idx.builds[id];
            let r = b.role_id;
            let mine = p.synced.contains(&r)
                || p.star.get(&r) == Some(&true)
                || p.enabled.get(&r) == Some(&true);
            if ((bound || live && self.sets[&s].bound_only) && b.parts[0] != s)
                || p.enabled.get(&r) == Some(&false)
                || (p.only_mine && !mine)
                // A dedicated live set identifies the role even when the main stat needs tuning.
                || (item.wrong(&self.roles[&r]) && !(live && self.sets[&s].bound_only))
            {
                continue;
            }
            let pos = idx.roles[&r].iter().position(|x| x == id).unwrap();
            let key = (b.parts[0] != s, b.alternative, pos, id);
            best.entry(r)
                .and_modify(|v| *v = std::cmp::min(*v, key))
                .or_insert(key);
        }
        let mut ranked = vec![];
        for (r, (secondary, alt, pos, id)) in best {
            let mut x = item.clone();
            x.role = r;
            if r != item.role {
                x.phantom = self.roles[&r]
                    .branch(r, p, &serde_json::Value::Null)
                    .is_some_and(|b| b.echo_modal == "phantom");
                x.feather = false
            }
            if let Some((card, ..)) = self.card(&x) {
                let cents = card.score.replace('.', "").parse::<u64>().unwrap();
                ranked.push((
                    !p.synced.is_empty() && !p.synced.contains(&r) && p.star.get(&r) != Some(&true),
                    secondary,
                    live && p.star.get(&r) != Some(&true),
                    alt,
                    !(p.star.get(&r) == Some(&true) || p.enabled.get(&r) == Some(&true)),
                    std::cmp::Reverse(cents),
                    pos,
                    r,
                    id.clone(),
                    card.score,
                ))
            }
        }
        ranked.sort();
        for (_, _, _, _, _, _, _, r, id, score) in ranked {
            hits.push((r, id, score))
        }
        hits
    }
}
impl Echo {
    pub fn valid(&self, r: &Rules) -> bool {
        matches!(self.cost, 1 | 3 | 4)
            && !self.groups.is_empty()
            && self.groups.iter().all(|s| r.sets.contains_key(s))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn item() -> Item {
        Item {
            role: 1213,
            set: 39,
            cost: 1,
            phantom: false,
            feather: false,
            rows: [
                ("攻击", 180),
                ("小生命", 22800),
                ("暴击伤害", 138),
                ("小生命", 4700),
                ("解放伤害", 116),
                ("普攻伤害", 86),
                ("暴击", 93),
            ]
            .map(|(s, v)| (s.to_owned(), v))
            .to_vec(),
        }
    }
    #[test]
    fn synced_preference_and_old_patch() {
        let r = Rules::baseline();
        let mut x = item();
        let mut p: Patch = serde_json::from_str(r#"{"star":{"1102":true}}"#).unwrap();
        assert!(p.pin.is_empty());
        p.pin.insert(1213, true);
        p.synced.insert(1102);
        let restore: Patch = serde_json::from_value(serde_json::to_value(&p).unwrap()).unwrap();
        assert_eq!(restore.pin.get(&1213), Some(&true));
        assert!(restore.synced.is_empty());
        let idx = r.merge(&p).unwrap();
        assert_eq!(r.candidates(&p, &idx, &x, true)[0].0, 1213);
        p.star.clear();
        p.synced.clear();
        let (set, hits) = r
            .sets
            .keys()
            .find_map(|&id| {
                x.set = id;
                let v = r.candidates(&p, &idx, &x, true);
                (v.len() > 1).then_some((id, v))
            })
            .unwrap();
        x.set = set;
        let other = hits.last().unwrap().0;
        p.synced.insert(other);
        assert_eq!(r.candidates(&p, &idx, &x, true)[0].0, other);
        p.star.insert(hits[0].0, true);
        assert_eq!(r.candidates(&p, &idx, &x, true)[0].0, hits[0].0);
    }
    #[test]
    fn exclusive() {
        let r = crate::update::candidate();
        let mut p = Patch::default();
        let mut x = item();
        for id in [1202, 1204, 1206] {
            p.star.insert(id, true);
        }
        for (s, role) in [(39, 1213), (24, 1213), (27, 1210)] {
            x.set = s;
            let idx = r.merge(&p).unwrap();
            let hits = r.recommend(&p, &idx, &x);
            assert_eq!(hits.len(), 1);
            assert_eq!(hits[0].0, role);
            assert_eq!(idx.builds[&hits[0].1].parts, [s]);
        }
        x.set = 39;
        p.only_mine = true;
        p.star.insert(1213, true);
        p.enabled.insert(1213, false);
        assert!(r.recommend(&p, &r.merge(&p).unwrap(), &x).is_empty());
        x.cost = 3;
        x.rows[0] = ("气动伤害".into(), 300);
        x.rows[1] = ("小攻击".into(), 1000);
        assert_eq!(r.card(&x).unwrap().0.rows[0].score, "0.00");
        assert!(r
            .recommend(&Patch::default(), &r.merge(&Patch::default()).unwrap(), &x)
            .is_empty());
    }
    #[test]
    fn variants_and_transition() {
        let mut r = Rules::baseline();
        let mut x = item();
        x.role = 1109;
        for (ph, s, name) in [
            (true, 33, "声骸-羽落"),
            (true, 30, "声骸"),
            (false, 33, "霜渐-羽落"),
            (false, 30, "霜渐"),
        ] {
            x.phantom = ph;
            x.set = s;
            x.feather = false;
            assert!(!r.profile(&x).unwrap().name.contains("羽落"));
            let mut v = serde_json::json!({"slots":(0..5).map(|i|serde_json::json!({"name":format!("样本{i}"),"set":{"groupId":s}})).collect::<Vec<_>>()});
            x.feather = r.feather_set(&v);
            v["slots"][4]["name"] = serde_json::json!("异相·样本1");
            assert!(!r.feather_set(&v));
            v["slots"][4] = Value::Null;
            assert!(!r.feather_set(&v));
            assert_eq!(r.profile(&x).unwrap().name, format!("洛瑟菈-{name}"));
        }
        let p = Patch::default();
        for n in [5, 4, 5] {
            x.rows = item().rows[..n + 2].to_vec();
            let json = serde_json::to_value(r.evaluate(&x, &p)).unwrap();
            assert_eq!(json.get("forecast").is_some(), n == 4);
        }
        x = item();
        let score = r.card(&x).unwrap().1 / r.profile(&x).unwrap().base[0];
        let t = r.profiles.iter_mut().find(|t| t.role == 1213).unwrap();
        t.grades[0] = [0, 1, 2, score, score + 1, score + 2];
        assert_eq!(r.card(&x).unwrap().0.grade, "S");
    }
    #[test]
    fn goals_and_preview_isolation() {
        use serde_json::json;
        let r = Rules::baseline();
        let z = &r.roles[&1507];
        let mut p = Patch::default();
        assert_eq!(
            z.goal_bp(1507, &p, &json!({"chainUnlockNum":5})),
            Some(12000)
        );
        assert_eq!(
            z.goal_bp(1507, &p, &json!({"chainUnlockNum":6})),
            Some(10500)
        );
        let v = json!({"roleId":1109,"snapshotMtime":2,"effectiveBranch":"1109:声骸","panelScore":{"score":120,"energyRecommended":130},"variants":{"1109:霜渐":{"roleId":1109,"snapshotMtime":1,"effectiveBranch":"1109:霜渐","panelScore":{"score":90}}}});
        let role = &r.roles[&1109];
        assert_eq!(role.goal_bp(1109, &p, &v), Some(13000));
        p.energy.insert(1109, 11225);
        assert_eq!(role.goal_bp(1109, &p, &v), Some(11225));
        p.branches.insert(1109, "1109:霜渐".into());
        assert!(role.preview(1109, &p, &v)["panelScore"].is_null());
        assert_eq!(role.branch(1109, &p, &v).unwrap().echo_modal, "frost");
    }
    #[test]
    fn curated_roles_and_dedicated_sets() {
        let r = Rules::baseline();
        let idx = r.merge(&Patch::default()).unwrap();
        assert_eq!(idx.roles.len(), r.roles.len());
        for (set, expected) in [
            (39, vec![1213]),
            (24, vec![1213]),
            (27, vec![1210]),
            (25, vec![1209]),
            (23, vec![1508]),
            (20, vec![1306, 1410]),
            (19, vec![1608]),
            (21, vec![1411]),
            (22, vec![1208]),
        ] {
            let actual = idx.sets[&set]
                .iter()
                .map(|id| {
                    let b = &idx.builds[id];
                    assert_eq!(b.parts[0], set);
                    b.role_id
                })
                .collect::<Set<_>>();
            assert_eq!(actual, expected.into_iter().collect());
        }
        for alias in ["小卡", "KTX", "卡提"] {
            assert!(r.roles[&1409].search.contains(alias));
        }
    }
    #[test]
    fn bidirectional_upgrade() {
        let mut r = Rules::baseline();
        let mut p = Patch::default();
        p.based_on = r.revision - 1;
        p.targets.insert(1410, "SS".into());
        let mut b = r.builds[0].clone();
        b.id = "local:1".into();
        b.parts = vec![32, 15, 4];
        p.add_build.push(b.clone());
        let idx = r.merge(&p).unwrap();
        assert!(idx.roles[&1410].contains(&b.id) && idx.sets[&16].contains(&b.id));
        p.hide_build.insert(b.id.clone());
        assert!(!r.merge(&p).unwrap().roles[&1410].contains(&b.id));
        p.hide_build.clear();
        p.block_relation.insert([1410, 20]);
        assert_eq!(r.revision, p.based_on + 1);
        let mut new = r.builds[0].clone();
        new.id = "future".into();
        r.builds.push(new);
        let idx = r.merge(&p).unwrap();
        assert!(!idx.builds.contains_key("future"));
        assert_eq!(p.goal(1410), "SS");
        assert!(idx.sets[&32].contains(&b.id));
        p.add_build[0].parts = vec![20, 20];
        assert!(r.merge(&p).is_err());
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Branch {
    pub id: String,
    pub name: String,
    pub echo_modal: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnergyRule {
    pub chain_min: u8,
    pub bp: u32,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    pub modal: Option<String>,
    pub set5: Option<u16>,
    pub variant: String,
}
use serde_json::Value;
impl Role {
    pub fn branch(&self, id: u16, p: &Patch, v: &Value) -> Option<&Branch> {
        [
            p.branches.get(&id).map(String::as_str),
            v["snapshotBranch"].as_str(),
            p.synced_branches.get(&id).map(String::as_str),
            self.panel_fallback.as_deref(),
        ]
        .into_iter()
        .flatten()
        .find_map(|key| self.branches.iter().find(|b| b.id == key))
    }
    pub fn goal_bp(&self, id: u16, p: &Patch, v: &Value) -> Option<u32> {
        p.energy
            .get(&id)
            .copied()
            .or_else(|| {
                v["panelScore"]["energyRecommended"]
                    .as_f64()
                    .map(|n| (n * 100.).round() as u32)
            })
            .or_else(|| {
                self.energy_rules
                    .iter()
                    .filter(|r| v["chainUnlockNum"].as_u64().unwrap_or(0) >= r.chain_min as u64)
                    .max_by_key(|r| r.chain_min)
                    .map(|r| r.bp)
            })
            .or(self.energy_recommended_bp)
    }
    pub fn branch_label(&self, id: u16, p: &Patch, v: &Value) -> String {
        self.branch(id, p, v)
            .map(|b| {
                format!(
                    "{}·{}",
                    b.name,
                    if p.branches.contains_key(&id) {
                        "手选"
                    } else if v["snapshotBranch"] == b.id {
                        "同步"
                    } else {
                        "默认"
                    }
                )
            })
            .unwrap_or_default()
    }
}
impl Rules {
    pub fn contextualize(&self, x: &mut Item, p: &Patch, v: &Value) {
        if let Some(b) = self.roles.get(&x.role).and_then(|r| r.branch(x.role, p, v)) {
            x.phantom = b.echo_modal == "phantom";
        }
    }
    pub fn feather_set(&self, v: &Value) -> bool {
        v["slots"].as_array().is_some_and(|a| {
            a.len() == 5
                && a.iter().all(|e| e["set"]["groupId"] == 33)
                && a.iter()
                    .filter_map(|e| e["name"].as_str())
                    .map(swap::base)
                    .filter(|n| !n.is_empty())
                    .collect::<Set<_>>()
                    .len()
                    == 5
        })
    }
}

pub fn energy_current(v: &Value) -> Option<f64> {
    v["panelScore"]["energyCurrent"].as_f64().or_else(|| {
        v["panel"]
            .as_array()?
            .iter()
            .filter_map(swap::prop)
            .find(|x| x.0 == "共鸣效率")
            .map(|(_, n)| n as f64 / 10.)
    })
}
impl Role {
    pub fn preview<'a>(&self, id: u16, p: &Patch, v: &'a Value) -> std::borrow::Cow<'a, Value> {
        use std::borrow::Cow;
        let Some(key) = p.branches.get(&id) else {
            return Cow::Borrowed(v);
        };
        if v["effectiveBranch"] == *key {
            return Cow::Borrowed(v);
        }
        let alt = &v["variants"][key];
        if alt["effectiveBranch"] == *key
            && alt["roleId"] == id
            && alt["snapshotMtime"] == v["snapshotMtime"]
        {
            return Cow::Borrowed(alt);
        }
        let mut local = v.clone();
        local["panelScore"] = Value::Null;
        Cow::Owned(local)
    }
}

use super::*;
use sha2::{Digest, Sha256};
use std::{io::Read, time::Duration};
pub fn valid(r: &Rules) -> bool {
    let baked = Rules::baseline();
    if r.revision < baked.revision
        || r.aliases != baked.aliases
        || !baked.roles.keys().all(|id| r.roles.contains_key(id))
        || !baked.sets.keys().all(|id| r.sets.contains_key(id))
        || !baked.sets.iter().all(|(id, set)| {
            r.sets.get(id).is_some_and(|v| {
                (!set.bound_only || v.bound_only)
                    && set.effects.keys().all(|n| v.effects.contains_key(n))
            })
        })
        || !baked.echoes.keys().all(|id| r.echoes.contains_key(id))
        || r.echoes.values().any(|e| !e.valid(r))
    {
        return false;
    }
    for (&id, role) in &r.roles {
        let mut names = Set::new();
        if !matches!(role.star_level, 4 | 5)
            || role
                .energy_recommended_bp
                .is_some_and(|g| !(10000..=50000).contains(&g))
            || role
                .energy_rules
                .iter()
                .any(|v| v.chain_min > 6 || !(10000..=50000).contains(&v.bp))
            || role.branches.iter().any(|b| {
                b.id != format!("{id}:{}", b.name)
                    || b.name.is_empty()
                    || !names.insert(b.id.as_str())
                    || !matches!(b.echo_modal.as_str(), "" | "phantom" | "frost")
            })
            || (!role.branches.is_empty()
                && [&role.panel_fallback, &role.wiki_default]
                    .iter()
                    .any(|b| !b.as_deref().is_some_and(|s| names.contains(s))))
            || role.conditions.iter().any(|c| {
                c.set5.is_some_and(|s| s != 33)
                    || c.modal
                        .as_ref()
                        .is_some_and(|m| !role.branches.iter().any(|b| b.echo_modal == *m))
                    || !r
                        .profiles
                        .iter()
                        .any(|p| p.role == id && p.variant == c.variant)
            })
        {
            return false;
        }
    }
    let mut keys = Set::new();
    for p in &r.profiles {
        if !keys.insert((p.role, &p.variant))
            || (p.role != 0 && !r.roles.contains_key(&p.role))
            || p.base.iter().any(|&x| x == 0 || x > 1_000_000_000)
            || !p
                .grades
                .iter()
                .all(|a| a[0] == 0 && a[5] <= 5000 && a.windows(2).all(|w| w[0] < w[1]))
            || !probability::TYPES.iter().all(|&k| p.sub.contains_key(k))
            || p.sub
                .values()
                .chain(p.main.values().flat_map(|m| m.values()))
                .any(|&v| v > 100_000_000)
        {
            return false;
        }
        let reference = &baked.profiles[0];
        if !reference.main.iter().all(|(c, m)| {
            p.main
                .get(c)
                .is_some_and(|w| m.keys().all(|k| w.contains_key(k)))
        }) {
            return false;
        }
        if let Some(role) = r.roles.get(&p.role) {
            if p.main[&3]
                .iter()
                .any(|(k, &w)| k.ends_with("伤害") && !k.starts_with(&role.element) && w != 0)
            {
                return false;
            }
        }
    }
    if !baked
        .profiles
        .iter()
        .all(|p| keys.contains(&(p.role, &p.variant)))
        || !r.roles.keys().all(|&id| {
            r.profiles
                .iter()
                .any(|p| p.role == id && p.variant == "calc")
        })
    {
        return false;
    }
    let patch = Patch::default();
    let Ok(idx) = r.merge(&patch) else {
        return false;
    };
    for (s, role) in [(39, 1213), (24, 1213), (27, 1210)] {
        if !r.sets[&s].bound_only
            || !idx
                .sets
                .get(&s)
                .is_some_and(|ids| ids.iter().all(|id| idx.builds[id].role_id == role))
        {
            return false;
        }
    }
    r.samples()
        .iter()
        .all(|v| !matches!(v, View::Uncertain { .. }))
}
use std::{fs, path::Path};
pub fn save<T: Serialize>(path: &Path, v: &T) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    let bytes = serde_json::to_vec(v).map_err(|e| e.to_string())?;
    fs::write(&tmp, bytes)
        .and_then(|_| fs::rename(tmp, path))
        .map_err(|e| e.to_string())
}
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use ring::signature::{UnparsedPublicKey, ED25519};
use std::{
    net::{IpAddr, ToSocketAddrs},
    time::{SystemTime, UNIX_EPOCH},
};
const MAX: u64 = 2097152;
fn key() -> Vec<u8> {
    B64.decode(include_str!("release.pub").trim())
        .expect("release key")
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    enabled: bool,
    template: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sources {
    repo: String,
    branch: String,
    proxies: Vec<Source>,
}
impl Default for Sources {
    fn default() -> Self {
        Self {
            repo: "DDjian/wuwa-echo-atelier".into(),
            branch: "data".into(),
            proxies: [
                "{url}",
                "https://ghproxy.net/{url}",
                "https://gh-proxy.com/{url}",
                "https://cdn.jsdelivr.net/gh/{repo}@{ref}/{file}",
            ]
            .map(|t| Source {
                enabled: true,
                template: t.into(),
            })
            .to_vec(),
        }
    }
}
impl Sources {
    fn urls(&self, file: &str) -> Result<Vec<String>, String> {
        let safe = |v: &str| {
            !v.is_empty()
                && v.len() <= 128
                && !v.contains("..")
                && v != "."
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        };
        if self.repo.split('/').count() != 2
            || !self.repo.split('/').all(safe)
            || !safe(&self.branch)
            || self.proxies.len() > 10
        {
            return Err("请填写 owner/repo 和单段分支或标签，最多 10 个来源".into());
        }
        let raw = format!(
            "https://raw.githubusercontent.com/{}/{}/{file}",
            self.repo, self.branch
        );
        self.proxies
            .iter()
            .filter(|p| p.enabled)
            .map(|p| {
                let t = &p.template;
                if t.len() > 512
                    || !(t.ends_with("{url}") || t.ends_with("/{file}"))
                    || t.replace("{repo}@{ref}", "").contains('@')
                {
                    return Err("代理模板无效".into());
                }
                let u = t
                    .replace("{url}", &raw)
                    .replace("{repo}", &self.repo)
                    .replace("{ref}", &self.branch)
                    .replace("{file}", file);
                let parsed = url::Url::parse(&u).map_err(|e| e.to_string())?;
                if !u.starts_with("https://")
                    || u.contains(['{', '}', '\\', '?', '#'])
                    || u.chars().any(char::is_whitespace)
                    || parsed.port().is_some()
                    || !parsed.username().is_empty()
                    || parsed.password().is_some()
                    || !parsed.domain().is_some_and(|d| {
                        d.contains('.') && !d.ends_with(".local") && !d.ends_with(".localhost")
                    })
                {
                    return Err("仅允许公开 HTTPS 来源".into());
                }
                Ok(u)
            })
            .collect()
    }
}
fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            !a.is_private()
                && !a.is_loopback()
                && !a.is_link_local()
                && !a.is_documentation()
                && !matches!(
                    a.octets(),
                    [0 | 224..=255, ..] | [100, 64..=127, ..] | [198, 18 | 19, ..] | [192, 0, 0, _]
                )
        }
        IpAddr::V6(a) => {
            matches!(a.segments(), [0x2000..=0x3fff, ..])
                && !matches!(a.segments(), [0x2002, ..] | [0x2001, 0 | 0xdb8, ..])
        }
    }
}
// Some transparent DNS proxies synthesize benchmark-range addresses. Only
// pinned HTTPS hosts may use them; custom hosts retain the public-IP check.
fn allowed_address(addr: &str, ip: IpAddr) -> bool {
    public(ip)
        || matches!(ip, IpAddr::V4(v) if matches!(v.octets(), [198, 18 | 19, ..]))
            && matches!(
                addr,
                "raw.githubusercontent.com:443"
                    | "cdn.jsdelivr.net:443"
                    | "ghproxy.net:443"
                    | "gh-proxy.com:443"
            )
}
fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .https_only(true)
        .redirects(0)
        .timeout(Duration::from_secs(6))
        .resolver(|addr: &str| {
            Ok(addr
                .to_socket_addrs()?
                .filter(|a| allowed_address(addr, a.ip()))
                .collect())
        })
        .build()
}
fn get(a: &ureq::Agent, url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let response = a.get(url).call().map_err(|e| e.to_string())?;
    if response.status() != 200 {
        return Err(format!("HTTP {}", response.status()));
    }
    let mut out = Vec::new();
    response
        .into_reader()
        .take(limit + 1)
        .read_to_end(&mut out)
        .map_err(|e| e.to_string())?;
    if out.len() as u64 > limit {
        return Err("文件过大".into());
    }
    Ok(out)
}
// Field order is part of the signed compact JSON protocol.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest {
    project: String,
    channel: String,
    schema: u8,
    revision: u64,
    expires_at: u64,
    min_app_version: String,
    asset: String,
    size: u64,
    sha256: String,
    key_id: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Signed {
    manifest: Manifest,
    signature: String,
}
impl Signed {
    fn verify(&self, k: &[u8], online: bool) -> Result<&Manifest, String> {
        let m = &self.manifest;
        let sig = B64.decode(&self.signature).map_err(|_| "签名编码错误")?;
        UnparsedPublicKey::new(&ED25519, k)
            .verify(&serde_json::to_vec(m).unwrap(), &sig)
            .map_err(|_| "Ed25519 验签失败")?;
        if m.project != "echo-atelier"
            || m.channel != "stable"
            || m.schema != 1
            || m.key_id != "d1"
            || m.asset != format!("baseline-r{}.json", m.revision)
            || m.size > MAX
            || m.size == 0
        {
            return Err("不兼容的清单或资产名".into());
        }
        if online && m.expires_at <= now() {
            return Err("清单过期".into());
        }
        if semver::Version::parse(&m.min_app_version).map_err(|_| "版本格式错误")?
            > semver::Version::parse(env!("CARGO_PKG_VERSION")).unwrap()
        {
            return Err("请先升级应用".into());
        }
        Ok(m)
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Package {
    signed: Signed,
    data: String,
}
impl Package {
    fn rules(&self, k: &[u8], online: bool) -> Result<Rules, String> {
        let m = self.signed.verify(k, online)?;
        let bytes = self.data.as_bytes();
        if bytes.len() as u64 != m.size || format!("{:x}", Sha256::digest(bytes)) != m.sha256 {
            return Err("长度或 SHA-256 校验失败".into());
        }
        let r: Rules = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if r.revision != m.revision || !valid(&r) {
            return Err("规则包引用或自检失败".into());
        }
        Ok(r)
    }
}
#[derive(Default, Serialize, Deserialize)]
struct Store {
    latest: Option<Package>,
    previous: Option<Package>,
    active: u64,
}
fn store(dir: &Path) -> Result<Store, String> {
    match fs::read(dir.join("verified.json")) {
        Ok(b) => serde_json::from_slice(&b).map_err(|_| "本地签名记录损坏".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Store::default()),
        Err(e) => Err(e.to_string()),
    }
}
impl Store {
    fn floor(&self, k: &[u8]) -> Result<(u64, String), String> {
        let baked = Rules::baseline().revision;
        if let Some(pkg) = &self.latest {
            let m = pkg.signed.verify(k, false)?;
            if m.revision > baked {
                return Ok((m.revision, m.sha256.clone()));
            }
        }
        Ok((
            baked,
            format!(
                "{:x}",
                Sha256::digest(include_bytes!("../../data/baseline.json"))
            ),
        ))
    }
    fn select(&self, id: u64, k: &[u8]) -> Result<Rules, String> {
        if id <= Rules::baseline().revision {
            return Ok(Rules::baseline());
        }
        [&self.latest, &self.previous]
            .into_iter()
            .flatten()
            .find(|p| p.signed.manifest.revision == id)
            .ok_or("没有可用的可信版本")?
            .rules(k, false)
    }
}
pub fn load(dir: &Path) -> (Rules, Patch) {
    load_with(dir, &key())
}
fn load_with(dir: &Path, k: &[u8]) -> (Rules, Patch) {
    let r = store(dir)
        .and_then(|s| s.select(s.active, k))
        .unwrap_or_else(|_| Rules::baseline());
    let mut p: Patch = ["user_patch.json", "previous.json"]
        .into_iter()
        .find_map(|file| {
            fs::read(dir.join(file))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .filter(|p| r.merge(p).is_ok())
        })
        .unwrap_or_default();
    // Migrate only the original, untouched source list.
    if p.updates.repo.is_empty()
        && p.updates.branch == "main"
        && p.updates
            .proxies
            .iter()
            .map(|v| (v.enabled, v.template.as_str()))
            .eq([
                (true, "{url}"),
                (true, "https://ghfast.top/{url}"),
                (true, "https://gh-proxy.com/{url}"),
                (true, "https://cdn.jsdelivr.net/gh/{repo}@{ref}/{file}"),
            ])
    {
        p.updates = Sources::default();
    }
    (r, p)
}
pub fn rollback(dir: &Path, p: &Patch, previous: bool) -> Result<Rules, String> {
    switch(dir, p, previous, &key())
}
fn switch(dir: &Path, p: &Patch, previous: bool, k: &[u8]) -> Result<Rules, String> {
    let mut s = store(dir)?;
    let id = if previous {
        s.previous
            .as_ref()
            .ok_or("暂无上一可信版本")?
            .signed
            .manifest
            .revision
    } else {
        Rules::baseline().revision
    };
    let r = s.select(id, k)?;
    r.merge(p)?;
    s.active = r.revision;
    save(&dir.join("verified.json"), &s)?;
    Ok(r)
}
pub fn activate(dir: &Path, pkg: Package, p: &Patch) -> Result<Rules, String> {
    install(dir, pkg, p, &key())
}
fn install(dir: &Path, pkg: Package, p: &Patch, k: &[u8]) -> Result<Rules, String> {
    let mut s = store(dir)?;
    let (floor, hash) = s.floor(k)?;
    let r = pkg.rules(k, true)?;
    r.merge(p)?;
    if r.revision < floor || r.revision == floor && pkg.signed.manifest.sha256 != hash {
        return Err("拒绝降级或同版异包".into());
    }
    if r.revision > floor {
        s.previous = s.latest.take()
    }
    s.latest = Some(pkg);
    s.active = r.revision;
    save(&dir.join("verified.json"), &s)?;
    Ok(r)
}
/// Check each source independently, including the asset, without activating it.
pub fn check_sources(dir: &Path, src: &Sources, report: impl Fn(&str)) -> bool {
    let mut ok = false;
    for (i, source) in src.proxies.iter().enumerate().filter(|(_, v)| v.enabled) {
        let one = Sources {
            proxies: vec![source.clone()],
            ..src.clone()
        };
        match pull(dir, &one, 0) {
            Ok(Some(pkg)) => {
                ok = true;
                report(&format!(
                    "source {} HTTP 200 Ed25519 SHA256 verified r{}",
                    i + 1,
                    pkg.signed.manifest.revision
                ));
            }
            _ => report(&format!("source {} verification failed", i + 1)),
        }
    }
    ok
}
pub fn pull(dir: &Path, src: &Sources, current: u64) -> Result<Option<Package>, String> {
    let a = agent();
    fetch(dir, src, current, &key(), |u, l| match get(&a, u, l) {
        Err(e) if e.to_ascii_lowercase().contains("timed out") => get(&a, u, l),
        result => result,
    })
}
fn fetch(
    dir: &Path,
    src: &Sources,
    current: u64,
    k: &[u8],
    request: impl Fn(&str, u64) -> Result<Vec<u8>, String>,
) -> Result<Option<Package>, String> {
    let (floor, hash) = store(dir)?.floor(k)?;
    let mut best: Option<Signed> = None;
    let mut errors = Vec::new();
    for url in src.urls("manifest.json")? {
        let read = || -> Result<Signed, String> {
            let s: Signed =
                serde_json::from_slice(&request(&url, 16384)?).map_err(|e| e.to_string())?;
            let m = s.verify(k, true)?;
            if m.revision < floor {
                return Err("拒绝降级".into());
            }
            if m.revision == floor && !hash.is_empty() && m.sha256 != hash {
                return Err("同版异包".into());
            }
            Ok(s)
        };
        match read() {
            Err(e) => errors.push(e),
            Ok(s) => {
                if let Some(b) = &best {
                    if b.manifest.revision == s.manifest.revision
                        && b.manifest.sha256 != s.manifest.sha256
                    {
                        return Err("来源同版异包".into());
                    }
                    if b.manifest.revision >= s.manifest.revision {
                        continue;
                    }
                }
                best = Some(s)
            }
        }
    }
    let Some(signed) = best else {
        return Err(format!("没有可信来源：{}", errors.join("；")));
    };
    if signed.manifest.revision == current {
        return Ok(None);
    }
    errors.clear();
    for url in src.urls(&signed.manifest.asset)? {
        let download = || -> Result<Package, String> {
            let bytes = request(&url, signed.manifest.size)?;
            let pkg = Package {
                signed: signed.clone(),
                data: String::from_utf8(bytes).map_err(|_| "数据编码错误")?,
            };
            pkg.rules(k, true)?;
            Ok(pkg)
        };
        match download() {
            Ok(p) => return Ok(Some(p)),
            Err(e) => errors.push(e),
        }
    }
    Err(errors.join("；"))
}
#[cfg(test)]
pub(crate) fn candidate() -> Rules {
    match std::env::var_os("ECHO_CANDIDATE") {
        None => Rules::baseline(),
        Some(path) => serde_json::from_slice(&fs::read(path).unwrap()).unwrap(),
    }
}
#[cfg(test)]
mod tests;

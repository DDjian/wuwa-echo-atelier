use super::*;
use ring::{
    rand::SystemRandom,
    signature::{Ed25519KeyPair, KeyPair},
};
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
};

// Redirect only the injected test transport, never the production resolver.
fn http(status: u16, body: Vec<u8>, limit: u64) -> Result<Vec<u8>, String> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            for line in BufReader::new(&stream).lines() {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            write!(
                stream,
                "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            let _ = stream.write_all(&body);
        });
        get(
            &ureq::AgentBuilder::new().redirects(0).build(),
            &format!("http://{addr}/"),
            limit,
        )
    })
}
fn signed(pair: &Ed25519KeyPair, r: &Rules, expires: u64) -> Signed {
    let data = serde_json::to_vec(r).unwrap();
    let manifest = Manifest {
        project: "echo-atelier".into(),
        channel: "stable".into(),
        schema: 1,
        revision: r.revision,
        expires_at: expires,
        min_app_version: "0.1.0".into(),
        asset: format!("baseline-r{}.json", r.revision),
        size: data.len() as u64,
        sha256: format!("{:x}", Sha256::digest(data)),
        key_id: "d1".into(),
    };
    let signature = B64.encode(pair.sign(&serde_json::to_vec(&manifest).unwrap()).as_ref());
    Signed {
        manifest,
        signature,
    }
}
#[test]
fn offline_switch_and_rollback() {
    let dir = std::env::temp_dir().join(format!("echo-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let mut r = Rules::baseline();
    let baked = r.revision;
    let mut old = r.clone();
    old.revision = baked - 1;
    old.builds.retain(|b| b.role_id != 1409);
    save(&dir.join("baseline.json"), &old).unwrap();
    let mut user = Patch::default();
    user.based_on = old.revision;
    user.targets.insert(1409, "SS".into());
    user.hide_build.insert("b1410-20-17".into());
    save(&dir.join("user_patch.json"), &user).unwrap();
    let (upgraded, patch) = load(&dir);
    assert_eq!((upgraded.revision, patch.goal(1409)), (baked, "SS"));
    let idx = upgraded.merge(&patch).unwrap();
    assert!(idx.builds.contains_key("b1409-17-0"));
    assert!(!idx.builds.contains_key("b1410-20-17"));
    r.revision += 1;
    let pair = Ed25519KeyPair::from_pkcs8(
        Ed25519KeyPair::generate_pkcs8(&SystemRandom::new())
            .unwrap()
            .as_ref(),
    )
    .unwrap();
    let k = pair.public_key().as_ref();
    let mut src = Sources {
        repo: "example/atelier".into(),
        ..Default::default()
    };
    src.proxies.truncate(2);
    let run = |a: &Signed, b: &Signed, bytes: Vec<u8>, fail: bool| {
        fetch(&dir, &src, baked, k, |u, l| {
            let first = u.starts_with("https://raw.");
            if first && fail {
                return http(502, vec![], l);
            }
            http(
                200,
                if u.ends_with("manifest.json") {
                    serde_json::to_vec(if first { a } else { b }).unwrap()
                } else {
                    bytes.clone()
                },
                l,
            )
        })
    };
    let data = serde_json::to_vec(&r).unwrap();
    let good = signed(&pair, &r, now() + 120);
    let bad = |m: &Signed, bytes: Vec<u8>, why: &str| {
        assert!(
            run(m, m, bytes, false).err().unwrap().contains(why),
            "{why}"
        )
    };
    let mut fake = good.clone();
    fake.manifest.revision += 10;
    bad(&fake, data.clone(), "验签失败");
    let mut corrupt = data.clone();
    corrupt[10] ^= 1;
    bad(&good, corrupt, "SHA-256");
    bad(&signed(&pair, &r, now() - 1), data.clone(), "过期");
    bad(&signed(&pair, &old, now() + 120), vec![], "降级");
    let fresh = run(&good, &good, data.clone(), true).unwrap().unwrap();
    let mut incompatible = user.clone();
    incompatible.zoom = Some(900);
    assert!(install(&dir, fresh.clone(), &incompatible, k).is_err());
    assert!(!dir.join("verified.json").exists());
    install(&dir, fresh, &user, k).unwrap();
    let (up, p) = load_with(&dir, k);
    assert_eq!((up.revision, p.goal(1409)), (baked + 1, "SS"));
    r.revision += 1;
    let next = signed(&pair, &r, now() + 120);
    let second = run(&good, &next, serde_json::to_vec(&r).unwrap(), false)
        .unwrap()
        .unwrap();
    assert_eq!(install(&dir, second, &user, k).unwrap().revision, baked + 2);
    r.revision += 1;
    r.builds[0].parts = vec![500];
    bad(
        &signed(&pair, &r, now() + 120),
        serde_json::to_vec(&r).unwrap(),
        "自检失败",
    );
    assert_eq!(load_with(&dir, k).0.revision, baked + 2);
    assert_eq!(switch(&dir, &user, true, k).unwrap().revision, baked + 1);
    switch(&dir, &user, false, k).unwrap();
    bad(&good, data, "降级");
    assert_eq!(
        fs::read(dir.join("user_patch.json")).unwrap(),
        serde_json::to_vec(&user).unwrap()
    );
    fs::write(dir.join("user_patch.json"), b"{").unwrap();
    let (r, p) = load_with(&dir, k);
    assert_eq!(r.revision, baked);
    assert_eq!(p.goal(1410), "S");
    fs::remove_dir_all(&dir).unwrap();
}
#[test]
fn public_sources_only() {
    let mut s = Sources {
        repo: "owner/repo".into(),
        ..Default::default()
    };
    assert_eq!(s.urls("manifest.json").unwrap().len(), 4);
    for t in [
        "file:///{url}",
        "http://example.org/{url}",
        "https://127.0.0.1/{url}",
        "https://localhost/{url}",
        "https://user:pw@example.org/{url}",
    ] {
        s.proxies[0].template = t.into();
        assert!(s.urls("manifest.json").is_err())
    }
    for ip in [
        "::1",
        "::ffff:127.0.0.1",
        "10.0.0.1",
        "169.254.169.254",
        "192.168.1.1",
    ] {
        assert!(!public(ip.parse().unwrap()))
    }
}
#[test]
fn candidate_integrity() {
    let r = candidate();
    assert!(valid(&r));
    assert_eq!(r.builds.len(), 81);
    if let Some(path) = std::env::var_os("ECHO_SIGNED_MANIFEST") {
        let signed: Signed = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        let pkg = Package {
            signed,
            data: fs::read_to_string(std::env::var_os("ECHO_CANDIDATE").unwrap()).unwrap(),
        };
        let k = B64
            .decode(std::env::var("ECHO_TEST_PUBLIC").unwrap())
            .unwrap();
        assert_eq!(pkg.rules(&k, true).unwrap().revision, r.revision);
    }
}

#[test]
fn synthetic_dns_only_for_builtins() {
    let fake = "198.18.1.1".parse().unwrap();
    assert!(allowed_address("raw.githubusercontent.com:443", fake));
    assert!(!allowed_address(
        "raw.githubusercontent.com.example.org:443",
        fake
    ));
    assert!(!allowed_address("raw.githubusercontent.com:8080", fake));
    assert!(!allowed_address(
        "raw.githubusercontent.com:443",
        "127.0.0.1".parse().unwrap()
    ));
}

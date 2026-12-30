use echo_core::Rules;
use std::time::{Duration, Instant};
use vision::*;

fn word(x: f32, y: f32, text: &str) -> Word {
    Word {
        x,
        y,
        b: 24.,
        text: text.into(),
        confidence: 0.99,
    }
}

#[test]
fn falcon_wing_preserves_only_the_confirmed_card() {
    let rules = Rules::baseline();
    let mut words = vec![
        word(1860., 170., "+25"),
        word(1570., 170., "异相·冠顶苍隼"),
        word(1570., 210., "COST3"),
    ];
    for (n, v) in ["30.0%", "100", "16.2%", "8.6%", "7.9%", "40", "6.3%"]
        .iter()
        .enumerate()
    {
        words.push(word(1900., 260. + 37. * n as f32, v));
    }
    words.push(word(1600., 675., "长路启航之星"));
    words.push(word(1600., 991., "爱弥斯装配中"));
    let mut clear = words.clone();
    for (n, k) in ["攻击", "攻击", "暴击伤害", "攻击", "生命", "攻击", "暴击"]
        .iter()
        .enumerate()
    {
        clear.push(word(1600., 260. + 37. * n as f32, k));
    }
    let shown = parse(&clear, false, 1., &rules).unwrap();
    let mut gate = Gate::default();
    for n in 0..15 {
        let mut read = words.clone();
        if n % 2 == 1 {
            read.push(word(1600., 481., "是击"));
        }
        assert!(parse(&read, false, 1., &rules).is_none());
        assert!(obscured_detail(&shown, &read, false, 1., &rules));
        gate.confirm_occlusion();
        assert!(!gate.discard_stale_detail(false)); // one intervening bad read
    }
    for (index, other) in [
        (0, "+20"),
        (1, "异相·沉舰圣女"),
        (2, "COST4"),
        (3, "30"),
        (9, "6.9%"),
        (10, "剪心辑梦之影"),
        (11, "安娜装配中"),
    ] {
        let mut changed = words.clone();
        changed[index].text = other.into();
        assert!(
            !obscured_detail(&shown, &changed, false, 1., &rules),
            "{other}"
        );
    }
    assert!(gate.discard_stale_detail(false));
    assert!(!obscured_detail(&shown, &words, true, 1., &rules));
    for extra in [
        word(1900., 170., "异相·沉舰圣女"),
        word(1700., 620., "属性详情"),
        word(1860., 481., "7.5%"),
        word(1600., 481., "攻击"),
    ] {
        let mut ambiguous = words.clone();
        ambiguous.push(extra);
        assert!(!obscured_detail(&shown, &ambiguous, false, 1., &rules));
    }
    clear[9].text = "6.9%".into();
    assert!(!shown.unchanged(&parse(&clear, false, 1., &rules).unwrap()));
    assert_eq!(
        Source::Owner.footer("长路启航之星", "爱弥斯", Some("聚爆")),
        "长路启航 · 爱弥斯(聚爆)"
    );
    assert_eq!(
        Source::Locked.footer("长路启航之星", "爱弥斯", Some("聚爆")),
        "长路启航 · 爱弥斯·聚爆(已锁)"
    );
}

// External, already aligned full viewport. No screenshot is shipped with the project.
#[test]
#[ignore = "set ECHO_WING_FRAME and ORT_DYLIB_PATH for the offline OCR fixture"]
fn captured_detail() {
    let rules = Rules::baseline();
    let mut engine = Engine::load("../models".as_ref()).unwrap();
    let frame = image::open(std::env::var_os("ECHO_WING_FRAME").unwrap())
        .unwrap()
        .to_rgb8();
    let s = frame.width() as f32 / 2000.;
    let mut panels = [DETAIL, TRAIN].map(|region| {
        let Region(x, y, w, h) = region.scale(s);
        image::imageops::crop_imm(&frame, x, y, w, h).to_image()
    });
    let signal = Signal::detect(&panels, s).unwrap();
    assert!(!signal.training);
    let mut gate = Gate::default();
    let t = Instant::now();
    assert_eq!(gate.observe(Some(&signal), t), Action::Wait);
    assert_eq!(gate.observe(Some(&signal), t), Action::Read);
    let read = engine.read(&panels[0], DETAIL.scale(s)).unwrap();
    let old = parse(&read, false, s, &rules).unwrap();
    assert_eq!(old.name, "异相·冠顶苍隼");
    for y in (325. * s) as u32..(356. * s) as u32 {
        for x in (15. * s) as u32..(165. * s) as u32 {
            panels[0].put_pixel(x, y, image::Rgb([255; 3]));
        }
    }
    let masked = Signal::detect(&panels, s).unwrap();
    assert_eq!(gate.observe(Some(&masked), t), Action::Stable);
    let words = engine.read(&panels[0], DETAIL.scale(s)).unwrap();
    assert!(parse(&words, false, s, &rules).is_none());
    assert!(obscured_detail(&old, &words, false, s, &rules));
    gate.confirm_occlusion();
    assert_eq!(gate.observe(None, t), Action::Wait);
    assert_eq!(
        gate.observe(None, t + Duration::from_millis(180)),
        Action::Hide
    );
    println!(
        "{} +{} COST{}: masked OCR held; exit hidden at 180ms",
        old.name, old.level, old.cost
    );
}

#[test]
fn training_wings_do_not_starve_reads_or_hide_real_changes() {
    let now = Instant::now();
    for s in [0.96, 1.28, 1.92] {
        for unlocked in 0..=5 {
            let frame = |wing: Option<u32>, changed: bool| {
                let mut images = [DETAIL, TRAIN].map(|r| {
                    let Region(_, _, w, h) = r.scale(s);
                    RgbImage::new(w, h)
                });
                let mut paint = |x, y, w, h| {
                    for yy in y..y + h {
                        for xx in x..x + w {
                            images[1].put_pixel(
                                (xx as f32 * s) as u32,
                                (yy as f32 * s) as u32,
                                image::Rgb([232, 220, 180]),
                            );
                        }
                    }
                };
                for (x, y) in [(25, 20), (22, 70), (55, 136), (360, 136), (390, 180)] {
                    paint(x, y, 16, 12);
                }
                if changed && unlocked == 0 {
                    paint(50, 70, 22, 14);
                }
                for j in 0..unlocked {
                    let y = 234 + 45 * j;
                    paint(60, y - 8, 45, 16);
                    paint(if changed && j == 0 { 390 } else { 440 }, y - 8, 25, 16);
                }
                if let Some(x) = wing {
                    // Sweep through an active row and through the locked tail.
                    paint(x, 215, 32, 39);
                    if unlocked < 5 {
                        paint(x, 234 + 45 * unlocked - 9, 32, 18);
                    }
                }
                let signal = Signal::detect(&images, s).unwrap();
                assert!(signal.training);
                signal
            };
            let mut gate = Gate::default();
            let clear = frame(None, false);
            let a = frame(Some(381), false);
            let b = frame(Some(437), false);
            assert_eq!(gate.observe(Some(&a), now), Action::Wait);
            assert_eq!(gate.observe(Some(&b), now), Action::Read);
            assert!(!b.changed(&a));
            assert_eq!(gate.observe(Some(&a), now), Action::Stable);
            if unlocked > 0 {
                // Recover a numeric signature that was hidden on the first read.
                for expected in [Action::Wait, Action::Wait, Action::Read] {
                    assert_eq!(gate.observe(Some(&clear), now), expected);
                }
            }
            assert_eq!(gate.observe(Some(&clear), now), Action::Stable);
            assert_eq!(gate.observe(Some(&b), now), Action::Stable);
            let next = frame(None, true);
            assert!(clear.changed(&next));
            for expected in [Action::Wait, Action::Wait, Action::Read] {
                assert_eq!(gate.observe(Some(&next), now), expected);
            }
            assert_eq!(gate.observe(None, now), Action::Wait);
            assert_eq!(
                gate.observe(None, now + Duration::from_millis(180)),
                Action::Hide
            );
        }
    }
}

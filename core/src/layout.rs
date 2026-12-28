use super::View;
use serde::{Deserialize, Serialize};
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Settings {
    pub sample: usize,
    pub enhance: bool,
    pub zoom: u16,
    pub offsets: [[i32; 2]; 2],
    pub visible: bool,
}
#[derive(Serialize, Clone)]
pub struct Shape {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub color: u32,
    pub alpha: f32,
    pub radius: f32,
    pub text: String,
    pub size: f32,
    pub right: bool,
    pub center: bool,
}
#[derive(Serialize, Clone)]
pub struct Scene {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub items: Vec<Shape>,
}
// One contrasting scale for all HUDs, C through SSS.
const RANKS: [u32; 6] = [0xd9dfe9, 0x65ceff, 0xd18aff, 0xffe348, 0xff9b35, 0xff536c];
fn tint(grade: &str) -> u32 {
    crate::GRADES
        .iter()
        .position(|&g| g == grade)
        .map_or(0xd8d8d8, |i| RANKS[i])
}
fn panel_tint(n: i64) -> u32 {
    RANKS[[7200, 9000, 10500, 11500, 12500].partition_point(|&v| n >= v)]
}
const WIDTH: f32 = 166.;
const PAD: f32 = 11.;
const DETAIL_EDGE: f32 = 1552.;
const TRAIN_EDGE: f32 = 727.;
// Conservative widths in em for bold Microsoft YaHei UI; DirectWrite checks the raster in smoke mode.
fn units(text: &str) -> f32 {
    text.chars()
        .map(|c| match c {
            '.' | ',' | ' ' => 0.34,
            '(' | ')' => 0.43,
            '%' => 1.05,
            '0'..='9' => 0.65,
            _ => 1.04,
        })
        .sum()
}
impl Scene {
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32, alpha: f32) {
        self.items.push(Shape {
            x,
            y,
            w,
            h,
            radius: r,
            color,
            alpha,
            text: String::new(),
            size: 0.,
            center: false,
            right: false,
        })
    }
    fn label(&mut self, x: f32, cy: f32, w: f32, size: f32, color: u32, text: &str, right: bool) {
        self.items.push(Shape {
            x,
            y: cy - size * 0.7,
            w,
            h: size * 1.4,
            radius: 0.,
            color,
            alpha: 1.,
            text: text.into(),
            size,
            center: false,
            right,
        })
    }
}
pub fn scene(v: &View, s: &Settings, width: i32, height: i32) -> Option<Scene> {
    let c = match v {
        View::Finished { card } | View::Growing { card, .. } => card,
        _ => return None,
    };
    let e = s.enhance;
    let [dx, dy] = s.offsets[e as usize];
    let f = height as f32 / 1125.;
    let z = s.zoom.clamp(80, 160) as f32 / 100.;
    // Relative to the physical HUD top, measured independently on each 2160p crop.
    let (edge, top, step, centers) = if e {
        (
            TRAIN_EDGE,
            146.,
            44.8,
            [267., 353., 439., 525., 611., 697., 783.].map(|n| n / 1.92),
        )
    } else {
        (
            DETAIL_EDGE,
            157.,
            36.4,
            [103., 141., 179., 215.4, 251.8, 288.2, 324.6],
        )
    };
    let center = |i: usize| centers[i];
    let first = center(0);
    let w = WIDTH * z;
    let pad = PAD * z;
    let inner = w - 2. * pad;
    let bottom = center(if e { 6 } else { c.rows.len() - 1 }) + step / 2. + 6.;
    let footer_scale = z.min(1.25);
    let h = bottom
        + if matches!(v, View::Growing { .. }) {
            100. * footer_scale
        } else {
            0.
        };
    let x = if e {
        edge * f
    } else {
        width as f32 - (2000. - edge + w) * f
    };
    let mut a = Scene {
        x: ((x + dx as f32 * f).round() as i32).clamp(0, (width - (w * f).ceil() as i32).max(0)),
        y: (((top + dy as f32) * f).round() as i32)
            .clamp(0, (height - (h * f).ceil() as i32).max(0)),
        w: (w * f).ceil() as i32,
        h: (h * f).ceil() as i32,
        items: vec![],
    };
    let rank = tint(c.grade);
    a.rect(0., 0., w, h, 9., 0x192538, 0.91);
    a.rect(pad, first - step / 2. - 1., inner, 1., 0., 0x86CEFF, 0.45);
    let big = z.min(1.35);
    a.label(
        pad,
        if e { 27. } else { 18. },
        inner,
        (16. * big).min(inner / units(&format!("{} · C{}", c.role, c.cost))),
        0xF1F6FF,
        &format!("{} · C{}", c.role, c.cost),
        false,
    );
    a.label(
        pad,
        if e { 76. } else { 53. },
        inner * 0.69,
        27. * big,
        rank,
        &c.score,
        false,
    );
    a.label(
        pad + inner * 0.69,
        if e { 76. } else { 53. },
        inner * 0.31,
        if c.grade.len() > 1 {
            14. * big
        } else {
            24. * big
        },
        rank,
        c.grade,
        true,
    );
    if let View::Growing {
        forecast: f,
        target,
        ..
    } = v
    {
        let q = footer_scale;
        a.rect(pad, bottom, inner, 0.75, 0., 0x86ceff, 0.36);
        let goal = target
            .split_once("目标 ")?
            .1
            .replace(".00", "")
            .replace('（', " ")
            .replace('）', "");
        let title = format!("{}/5 · 冲 {}", c.rows.len() - 2, goal);
        a.label(
            pad,
            bottom + 15. * q,
            inner,
            (13. * q).min(inner / units(&title)),
            0xffda88,
            &title,
            false,
        );
        let cell = (inner - 8. * z) / 2.;
        let second = w - pad - cell;
        let y1 = bottom + 39. * q;
        let y2 = bottom + 59. * q;
        a.rect(w / 2., y1 - 7. * q, 0.5, 34. * q, 0., 0x86ceff, 0.22);
        let advice_color = if f.advice.starts_with("建议停手") || f.advice.starts_with("主词条不对")
        {
            0xff837a
        } else if f.advice == "偏低 · 慎继续" {
            0xffda88
        } else {
            0x50de83
        };
        let label = if c.rows.len() == 2 && c.rows[0].class != "wrong_main" {
            "白胚基准"
        } else {
            "达标"
        };
        let cells = [
            (pad, y1, label, &f.chance),
            (second, y1, "上限", &f.ceiling),
            (pad, y2, "下条有效", &f.effective),
        ];
        let gap = 2. * z;
        let size = cells.iter().fold(
            (10.5 * q).min(cell / units(&f.crit)),
            |size, (_, _, name, value)| size.min((cell - gap) / (units(name) + units(value))),
        );
        for (x, y, name, value) in cells {
            let label_w = units(name) * size;
            a.label(x, y, label_w, size, 0xcbd1dd, name, false);
            a.label(
                x + label_w + gap,
                y,
                cell - label_w - gap,
                size,
                0x86ceff,
                value,
                true,
            );
        }
        a.label(second, y2, cell, size, 0xcbd1dd, &f.crit, false);
        let conclusion = f.conclusion();
        a.label(
            pad,
            bottom + 84. * q,
            inner,
            (12. * q).min(inner / units(&conclusion)),
            advice_color,
            &conclusion,
            false,
        );
    }
    for (i, r) in c.rows.iter().enumerate() {
        let y = center(i);
        let tint = match r.class {
            "wrong_main" => 0xff837a,
            "valid_s" => 0xffda88,
            "valid_a" => 0xbf89ff,
            "valid_b" => 0x50de83,
            _ => 0xcbd1dd,
        };
        let max = r.count != 0 && r.tier == r.count;
        if i == 2 {
            a.rect(pad, y - step / 2., inner, 1., 0., 0xffda88, 0.8)
        }
        let size = (18. * z).min(if max { 18. } else { step * 0.60 });
        let start = pad;
        let len = if c.rows.iter().any(|row| row.current.is_some()) {
            52. * z
        } else {
            62. * z
        };
        if max {
            a.label(
                start,
                y - 13.,
                len,
                8. * z.min(1.05),
                0xff565c,
                "★ MAX",
                true,
            )
        }
        a.label(
            start,
            y,
            len,
            size.min(len / units(&r.value)),
            if max { 0xff565c } else { tint },
            &r.value,
            true,
        );
        let score_color = if r.class == "wrong_main" {
            tint
        } else {
            0x86ceff
        };
        let right = start + len + 4. * z;
        let room = w - pad - right;
        if let Some(current) = &r.current {
            let hint = format!("({current})");
            let gap = 2. * z;
            let scale = z
                .min(1.25)
                .min((room - gap) / (15. * units(&r.score) + 10. * units(&hint)));
            let hint_w = 10. * scale * units(&hint);
            a.label(
                right,
                y,
                room - hint_w - gap,
                15. * scale,
                score_color,
                &r.score,
                true,
            );
            a.label(
                w - pad - hint_w,
                y,
                hint_w,
                10. * scale,
                0xabbccd,
                &hint,
                true,
            );
        } else {
            a.label(
                right,
                y,
                room,
                size.min(16. * z),
                score_color,
                &r.score,
                true,
            );
        }
        if r.count > 0 {
            let stride = inner / r.count as f32;
            for j in 0..r.count {
                a.rect(
                    pad + j as f32 * stride,
                    y + size * 0.50 + 2.,
                    stride - 2.,
                    2.,
                    1.,
                    if r.score == "0.00" { 0x697381 } else { tint },
                    if r.score == "0.00" {
                        if j < r.tier {
                            0.23
                        } else {
                            0.08
                        }
                    } else if j < r.tier {
                        0.92
                    } else {
                        0.16
                    },
                )
            }
        }
    }
    for i in c.rows.len()..if e { 7 } else { 0 } {
        a.label(pad, center(i), inner, 16. * z, 0x8595ac, "未激活", false)
    }
    for t in &mut a.items {
        t.x *= f;
        t.y *= f;
        t.w *= f;
        t.h *= f;
        t.size *= f;
        t.radius *= f
    }
    Some(a)
}
pub const PENDING: &str = "待确认 · 请选择角色";
// Append after all positioning and scaling so existing glyphs keep their exact physical coordinates.
pub fn live_scene(
    view: &View,
    s: &Settings,
    width: i32,
    height: i32,
    status: &str,
) -> Option<Scene> {
    live_with_swap(view, s, width, height, status, None, "Alt+E")
}
pub fn live_with_swap(
    view: &View,
    s: &Settings,
    width: i32,
    height: i32,
    status: &str,
    swap: Option<&crate::swap::QuickSwap>,
    shortcut: &str,
) -> Option<Scene> {
    let f = height as f32 / 1125.;
    let mut a = if let Some(a) = scene(view, s, width, height) {
        a
    } else {
        let w = (WIDTH * s.zoom.clamp(80, 160) as f32 / 100. * f).ceil() as i32;
        let [dx, dy] = s.offsets[s.enhance as usize];
        let (x, y) = if s.enhance {
            (TRAIN_EDGE * f, 146.)
        } else {
            (width as f32 - (2000. - DETAIL_EDGE) * f - w as f32, 157.)
        };
        let mut a = Scene {
            x: (x + dx as f32 * f).round() as i32,
            y: ((y + dy as f32) * f).round() as i32,
            w,
            h: 0,
            items: vec![],
        };
        a.rect(0., 0., w as f32, 0., 6. * f, 0x192538, 0.91);
        a
    };
    let extra = (48. * f).round();
    let pad = PAD * f * s.zoom.clamp(80, 160) as f32 / 100.;
    if let Some(q) = swap.filter(|_| a.h > 0) {
        // Keep the narrow roll columns anchored to the game; leave a clear
        // gap before the wider comparison so the rounded corners never touch.
        let top = a.h as f32 + (8. * f).round();
        let wide = a.w.max((285. * f).ceil() as i32);
        let shift = wide - a.w;
        a.x -= shift;
        for item in &mut a.items {
            item.x += shift as f32;
        }
        a.w = wide;
        let available = a.w as f32 - 2. * pad;
        let block = if q.panel.is_some() { 113. } else { 86. };
        a.h = (top + block * f).round() as i32;
        a.rect(
            0.,
            top,
            wide as f32,
            a.h as f32 - top + extra,
            9. * f,
            0x192538,
            0.91,
        );
        let delta = q.panel.map_or(q.delta, |(old, new)| new - old);
        let color = if delta > 0 { 0x82efb3 } else { 0xff9285 };
        let name = crate::overview::short_name(&q.name, if q.same_name { 7 } else { 9 });
        let title = match (q.same_name, delta > 0) {
            (true, true) => format!("同名替换 · {name} · 建议换"),
            (true, false) => format!("同名替换 · {name} · 无提升"),
            (false, true) => format!("建议换掉 · {name}"),
            (false, false) => format!("无提升 · 替 {name}"),
        };
        let title = if q.branch.is_empty() {
            title
        } else {
            format!(
                "{} · {}C · {}",
                q.branch.split('·').next().unwrap_or_default(),
                q.cost,
                if delta > 0 { "建议换" } else { "无提升" }
            )
        };
        let title = if q.margin_bp.is_none() {
            title
        } else {
            format!("{title} · {}", q.goal_status())
        };
        a.label(
            pad,
            top + 16. * f,
            available,
            (18. * f).min(available / (units(&title) + 0.6)),
            color,
            &title,
            false,
        );
        let mut y = 44.;
        let mut row = |label: &str, old: i64, new: i64, colors: [u32; 2]| {
            let digits = if label == "综合" && (new - old).abs() >= 10 {
                1
            } else {
                2
            };
            let value = |n: i64| format!("{:.*}", digits, n as f64 / 100.);
            let diff = format!("{:+.*}", digits, (new - old) as f64 / 100.);
            let mut x = pad;
            for (part, ratio, c) in [
                (label, 0.17, 0xfff6e7),
                (&value(old), 0.235, colors[0]),
                ("→", 0.10, 0xd8d8d8),
                (&value(new), 0.235, colors[1]),
                (&diff, 0.26, if new > old { 0xeab704 } else { 0xd8d8d8 }),
            ] {
                let w = available * ratio;
                a.label(
                    x,
                    top + y * f,
                    w,
                    (17. * f).min(w / (units(part) + 0.15)),
                    c,
                    part,
                    part == diff,
                );
                x += w;
            }
            y += 27.;
        };
        if let Some((old, new)) = q.panel {
            row("综合", old, new, [old, new].map(panel_tint));
        }
        row("声骸", q.old, q.old + q.delta, q.grades().map(tint));
        a.label(
            pad,
            top + y * f,
            available,
            (15. * f).min(available / (units(&q.changes) + 0.6)),
            0xdbebf5,
            &q.changes,
            false,
        );
    }
    let available = a.w as f32 - 2. * pad;
    if a.h > 0 {
        a.rect(pad, a.h as f32, available, 0.55 * f, 0., 0x86ceff, 0.30);
    }
    let cy = a.h as f32 + 14. * f;
    a.h += extra as i32;
    if swap.is_none() || a.items[0].h == 0. {
        a.items[0].h = a.h as f32;
    }
    a.x = a.x.clamp(0, (width - a.w).max(0));
    a.y = a.y.clamp(0, (height - a.h).max(0));
    a.label(
        pad,
        cy,
        available,
        (10.5 * f).min(available / units(status).max(1.)),
        if status.contains("(已锁") {
            0xffc34d
        } else {
            0xbad1e3
        },
        status,
        false,
    );
    let hint = format!("按 {shortcut} 切换角色");
    a.label(
        pad,
        cy + 18. * f,
        available,
        (10. * f).min(available / (units(&hint) + 1.)),
        0xaac4d9,
        &hint,
        false,
    );
    Some(a)
}
#[test]
fn marked_regions() {
    let views = crate::Rules::baseline().samples();
    let mut s = Settings {
        sample: 4,
        enhance: false,
        visible: true,
        offsets: [[0, 0]; 2],
        zoom: 100,
    };
    let a = scene(&views[4], &s, 2000, 1125).unwrap();
    assert_eq!((a.x, a.y, a.w), (1386, 157, 166));
    {
        let scene = scene(&views[0], &s, 3840, 2160).unwrap();
        assert_eq!((scene.x, scene.y), (2661, 301));
        let values = scene
            .items
            .iter()
            .filter(|x| {
                ["18.0%", "2280", "13.8%", "470", "11.6%", "8.6%", "9.3%"]
                    .contains(&x.text.as_str())
            })
            .collect::<Vec<_>>();
        assert_eq!(values.len(), 7);
        for (v, expected) in values
            .iter()
            .zip([260., 298., 336., 373., 409., 445., 482.])
        {
            assert!((v.y + v.h / 2. + scene.y as f32 - expected * 1.92).abs() < 2.);
        }
    }
    s.enhance = true;
    let b = scene(&views[4], &s, 2000, 1125).unwrap();
    assert_eq!((b.x, b.y, b.w), (727, 146, 166));
    for (w, h) in [(2560, 1440), (3840, 2160)] {
        let b = scene(&views[4], &s, w, h).unwrap();
        let item = b.items.iter().find(|i| i.text == "18.0%").unwrap();
        assert!((b.y as f32 + item.y + item.h / 2. - 285. * h as f32 / 1125.).abs() < 1.);
    }
}
#[test]
fn alignment_same_header() {
    let views = crate::Rules::baseline().samples();
    for e in [true, false] {
        let s = Settings {
            enhance: e,
            visible: true,
            zoom: 100,
            offsets: [[0, 0]; 2],
            sample: 4,
        };
        let a = scene(&views[4], &s, 3840, 2160).unwrap();
        let b = scene(&views[0], &s, 3840, 2160).unwrap();
        assert_eq!(a.w, 319);
        assert_eq!((a.x, a.y), (b.x, b.y));
        let find = |a: &Scene, v: &str| {
            let t = a.items.iter().find(|r| r.text == v).unwrap();
            (t.y + t.h / 2., t.size)
        };
        assert_eq!(find(&a, "19.20"), find(&b, "31.40"));
        let rows: Vec<_> = a
            .items
            .iter()
            .filter(|r| {
                ["18.0%", "2280", "13.8%", "470", "11.6%", "未激活"].contains(&r.text.as_str())
            })
            .map(|r| r.y + r.h / 2.)
            .collect();
        let expected: &[f32] = if e {
            &[267., 353., 439., 525., 611., 697., 783.]
        } else {
            &[198., 271., 344., 414., 483.]
        };
        assert_eq!(rows.len(), expected.len());
        for (&y, &ref_y) in rows.iter().zip(expected) {
            assert!((y - ref_y).abs() < 1.)
        }
        assert!(find(&a, "达标").0 > rows.last().unwrap() + 30.);
        assert!(a.items.iter().any(|t| t.text == "下条有效"));
        assert!(!b.items.iter().any(|t| t.text == "达标"));
    }
}

#[test]
fn live_footer_keeps_every_row() {
    let v = crate::Rules::baseline().samples();
    for enhance in [true, false] {
        for sample in [0, 4] {
            let s = Settings {
                sample,
                enhance,
                zoom: 100,
                offsets: [[0, 0]; 2],
                visible: true,
            };
            let a = scene(&v[sample], &s, 3840, 2160).unwrap();
            let b =
                live_scene(&v[sample], &s, 3840, 2160, "继承 · 荣斗铸锋 · 漂泊者·导电").unwrap();
            assert_eq!((a.x, a.y, 319, a.h + 92), (b.x, b.y, b.w, b.h));
            assert_eq!(a.items.len() + 3, b.items.len());
            for (x, y) in a.items.iter().zip(&b.items).skip(1) {
                assert_eq!((x.x, x.y, x.h, x.size), (y.x, y.y, y.h, y.size));
            }
            let t = &b.items[b.items.len() - 2];
            assert_eq!(b.items.last().unwrap().text, "按 Alt+E 切换角色");
            assert_eq!(t.color, 0xbad1e3);
            let locked = live_scene(&v[sample], &s, 3840, 2160, "流云逝尽 · 安娜(已锁)").unwrap();
            assert_eq!(locked.items[locked.items.len() - 2].color, 0xffc34d);
            assert!(t.y >= a.h as f32 && t.y + t.h <= b.h as f32 && t.x + t.w <= 319.);
            let p = live_scene(
                &View::Uncertain { reason: PENDING },
                &s,
                3840,
                2160,
                PENDING,
            )
            .unwrap();
            assert_eq!(p.items.len(), 3);
            assert_eq!(p.items[1].text, PENDING);
        }
    }
}

#[test]
fn projected_hint_fits_score_column() {
    let rules = crate::Rules::baseline();
    let v = rules.sample(1210, 1, 0, &[("攻击", 36), ("小生命", 4560)]);
    for enhance in [false, true] {
        let s = Settings {
            sample: 0,
            enhance,
            zoom: 100,
            offsets: [[0, 0]; 2],
            visible: true,
        };
        let a = scene(&v, &s, 3840, 2160).unwrap();
        assert_eq!(a.w, 319);
        let value = a.items.iter().find(|v| v.text == "3.6%").unwrap();
        let score = a
            .items
            .iter()
            .find(|v| v.text == "4.61" && v.right)
            .unwrap();
        let hint = a.items.iter().find(|v| v.text == "(0.92)").unwrap();
        assert!(
            value.x + value.w < score.x && score.x + score.w < hint.x && hint.x + hint.w <= 319.
        );
        assert!((hint.size * units(&hint.text) - hint.w).abs() < 0.01);
        assert_eq!(a.items.iter().filter(|v| v.color == 0xabbccd).count(), 1);
        assert!((value.y + value.h / 2. - if enhance { 267. } else { 198. }).abs() < 1.);
    }
}

#[test]
fn wide_live_positions_and_grid() {
    let samples = crate::Rules::baseline().samples();
    for (enhance, anchor, centers) in [
        (false, (2661, 301), [499, 572, 645, 715, 784, 854, 924]),
        (true, (1396, 280), [547, 633, 719, 805, 891, 977, 1063]),
    ] {
        let settings = Settings {
            enhance,
            sample: 0,
            visible: true,
            zoom: 100,
            offsets: [[0, 0]; 2],
        };
        let a = live_scene(
            &samples[0],
            &settings,
            3840,
            2160,
            "长路启航 · 爱弥斯(套装)",
        )
        .unwrap();
        assert_eq!((a.x, a.y), anchor);
        assert_eq!(a.w, 319);
        let rows: Vec<_> = a
            .items
            .iter()
            .filter(|v| v.right && v.x < 25. && v.text != "★ MAX")
            .map(|v| (v.y + v.h / 2.).round() as i32 + a.y)
            .collect();
        assert_eq!(rows, centers);
        let a = live_scene(
            &samples[4],
            &settings,
            3840,
            2160,
            "继承 · 长路启航 · 爱弥斯",
        )
        .unwrap();
        let get = |text: &str| a.items.iter().find(|v| v.text == text).unwrap();
        let (l, r, b) = (get("达标"), get("上限"), get("下条有效"));
        assert_eq!(l.x, b.x);
        assert_eq!((l.size, r.size), (b.size, b.size));
        assert!(r.x > 148. && b.y > l.y + l.h);
        let footer = a.items.last().unwrap();
        assert!(a.h as f32 - footer.y - footer.h >= 14.);
        for (i, x) in a
            .items
            .iter()
            .enumerate()
            .filter(|(_, v)| !v.text.is_empty())
        {
            assert!(x.x >= 20. && x.x + x.w <= 299., "{}", x.text);
            for y in a.items.iter().skip(i + 1).filter(|v| !v.text.is_empty()) {
                if (x.y + x.h / 2. - y.y - y.h / 2.).abs() < 0.1 {
                    assert!(
                        x.x + x.w <= y.x + 0.01 || y.x + y.w <= x.x + 0.01,
                        "{} / {}",
                        x.text,
                        y.text
                    );
                }
            }
        }
    }
}

pub fn overview_scene(o: &crate::overview::Overview, width: i32, height: i32) -> Scene {
    let f = height as f32 / 1125.;
    let w = 200.;
    let score_y = if o.panel.is_some() { 69. } else { 42. };
    let slots_top = score_y + 35.;
    let slots_end = slots_top + 10. + 22. * o.slots.len() as f32;
    let lines = o.advice.len().min(3) + usize::from(o.energy.is_some());
    let footer = slots_end + 25. * lines as f32 + 16.;
    let card_height = footer + 18.;
    let mut a = Scene {
        x: (width as f32 * 0.7955) as i32,
        y: (height as f32 * 0.12) as i32,
        w: (w * f).ceil() as i32,
        h: (card_height * f).ceil() as i32,
        items: vec![],
    };
    let ink = 0xfff7e6;
    let dim = 0xd4dadb;
    let amber = 0xffcb72;
    let label = |a: &mut Scene,
                 x: f32,
                 y: f32,
                 width: f32,
                 size: f32,
                 color: u32,
                 text: &str,
                 right: bool| {
        let font = size.min(width / (units(text) + 0.6));
        a.label(x * f, y * f, width * f, font * f, color, text, right);
    };
    a.rect(0., 0., w * f, card_height * f, 11. * f, 0x1c2936, 0.62);
    a.rect(10. * f, 9. * f, 3. * f, 13. * f, 1. * f, 0x7ad9ff, 1.);
    label(&mut a, 18., 16., w - 28., 15., ink, &o.role, false);
    let (fallback, grade) = o
        .total
        .map(|(n, g)| (crate::number(n), g))
        .unwrap_or_else(|| ("待确认".into(), "—"));
    let mut score_row = |y: f32, text: &str, g: &str, c: u32| {
        label(&mut a, 10., y, w - 60., 21., c, text, false);
        // Opaque backing keeps moving game particles out of the badge.
        a.rect(
            (w - 47.) * f,
            (y - 11.) * f,
            37. * f,
            22. * f,
            5. * f,
            0x263443,
            1.,
        );
        label(&mut a, w - 47., y, 37., 14., c, g, false);
        a.items.last_mut().unwrap().center = true;
    };
    if let Some((score, g)) = &o.panel {
        score_row(42., score, g, tint(g));
    }
    score_row(score_y, &format!("声骸 {fallback}"), grade, tint(grade));
    label(
        &mut a,
        10.,
        score_y + 23.,
        w - 20.,
        10.,
        if o.warning { amber } else { 0x82e6bb },
        &o.sets,
        false,
    );
    for y in [
        Some(slots_top),
        Some(slots_end),
        (lines > 0).then_some(footer - 16.),
    ]
    .into_iter()
    .flatten()
    {
        a.rect(10. * f, y * f, (w - 20.) * f, 0.7 * f, 0., 0x82a6c8, 0.35);
    }
    for (i, slot) in o.slots.iter().enumerate() {
        let y = slots_top + 14. + i as f32 * 22.;
        let mark = Some(i) == o.weakest;
        if mark {
            a.rect(
                5. * f,
                (y - 10.) * f,
                (w - 10.) * f,
                20. * f,
                4. * f,
                amber,
                0.11,
            );
        }
        if let Some(v) = slot {
            let name = crate::overview::short_name(&v.name, 6);
            label(&mut a, 9., y, 21., 13., dim, &format!("{}C", v.cost), false);
            label(
                &mut a,
                32.,
                y,
                87.,
                15.,
                if mark { amber } else { ink },
                &name,
                false,
            );
            label(
                &mut a,
                120.,
                y,
                46.,
                15.,
                tint(v.grade),
                &crate::number(v.score),
                true,
            );
            label(&mut a, 167., y, 25., 13., tint(v.grade), v.grade, true);
        } else {
            label(&mut a, 10., y, w - 20., 12., dim, "—  暂无评分", false);
        }
    }
    let mut next_y = slots_end + 13.;
    if let Some((text, met)) = &o.energy {
        label(
            &mut a,
            10.,
            next_y,
            w - 20.,
            14.,
            if *met { 0x8af2d7 } else { amber },
            text,
            false,
        );
        next_y += 25.;
    }
    for (i, text) in o.advice.iter().take(3).enumerate() {
        let line = if i == 0 && o.weakest.is_some() && o.total.is_some() {
            format!("最弱 {text}")
        } else {
            text.clone()
        };
        label(
            &mut a,
            10.,
            next_y + 25. * i as f32,
            w - 20.,
            13.,
            if i == 0 { amber } else { ink },
            &line,
            false,
        );
    }
    label(
        &mut a,
        10.,
        footer,
        w - 20.,
        9.,
        dim,
        &format!("快照 {} · 群刷新后同步", o.stamp),
        false,
    );
    a
}

#[test]
fn comparison_preserves_rows_and_fits() {
    let views = crate::Rules::baseline().samples();
    let swap = crate::swap::QuickSwap {
        branch: "声骸·手选".into(),
        margin_bp: Some(-1200),
        energy_delta_bp: 1000,
        cost: 4,
        panel: None,
        thresholds: [0, 2000, 3000, 3500, 4000, 4500],
        same_name: false,
        slot: 1,
        name: "异相·梦魇·凯尔匹".into(),
        old: 3371,
        delta: -1,
        changes: "暴击 -1.2%  暴伤 +4.8%  共效 +10.0%".into(),
    };
    for zoom in [80, 100, 160] {
        for enhance in [false, true] {
            for v in [&views[0], &views[4]] {
                let s = Settings {
                    zoom,
                    enhance,
                    sample: 0,
                    visible: true,
                    offsets: [[0, 0]; 2],
                };
                let before = live_scene(v, &s, 2560, 1440, "底栏").unwrap();
                let after =
                    live_with_swap(v, &s, 2560, 1440, "底栏", Some(&swap), "Ctrl+Shift+Q").unwrap();
                assert_eq!(after.h - before.h, 120);
                let hint = after.items.last().unwrap();
                assert_eq!(hint.text, "按 Ctrl+Shift+Q 切换角色");
                let source = &after.items[after.items.len() - 2];
                assert_eq!(source.text, "底栏");
                assert!(source.y + source.h < hint.y && hint.y + hint.h <= after.h as f32);
                let delta = after
                    .items
                    .iter()
                    .find(|v| v.text.contains("-0.01"))
                    .unwrap();
                assert_eq!(delta.color, 0xd8d8d8);
                assert!(after.items.iter().any(|v| v.text == "声骸"));
                assert!(after
                    .items
                    .iter()
                    .filter(|v| v.text == swap.changes || v.text.starts_with("无提升"))
                    .all(|v| v.x >= 0. && v.x + v.w <= after.w as f32 && v.y + v.h < source.y));
            }
        }
    }
}

#[test]
fn distinct_grade_scale_and_named_verdict() {
    assert_eq!(
        crate::GRADES.map(tint),
        [0xd9dfe9, 0x65ceff, 0xd18aff, 0xffe348, 0xff9b35, 0xff536c]
    );
    assert_eq!([0, 7200, 9000, 10500, 11500, 12500].map(panel_tint), RANKS);
    assert_eq!(
        crate::overview::short_name("异相·梦魇·超长声骸名字", 6),
        "梦魇·超长…"
    );
}

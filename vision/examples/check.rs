use vision::*;
fn main() -> anyhow::Result<()> {
    let mut e = Engine::load("models".as_ref())?;
    let rules = echo_core::Rules::baseline();
    let mut ctx = Context::default();
    for arg in std::env::args().skip(1) {
        let (mode, path) = arg.split_once(':').unwrap();
        let im = image::open(path)?.to_rgb8();
        let s = im.width() as f32 / 2000.;
        let roi = if mode == "t" { TRAIN } else { DETAIL };
        let Region(x, y, w, h) = roi.scale(s);
        let p = image::imageops::crop_imm(&im, x, y, w, h).to_image();
        let panels = [DETAIL, TRAIN].map(|r| {
            let Region(x, y, w, h) = r.scale(s);
            image::imageops::crop_imm(&im, x, y, w, h).to_image()
        });
        assert_eq!(
            Signal::detect(&panels, s).map(|x| x.training),
            Some(mode == "t"),
            "{path}"
        );
        let start = std::time::Instant::now();
        let words = e.read(&p, roi.scale(s))?;
        println!("{path} {:?}", start.elapsed());
        if let Some(c) = parse(&words, mode == "t", s, &rules) {
            println!("{:?}", c);
            if let Some((it, inherit)) = ctx.resolve(c, &rules, &Default::default(), None) {
                println!(
                    "role={} set={} source={:?} {:?}",
                    it.role,
                    it.set,
                    inherit,
                    rules.evaluate(&it, &Default::default())
                );
                continue;
            }
        }
        println!("FAIL");
        for a in &words {
            println!(
                "{:.0},{:.0} {:.0} {:.2} {}",
                a.x / s,
                a.y / s,
                a.b / s,
                a.confidence,
                a.text
            )
        }
    }
    Ok(())
}

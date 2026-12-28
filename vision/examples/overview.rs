use vision::*;
fn main() -> anyhow::Result<()> {
    let mut e = Engine::load("models".as_ref())?;
    let rules = echo_core::Rules::baseline();
    for (index, path) in std::env::args().skip(1).enumerate() {
        let src = image::open(path)?.to_rgb8();
        for width in [1920, 2560, 3840] {
            let im = image::imageops::resize(
                &src,
                width,
                width * 9 / 16,
                image::imageops::FilterType::Triangle,
            );
            let s = width as f32 / 2000.;
            let crop = |r: Region| {
                let Region(x, y, w, h) = r.scale(s);
                image::imageops::crop_imm(&im, x, y, w, h).to_image()
            };
            let signal = Signal::detect(&[DETAIL, TRAIN].map(crop), s);
            let words = e.overview(&crop(OVERVIEW), s)?;
            assert!(signal.is_none());
            let mut moving = im.clone();
            for (x, _, p) in moving.enumerate_pixels_mut() {
                if x >= width * 36 / 100 && x < width * 76 / 100 {
                    *p = image::Rgb([255; 3]);
                }
            }
            let shifted = [DETAIL, OVERVIEW].map(|r| {
                let Region(x, y, w, h) = r.scale(s);
                image::imageops::crop_imm(&moving, x, y, w, h).to_image()
            });
            assert!(Signal::detect(&shifted, s).is_none());
            assert!(shifted[1] == crop(OVERVIEW));
            let role = panel_role(&words, &rules);

            if std::env::var_os("CHECK_SIX_ROLES").is_some() {
                assert_eq!(role, Some([1311, 1306, 1213, 1413, 1312, 1512][index]));
            } else if std::env::var_os("CHECK_FOUR_ROLES").is_some() {
                assert_eq!(role, Some([1213, 1413, 1312, 1512][index]));
            } else if index == 0 {
                assert_eq!(role, Some(1213));
            } else {
                assert!(
                    role.is_some(),
                    "unrecognized {index} {width}: {:?}",
                    words
                        .iter()
                        .map(|w| (&w.text, w.confidence))
                        .collect::<Vec<_>>()
                );
            }
            println!("{width} single=false role={role:?} training=false");
        }
    }
    Ok(())
}

use anyhow::{ensure, Result};
use image::imageops::{crop_imm, resize, FilterType::Triangle};
pub use image::RgbImage;
use ort::{session::Session, value::Tensor};
use std::path::Path;
pub struct Engine {
    det: Session,
    rec: Session,
    dict: Vec<String>,
}
#[derive(Debug, Clone)]
pub struct Word {
    pub x: f32,
    pub y: f32,
    pub b: f32,
    pub text: String,
    pub confidence: f32,
}
// Coordinates in a 2000x1125 viewport. Both WGC and the fixture runner supply RGB panels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region(pub u32, pub u32, pub u32, pub u32);
// Include the equipped character line centered at y=991, above the buttons.
pub const DETAIL: Region = Region(1550, 140, 410, 870);
pub const OVERVIEW: Region = TRAIN;
pub const TRAIN: Region = Region(200, 140, 500, 460);
impl Region {
    pub fn scale(self, s: f32) -> Self {
        let f = |x: u32| (x as f32 * s).round() as u32;
        Self(f(self.0), f(self.1), f(self.2), f(self.3))
    }
}
type Rect = (u32, u32, u32, u32);
fn nchw(im: &RgbImage, dst: &mut [f32], stride: usize, det: bool) {
    for (x, y, p) in im.enumerate_pixels() {
        for c in 0..3 {
            let v = p[2 - c] as f32 / 255.;
            dst[(c * im.height() as usize + y as usize) * stride + x as usize] = if det {
                (v - [0.485, 0.456, 0.406][c]) / [0.229, 0.224, 0.225][c]
            } else {
                v * 2. - 1.
            };
        }
    }
}
// DB connected components on the thresholded probability map. UI text is horizontal,
// so use axis-aligned contours and the area/perimeter offset for unclip.
fn boxes(map: &[f32], w: usize, h: usize) -> Vec<Rect> {
    let mut seen = vec![false; w * h];
    let mut out = vec![];
    let mut q = Vec::new();
    for i in 0..w * h {
        if seen[i] || map[i] < 0.2 {
            continue;
        }
        seen[i] = true;
        q.push(i);
        let (mut l, mut t, mut r, mut b) = (w, h, 0, 0);
        let (mut n, mut sum) = (0, 0.);
        while let Some(j) = q.pop() {
            let (x, y) = (j % w, j / w);
            l = l.min(x);
            r = r.max(x);
            t = t.min(y);
            b = b.max(y);
            n += 1;
            sum += map[j];
            for yy in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let k = yy * w + xx;
                    if !seen[k] && map[k] >= 0.2 {
                        seen[k] = true;
                        q.push(k)
                    }
                }
            }
        }
        let (a, d) = (r - l + 1, b - t + 1);
        if a < 5 || d < 5 || sum / (n as f32) < 0.45 {
            continue;
        }
        let pad = (0.7 * (a * d) as f32 / (a + d) as f32).round() as usize;
        out.push((
            l.saturating_sub(pad) as _,
            t.saturating_sub(pad) as _,
            (r + 1 + pad).min(w) as _,
            (b + 1 + pad).min(h) as _,
        ));
        if out.len() == 96 {
            break;
        }
    }
    out
}
impl Engine {
    pub fn load(root: &Path) -> Result<Self> {
        let lib = if cfg!(windows) {
            "onnxruntime.dll"
        } else {
            "libonnxruntime.so.1.23.2"
        };
        ort::init_from(root.join(lib).canonicalize()?)?.commit();
        let session = |p: &str| -> Result<Session> {
            Ok(Session::builder()?
                .with_intra_threads(3)?
                .with_inter_threads(1)?
                .commit_from_file(root.join(p))?)
        };
        let mut dict = vec![String::new()];
        dict.extend(
            std::fs::read_to_string(root.join("ppocrv6_dict.txt"))?
                .lines()
                .map(String::from),
        );
        dict.push(" ".into());
        Ok(Self {
            det: session("det/det.onnx")?,
            rec: session("rec/rec.onnx")?,
            dict,
        })
    }
    pub fn read(&mut self, im: &RgbImage, roi: Region) -> Result<Vec<Word>> {
        self.read_region(im, roi, None)
    }
    pub fn overview(&mut self, im: &RgbImage, s: f32) -> Result<Vec<Word>> {
        self.read_region(im, OVERVIEW.scale(s), Some(OVERVIEW))
    }
    pub fn role_header(&mut self, im: &RgbImage, s: f32) -> Result<Vec<Word>> {
        let header = Region(1550, 140, 410, 224);
        let r = header.scale(s);
        let crop = crop_imm(im, 0, 0, r.2, r.3).to_image();
        self.read_region(&crop, r, Some(header))
    }
    fn read_region(
        &mut self,
        im: &RgbImage,
        roi: Region,
        header: Option<Region>,
    ) -> Result<Vec<Word>> {
        let training = roi.0 < roi.2;
        let base = header.unwrap_or(if training { TRAIN } else { DETAIL });
        let dim = |x: u32| x.div_ceil(32) as usize * 32;
        let (w, h) = (dim(base.2), dim(base.3));
        let mut data = vec![0.; 3 * w * h];
        nchw(&resize(im, w as _, h as _, Triangle), &mut data, w, true);
        let res = self
            .det
            .run(ort::inputs![Tensor::from_array(([1, 3, h, w], data))?])?;
        let (_, map) = res[0].try_extract_tensor::<f32>()?;
        ensure!(map.len() == w * h);
        let fx = |v: u32| v * im.width() / w as u32;
        let fy = |v: u32| v * im.height() / h as u32;
        let mut rects = boxes(map, w, h)
            .into_iter()
            .filter(|&(l, t, r, b)| {
                b - t > 12
                    && (header.is_some()
                        || training
                        || t < 50 && l < 90 && r - l < 365 // long skin names before +level
                        || t < 390 && (r - l) < 285
                        || l < 90 && r - l < 220 && r - l > 70
                        || t > 745 && r - l < 260)
            })
            .map(|(l, t, r, b)| (fx(l), fy(t), fx(r), fy(b)))
            .collect::<Vec<_>>();
        // DB may omit a single Han glyph entirely. Only recover an isolated
        // glyph at the character name anchor, never a suffix of a longer name.
        if header == Some(OVERVIEW) {
            let scale = im.width() as f32 / OVERVIEW.2 as f32;
            let px = |n: u32| (n as f32 * scale).round() as u32;
            let ink = |l, r| {
                (px(l)..px(r))
                    .flat_map(|x| (px(74)..px(99)).map(move |y| (x, y)))
                    .filter(|&(x, y)| im.get_pixel(x, y).0.into_iter().all(|v| v > 180))
                    .count()
            };
            if ink(24, 52) > 35
                && ink(54, 82) < 10
                && !rects
                    .iter()
                    .any(|&(l, t, _, b)| l < px(50) && (px(74)..px(100)).contains(&((t + b) / 2)))
            {
                rects.push((px(20), px(69), px(57), px(105)));
            }
        }
        rects.sort_by_key(|&(l, t, r, b)| 48 * (r - l) / (b - t).max(1));
        let mut words = vec![];
        for chunk in rects.chunks(6) {
            let width =
                |&(l, t, r, b): &Rect| ((r - l) * 48 / (b - t).max(1)).clamp(8, 768) as usize;
            let stride = chunk.iter().map(width).max().unwrap().div_ceil(16) * 16;
            let size = stride * 48 * 3;
            let mut input = vec![0.; size * chunk.len()];
            for (i, &(l, t, r, b)) in chunk.iter().enumerate() {
                let crop = crop_imm(im, l, t, r - l, b - t);
                nchw(
                    &resize(&*crop, width(&chunk[i]) as _, 48, Triangle),
                    &mut input[i * size..],
                    stride,
                    false,
                )
            }
            let res = self.rec.run(ort::inputs![Tensor::from_array((
                [chunk.len(), 3, 48, stride],
                input
            ))?])?;
            let (shape, probs) = res[0].try_extract_tensor::<f32>()?;
            let classes = shape[2] as usize;
            ensure!(
                classes <= self.dict.len(),
                "{classes} vs {}",
                self.dict.len()
            );
            for (seq, &(l, t, _, b)) in probs.chunks_exact(classes * shape[1] as usize).zip(chunk) {
                let (mut text, mut prev, mut conf, mut count) = (String::new(), 0, 0., 0);
                for step in seq.chunks_exact(classes) {
                    let mut best = 0;
                    for j in 1..classes {
                        if step[j] > step[best] {
                            best = j
                        }
                    }
                    if best != 0 && best != prev {
                        text.push_str(&self.dict[best]);
                        conf += step[best];
                        count += 1
                    }
                    prev = best
                }
                if count > 0 {
                    words.push(Word {
                        x: roi.0 as f32 + l as f32,
                        y: roi.1 as f32 + (b + t) as f32 / 2.,
                        b: (b - t) as f32,
                        text: text.replace(' ', ""),
                        confidence: conf / count as f32,
                    })
                }
            }
        }
        words.sort_by_key(|w| w.y as i32);
        Ok(words)
    }
}

mod parse;
pub use parse::*;
mod gate;
pub use gate::*;

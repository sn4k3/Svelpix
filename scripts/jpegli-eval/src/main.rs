//! Jpegli evaluation harness (ADR 0014). Not part of the workspace; see
//! docs/BENCHMARKS.md for how to build and run it.

use svelpix_codecs::{
    ChromaSampling, DecodedImage, JpegEncodeParams, MetricReference, PixelLayout, QuantTables,
    decode_jpeg, encode_jpeg,
};
use std::time::Instant;

fn jpegli_encode(img: &DecodedImage, quality: f32, sub420: bool) -> Vec<u8> {
    std::panic::catch_unwind(|| {
        let cs = match img.layout {
            PixelLayout::Rgb => jpegli::ColorSpace::JCS_RGB,
            PixelLayout::Gray => jpegli::ColorSpace::JCS_GRAYSCALE,
        };
        let mut c = jpegli::Compress::new(cs);
        c.set_size(usize::from(img.width), usize::from(img.height));
        c.set_quality(quality);
        c.set_optimize_coding(true);
        if img.layout == PixelLayout::Rgb {
            let f = if sub420 { 2 } else { 1 };
            let comps = c.components_mut();
            comps[0].h_samp_factor = f;
            comps[0].v_samp_factor = f;
            for k in 1..3 {
                comps[k].h_samp_factor = 1;
                comps[k].v_samp_factor = 1;
            }
        }
        let mut s = c.start_compress(Vec::new()).expect("start");
        s.write_scanlines(&img.pixels).expect("scanlines");
        s.finish().expect("finish")
    })
    .expect("jpegli panicked")
}

fn main() {
    let dir = std::env::args().nth(1).expect("corpus dir");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "jpg"))
        .collect();
    files.sort();
    println!("file,encoder,quality,bytes,score,encode_ms");
    for path in files {
        let data = std::fs::read(&path).unwrap();
        let img = decode_jpeg(&data).unwrap();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let sub420 = !name.contains("444");
        let reference = MetricReference::new(&img).unwrap();
        for q in (50..=100u8).step_by(2) {
            for enc in ["jpeg-encoder", "jpegli"] {
                let t = Instant::now();
                let out = if enc == "jpegli" {
                    jpegli_encode(&img, f32::from(q), sub420)
                } else {
                    encode_jpeg(
                        &img,
                        &JpegEncodeParams {
                            quality: q,
                            sampling: if sub420 {
                                ChromaSampling { h: 2, v: 2 }
                            } else {
                                ChromaSampling::FULL
                            },
                            tables: QuantTables::Robidoux,
                            progressive: false,
                        },
                    )
                    .unwrap()
                };
                let ms = t.elapsed().as_millis();
                let dec = decode_jpeg(&out).unwrap();
                let score = reference.ssimulacra2(&dec).unwrap();
                println!("{name},{enc},{q},{},{score:.3},{ms}", out.len());
            }
        }
    }
}

//! Copies an earlier version left with an outdated `iDOT` chunk are recorded in
//! local history as outputs. They are the one kind of known output that a
//! batch takes again.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use svelpix_core::{OptimizationPolicy, OptimizeOutcome, ReasonCode, optimize};
use svelpix_runtime::watch::{WatchOutput, WatchSession};
use svelpix_runtime::{
    BatchControl, BatchEvent, BatchRequest, DiscoveredFile, FileResult, FileStatus, History,
    RunContext, Settings, run_batch,
};

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0, |crc, &byte| {
        (0..8).fold(crc ^ u32::from(byte), |crc, _| {
            (crc >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1))
        })
    })
}

fn chunk(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = (body.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    out.extend_from_slice(&crc32(&out[4..]).to_be_bytes());
    out
}

/// A recompressed copy of a noisy picture, large enough that 40 bytes are far
/// below the 1 % savings minimum.
fn copy() -> Vec<u8> {
    let mut seed = 1u32;
    let pixels: Vec<u8> = (0..128 * 128 * 4)
        .map(|_| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 24) as u8 & 0x0f
        })
        .collect();
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 128, 128);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_compression(png::Compression::NoCompression);
    let mut writer = encoder.write_header().expect("header");
    writer.write_image_data(&pixels).expect("pixels");
    writer.finish().expect("finish");
    let policy = OptimizationPolicy::default();
    match optimize(&bytes, &policy, &AtomicBool::new(false)).outcome {
        OptimizeOutcome::Optimized(copy) => copy.bytes,
        OptimizeOutcome::Skipped(skipped) => panic!("{skipped:?}"),
    }
}

/// `copy` with an `iDOT` right after the header, pointing `offset` bytes on.
fn with_idot(copy: &[u8], offset: u32) -> Vec<u8> {
    let map: Vec<u8> = [1, 0, 128, offset]
        .into_iter()
        .flat_map(u32::to_be_bytes)
        .collect();
    let mut out = copy.to_vec();
    out.splice(33..33, chunk(b"iDOT", &map));
    out
}

/// One segment, on the `IDAT` right after the chunk: still true.
const TRUE: u32 = 28;
/// Past the end of the recompressed data.
const OUTDATED: u32 = 1 << 20;

fn request(files: &[&Path], out: &Path, known: &[&[u8]]) -> BatchRequest {
    BatchRequest {
        files: files
            .iter()
            .map(|path| DiscoveredFile {
                path: path.to_path_buf(),
                relative: path.file_name().expect("name").into(),
            })
            .collect(),
        output_dir: Some(out.to_path_buf()),
        known_outputs: Arc::new(
            known
                .iter()
                .map(|data| {
                    (
                        blake3::hash(data).to_hex().to_string(),
                        "balanced".to_owned(),
                    )
                })
                .collect::<HashMap<_, _>>(),
        ),
        ..Default::default()
    }
}

fn run(batch: &BatchRequest) -> Vec<FileResult> {
    let results = Mutex::new(Vec::new());
    run_batch(batch, &BatchControl::default(), &|event| {
        if let BatchEvent::Finished(file) = event {
            results.lock().expect("lock").push(*file);
        }
    });
    results.into_inner().expect("results")
}

fn file(folder: &Path, name: &str, data: &[u8]) -> PathBuf {
    let path = folder.join(name);
    std::fs::write(&path, data).expect("file");
    path
}

#[test]
fn only_an_outdated_idot_is_taken_out_of_the_history_skip() {
    let dir = tempfile::tempdir().expect("tmp");
    let out = dir.path().join("out");
    let clean = copy();
    let stale = with_idot(&clean, OUTDATED);
    let truthful = with_idot(&clean, TRUE);
    let cut = &stale[..stale.len() / 2];
    for (name, data, cleaned) in [
        ("stale.png", stale.as_slice(), true),
        ("plain.png", &clean, false),
        ("true.png", &truthful, false),
        ("cut.png", cut, false),
        ("other.png", b"not a picture", false),
    ] {
        let source = file(dir.path(), name, data);
        let results = run(&request(&[&source], &out, &[data]));
        let [result] = results.as_slice() else {
            panic!("{name}: {results:?}");
        };
        if cleaned {
            assert_eq!(result.status, FileStatus::Optimized, "{result:?}");
            let written = std::fs::read(result.output_path.as_ref().expect("output"));
            assert_eq!(written.expect("copy"), clean);
        } else {
            assert_eq!(result.reason, Some(ReasonCode::AlreadyOptimized), "{name}");
        }
        assert_eq!(std::fs::read(&source).expect("original"), data, "{name}");
    }

    // The cleaned copy is a known output like any other.
    let again = file(dir.path(), "again.png", &clean);
    let results = run(&request(&[&again], &out, &[&clean]));
    assert_eq!(results[0].reason, Some(ReasonCode::AlreadyOptimized));
}

#[test]
fn watched_folders_clean_an_outdated_idot_once() {
    let dir = tempfile::tempdir().expect("tmp");
    let base = svelpix_runtime::paths::resolve(dir.path()).expect("base");
    let (root, copies) = (base.join("photos"), base.join("copies"));
    std::fs::create_dir(&root).expect("folder");
    let settings = Settings::default();
    let folder = settings.watched_folder(root.clone());
    let clean = copy();
    let stale = with_idot(&clean, OUTDATED);
    let truthful = with_idot(&clean, TRUE);
    let sources = [
        file(&root, "stale.png", &stale),
        file(&root, "true.png", &truthful),
    ];
    let mut history = History::open_in_memory().expect("history");
    let context = RunContext {
        interface: "test",
        profile: settings.selected_profile(),
        privacy_mode: false,
    };
    let known = request(&[], &root, &[&stale, &truthful]).known_outputs;
    let pass = |history: &mut History, session: &mut WatchSession| {
        let mut batch = settings
            .watched_request(&folder, WatchOutput::Folder(copies.clone()))
            .expect("request");
        batch.files = request(&[&sources[0], &sources[1]], &root, &[]).files;
        batch.known_outputs = Arc::clone(&known);
        let results = session.run(batch, &BatchControl::default(), &|_| {});
        WatchSession::record(history, &context, &results, None).expect("record");
        results
    };

    let mut session = WatchSession::default();
    let first = pass(&mut history, &mut session);
    assert_eq!(first.len(), 2);
    for result in &first {
        if result.source_path == sources[0] {
            assert_eq!(result.status, FileStatus::Optimized, "{result:?}");
        } else {
            assert_eq!(result.status, FileStatus::Skipped, "{result:?}");
        }
    }
    assert!(pass(&mut history, &mut session).is_empty());
    // After a restart the history alone keeps both from being taken again.
    let mut restarted = WatchSession::from_history(Some(&history), false, Some(&root));
    assert!(pass(&mut history, &mut restarted).is_empty());
}

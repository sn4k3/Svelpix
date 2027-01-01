use std::path::Path;
use std::sync::{Arc, Mutex};

use svelpix_codecs::{ChromaSampling, JpegEncodeParams, QuantTables, encode_jpeg, synthetic};
use svelpix_core::{
    ExportFormat, ExportOptions, ExportPreset, ImageFormat, OptimizationPolicy, Profile,
    ReasonCode, ResizeRules,
};
use svelpix_runtime::{
    BatchControl, BatchEvent, BatchRequest, CollisionPolicy, DiscoveryFilter, FileStatus, History,
    Operation, RunContext, run_batch,
};

fn jpeg(quality: u8) -> Vec<u8> {
    encode_jpeg(
        &synthetic::photo_like(320, 240),
        &JpegEncodeParams {
            quality,
            sampling: ChromaSampling { h: 2, v: 2 },
            tables: QuantTables::AnnexK,
            progressive: false,
        },
    )
    .expect("encode")
}

fn request(roots: Vec<std::path::PathBuf>, out: &Path, dry_run: bool) -> BatchRequest {
    BatchRequest {
        roots,
        recursive: true,
        output_dir: Some(out.to_path_buf()),
        copy_suffix: None,
        policy: OptimizationPolicy::default(),
        dry_run,
        collision: CollisionPolicy::Rename,
        workers: 2,
        known_outputs: Default::default(),
        in_place: None,
        ..Default::default()
    }
}

#[test]
fn converts_folder_with_target_extensions_and_preserves_originals() {
    let dir = tempfile::tempdir().expect("tmp");
    let src = dir.path().join("in");
    let out = dir.path().join("out");
    std::fs::create_dir_all(src.join("nested")).expect("create source tree");
    let photo = jpeg(95);
    let sources = [src.join("a.JPEG"), src.join("nested/b.jpg")];
    for source in &sources {
        std::fs::write(source, &photo).expect("write fixture");
    }
    let mut req = request(vec![src.clone()], &out, false);
    req.operation = Operation::Export(ExportOptions::conversion(ExportFormat::Png));
    let results = Mutex::new(Vec::new());
    let summary = run_batch(&req, &BatchControl::default(), &|event| {
        if let BatchEvent::Finished(result) = event {
            results.lock().expect("results").push(*result);
        }
    });
    assert_eq!(summary.exported, 2, "{summary:?}");
    let results = results.into_inner().expect("results");
    for result in &results {
        assert_eq!(result.format, ImageFormat::Jpeg);
        assert_eq!(result.output_format, Some(ImageFormat::Png));
        assert_eq!(
            serde_json::to_value(result).expect("JSON")["output_format"],
            "png"
        );
    }
    for path in ["in/a.png", "in/nested/b.png"] {
        let output = std::fs::read(out.join(path)).expect("read converted PNG");
        assert!(output.starts_with(b"\x89PNG\r\n\x1a\n"));
    }

    req.output_dir = None;
    req.copy_suffix = Some("-copy".into());
    let collision = src.join("a-copy.png");
    std::fs::write(&collision, b"existing").expect("create collision");
    let summary = run_batch(&req, &BatchControl::default(), &|_| {});
    assert_eq!(summary.exported, 2, "{summary:?}");
    assert!(src.join("a-copy (1).png").is_file());
    assert!(src.join("nested/b-copy.png").is_file());
    assert_eq!(
        std::fs::read(collision).expect("read collision"),
        b"existing"
    );
    for source in &sources {
        assert_eq!(std::fs::read(source).expect("read original"), photo);
    }
}

#[test]
fn auto_conversion_names_the_copy_after_the_chosen_format() {
    let dir = tempfile::tempdir().expect("tmp");
    let photo = jpeg(95);
    let source = dir.path().join("photo.jpg");
    std::fs::write(&source, &photo).expect("write fixture");
    let mut req = request(vec![source.clone()], dir.path(), false);
    req.operation = Operation::Export(ExportOptions::conversion(ExportFormat::Auto));
    req.output_dir = None;
    req.copy_suffix = Some(String::new());
    let results = Mutex::new(Vec::new());
    let summary = run_batch(&req, &BatchControl::default(), &|event| {
        if let BatchEvent::Finished(result) = event {
            results.lock().expect("results").push(*result);
        }
    });
    assert_eq!(summary.exported, 1, "{summary:?}");
    let result = results.into_inner().expect("results").remove(0);
    let chosen = result.output_format.expect("chosen format");
    assert_ne!(chosen, ImageFormat::Jpeg);
    let written = std::fs::read_dir(dir.path())
        .expect("list")
        .map(|e| e.expect("entry").path())
        .find(|p| *p != source)
        .expect("converted copy");
    assert_eq!(
        svelpix_core::inspect::sniff_format(&std::fs::read(&written).expect("read copy")),
        chosen
    );
    assert_ne!(written.extension().and_then(|e| e.to_str()), Some("*"));
    assert_eq!(std::fs::read(source).expect("read original"), photo);
}

#[test]
fn converts_next_to_original_without_suffix_and_renames_collisions() {
    let dir = tempfile::tempdir().expect("tmp");
    let photo = jpeg(95);
    let source = dir.path().join("photo.JPG");
    let second = dir.path().join("other.jpg");
    let misleading = dir.path().join("misleading.PNG");
    for path in [&source, &second, &misleading] {
        std::fs::write(path, &photo).expect("write fixture");
    }
    let collision = dir.path().join("photo.png");
    std::fs::write(&collision, b"existing").expect("write collision");

    let mut req = request(
        vec![source.clone(), second.clone(), misleading.clone()],
        dir.path(),
        false,
    );
    req.operation = Operation::Export(ExportOptions::conversion(ExportFormat::Png));
    req.output_dir = None;
    req.copy_suffix = Some(String::new());
    let summary = run_batch(&req, &BatchControl::default(), &|_| {});
    assert_eq!(summary.exported, 2, "{summary:?}");
    for name in ["photo (1).png", "other.png"] {
        let bytes = std::fs::read(dir.path().join(name)).expect("read output");
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    }
    for path in [source, second, misleading] {
        assert_eq!(std::fs::read(path).expect("read original"), photo);
    }
    assert!(!dir.path().join("misleading (1).png").exists());
    assert_eq!(
        std::fs::read(collision).expect("read collision"),
        b"existing"
    );
}

#[test]
fn watched_copies_skip_sources_in_private_history() {
    let dir = tempfile::tempdir().expect("tmp");
    let root = svelpix_runtime::paths::resolve(dir.path()).expect("root");
    let source = root.join("source.jpg");
    let output = root.join("copies");
    let photo = jpeg(100);
    std::fs::write(&source, &photo).expect("source");
    let settings = svelpix_runtime::Settings {
        replace_originals: true,
        ..Default::default()
    };
    use svelpix_runtime::watch::{WatchOutput, WatchSession};
    let request = || {
        let mut req = settings
            .watched_request(
                &settings.watched_folder(root.clone()),
                WatchOutput::Folder(output.clone()),
            )
            .expect("copy request");
        req.files.push(svelpix_runtime::DiscoveredFile {
            path: source.clone(),
            relative: "source.jpg".into(),
        });
        req
    };
    let control = BatchControl::default();
    let mut history = History::open_in_memory().expect("history");
    let first = WatchSession::default().run(request(), &control, &|_| {});
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].status, FileStatus::Optimized);
    assert_eq!(first[0].output_path, Some(output.join("source.jpg")));
    assert_eq!(std::fs::read(&source).expect("unchanged original"), photo);
    WatchSession::record(
        &mut history,
        &RunContext {
            interface: "desktop",
            profile: settings.selected_profile(),
            privacy_mode: true,
        },
        &first,
        None,
    )
    .expect("record");
    let entries = history.recent(1).expect("recent");
    assert!(entries[0].source_path.is_none());
    assert!(entries[0].output_path.is_none());
    let resume = |history: &History, folder: &Path| {
        WatchSession::from_history(Some(history), false, Some(folder))
            .run(request(), &control, &|_| {})
            .len()
    };
    let elsewhere = dir.path().join("elsewhere");
    assert_eq!(resume(&history, dir.path()), 0);
    assert_eq!(resume(&history, &elsewhere), 0, "no path to compare");

    // With paths, another folder may handle the same image its own way.
    let mut history = History::open_in_memory().expect("history");
    let context = RunContext {
        interface: "desktop",
        profile: settings.selected_profile(),
        privacy_mode: false,
    };
    WatchSession::record(&mut history, &context, &first, None).expect("record");
    assert_eq!(resume(&history, dir.path()), 0);
    assert_eq!(resume(&history, &elsewhere), 1);
    let without_history = WatchSession::default().run(request(), &control, &|_| {});
    assert_eq!(without_history.len(), 1);
}

#[test]
fn watched_format_exclusions_use_content_and_leave_originals_and_history_alone() {
    use svelpix_core::ImageFormat::{Jpeg, Png};
    use svelpix_runtime::watch::{WatchOutput, WatchSession};

    let dir = tempfile::tempdir().expect("tmp");
    let root = svelpix_runtime::paths::resolve(dir.path()).expect("root");
    let path = root.join("photo.png");
    let photo = jpeg(100);
    std::fs::write(&path, &photo).expect("photo");

    let mut settings = svelpix_runtime::Settings::default();
    let mut folder = settings.watched_folder(root.clone());
    folder.replace_originals = true;
    folder.formats.set(Jpeg, false);

    let in_place = Arc::new(svelpix_runtime::InPlace {
        journal: svelpix_runtime::Journal::open(&root.join("journal.sqlite3")).expect("journal"),
        backup_dir: Some(root.join("backups")),
    });
    let mut session = WatchSession::replacing(None, &in_place.journal, true, &root)
        .expect("watch session")
        .ignoring_disabled_formats();
    let request = |settings: &svelpix_runtime::Settings,
                   folder: &svelpix_runtime::settings::WatchedFolder| {
        let mut req = settings
            .watched_request(folder, WatchOutput::Replace)
            .expect("request");
        req.in_place = Some(Arc::clone(&in_place));
        req.files.push(svelpix_runtime::DiscoveredFile {
            path: path.clone(),
            relative: "photo.png".into(),
        });
        req
    };
    let mut run = |settings: &svelpix_runtime::Settings,
                   folder: &svelpix_runtime::settings::WatchedFolder| {
        session.run(request(settings, folder), &BatchControl::default(), &|_| {})
    };

    assert!(folder.formats.enabled(Png));
    let excluded = run(&settings, &folder);
    assert!(excluded.is_empty());
    assert_eq!(std::fs::read(&path).expect("original"), photo);
    assert!(
        in_place
            .journal
            .list(1)
            .expect("journal entries")
            .is_empty()
    );
    assert!(!root.join("backups").exists());
    let mut history = History::open_in_memory().expect("history");
    WatchSession::record(
        &mut history,
        &RunContext {
            interface: "desktop",
            profile: settings.selected_profile(),
            privacy_mode: false,
        },
        &excluded,
        None,
    )
    .expect("record");
    assert!(history.recent(1).expect("recent").is_empty());

    folder.formats.set(Jpeg, true);
    settings.formats.set(Jpeg, false);
    assert!(run(&settings, &folder).is_empty());
    assert_eq!(std::fs::read(&path).expect("original"), photo);
    assert!(
        in_place
            .journal
            .list(1)
            .expect("journal entries")
            .is_empty()
    );

    // With nothing ticked the folder takes no file at all.
    settings.formats.set(Jpeg, true);
    let mut nothing = folder.clone();
    for format in svelpix_core::ImageFormat::SWITCHABLE {
        nothing.formats.set(format, false);
    }
    assert!(run(&settings, &nothing).is_empty());
    assert_eq!(std::fs::read(&path).expect("original"), photo);

    // A file over the size limit is told apart by its start: not reported
    // when its format is off, reported as too large when it is on.
    for (ticked, expected) in [(false, None), (true, Some(ReasonCode::ResourceLimit))] {
        folder.formats.set(Jpeg, ticked);
        let mut req = request(&settings, &folder);
        req.policy.limits.max_file_bytes = 16;
        let results = WatchSession::default().ignoring_disabled_formats().run(
            req,
            &BatchControl::default(),
            &|_| {},
        );
        assert_eq!(results.first().and_then(|result| result.reason), expected);
    }

    // A session that was not asked to ignore them, as on the command line,
    // still reports a switched-off format.
    folder.formats.set(Jpeg, false);
    let reported = WatchSession::default().run(
        request(&settings, &folder),
        &BatchControl::default(),
        &|_| {},
    );
    assert_eq!(
        reported.first().and_then(|result| result.reason),
        Some(ReasonCode::FormatDisabled)
    );
    assert_eq!(std::fs::read(&path).expect("original"), photo);
    folder.formats.set(Jpeg, true);

    // A later arrival can be considered as soon as both switches are on.
    // PNG is still off, so an extension-based filter would miss this file.
    folder.formats.set(Png, false);
    let allowed = run(&settings, &folder);
    assert_eq!(allowed.len(), 1);
    assert_eq!(allowed[0].format, Jpeg);
}

/// The update must not start replacing files of formats 1.2.0 did not have,
/// also when they are already waiting in the folder at the first start.
#[test]
fn a_replacing_folder_from_1_2_0_leaves_drawings_and_icons_alone() {
    use svelpix_runtime::watch::{WatchOutput, WatchSession};

    let dir = tempfile::tempdir().expect("tmp");
    let root = svelpix_runtime::paths::resolve(dir.path()).expect("root");
    let drawing = b"<svg xmlns='http://www.w3.org/2000/svg' width='16' height='16'>\n  \
                    <!-- editor -->\n  <rect width='8.000000' height='8.000000'/>\n</svg>\n";
    let pixels = synthetic::photo_like(16, 16);
    let bitmap = svelpix_codecs::lossless::ico::encode_dib(&svelpix_codecs::resize::Samples {
        width: 16,
        height: 16,
        channels: 4,
        alpha: true,
        data: pixels
            .pixels
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[r, g, b]| [r, g, b, 255].map(|v| u16::from(v) * 257))
            .collect(),
    })
    .expect("bitmap");
    let icon = svelpix_codecs::lossless::ico::pack(&[([16, 16, 0, 0, 1, 0, 32, 0], bitmap.into())])
        .expect("icon");
    let files: [(&str, &[u8]); 3] = [
        ("drawing.svg", drawing),
        ("app.ico", &icon),
        ("photo.jpg", &jpeg(100)),
    ];
    for (name, data) in files {
        std::fs::write(root.join(name), data).expect("waiting file");
    }

    let (settings, warning) = svelpix_runtime::settings::parse(&format!(
        "schema_version = 2\n[[watched_folders]]\npath = '{}'\nreplace_originals = true\n\
         initial_scan = true\nbackup_mode = 'none'\n",
        root.display()
    ));
    assert!(warning.is_none(), "{warning:?}");
    let in_place = Arc::new(svelpix_runtime::InPlace {
        journal: svelpix_runtime::Journal::open(&root.join("journal.sqlite3")).expect("journal"),
        backup_dir: None,
    });
    let mut req = settings
        .watched_request(&settings.watched_folders[0], WatchOutput::Replace)
        .expect("request");
    req.in_place = Some(Arc::clone(&in_place));
    for (name, _) in files {
        req.files.push(svelpix_runtime::DiscoveredFile {
            path: root.join(name),
            relative: name.into(),
        });
    }
    let results = WatchSession::replacing(None, &in_place.journal, false, &root)
        .expect("watch session")
        .ignoring_disabled_formats()
        .run(req, &BatchControl::default(), &|_| {});

    assert_eq!(results.len(), 1, "{results:?}");
    assert_eq!(results[0].status, FileStatus::Optimized, "{results:?}");
    assert_eq!(
        std::fs::read(root.join("drawing.svg")).expect("svg"),
        drawing
    );
    assert_eq!(std::fs::read(root.join("app.ico")).expect("ico"), icon);
}

/// Each result arrives as a changed file: taking it again would lose quality
/// every time, so this must hold without a history or a comment in the file.
#[test]
fn watched_replacement_settles_after_one_pass_without_history() {
    use svelpix_runtime::watch::{FolderScope, WatchOutput, WatchSession, retain_watch_inputs};
    let dir = tempfile::tempdir().expect("tmp");
    let root = dir.path().join("photos");
    let backup_parent = root.join("Photo backups");
    let managed_backup = backup_parent.join(svelpix_runtime::settings::backup_folder_name());
    let custom_backup = managed_backup.join("1-abc");
    let journal_dir = root.join("cfg");
    let old_backup = journal_dir.join("backups").join("1-abc");
    for folder in [&custom_backup, &old_backup] {
        std::fs::create_dir_all(folder).expect("folders");
    }
    let paths = [
        root.join("a.jpg"),
        custom_backup.join("b.jpg"),
        old_backup.join("c.jpg"),
    ];
    let photo = jpeg(100);
    for path in &paths {
        std::fs::write(path, &photo).expect("photo");
    }
    let settings = svelpix_runtime::Settings {
        backup_folder: Some(dir.path().join("Optimize backups")),
        ..svelpix_runtime::Settings::default()
    };
    let folder = svelpix_runtime::settings::WatchedFolder {
        replace_originals: true,
        backup_folder: Some(backup_parent),
        optimization_comment: false,
        skip_externally_optimized: false,
        reoptimize_copies: true,
        ..settings.watched_folder(root.clone())
    };
    let journal_path = journal_dir.join("journal.sqlite3");
    let run = || {
        let mut request = settings
            .watched_request(&folder, WatchOutput::Replace)
            .expect("request");
        let in_place = Arc::new(svelpix_runtime::InPlace {
            journal: svelpix_runtime::Journal::open(&journal_path).expect("journal"),
            backup_dir: settings.watched_backup_directory(&folder, None),
        });
        request.in_place = Some(Arc::clone(&in_place));
        request.files = paths
            .iter()
            .map(|path| svelpix_runtime::DiscoveredFile {
                path: svelpix_runtime::paths::resolve(path).expect("resolve"),
                relative: "x.jpg".into(),
            })
            .collect();
        let (_, config) = FolderScope::new(std::slice::from_ref(&folder), &root)
            .expect("enabled")
            .config()
            .expect("config");
        retain_watch_inputs(&mut request, &config);
        WatchSession::replacing(None, &in_place.journal, true, &root)
            .expect("session")
            .run(request, &BatchControl::default(), &|_| {})
    };
    let results = run();
    assert_eq!(results.len(), 1, "backups are never inputs: {results:#?}");
    assert!(results[0].replaced_original);
    let backup = results[0].backup_path.as_ref().expect("backup");
    assert!(backup.starts_with(&managed_backup));
    assert_eq!(std::fs::read(backup).expect("backup"), photo);
    let replaced = std::fs::read(&paths[0]).expect("replaced");
    assert!(replaced.len() < photo.len());
    for path in &paths[1..] {
        assert_eq!(std::fs::read(path).expect("backup"), photo);
    }

    assert!(run().is_empty(), "the result is not taken again");
    assert_eq!(std::fs::read(&paths[0]).expect("same"), replaced);

    // The same photo again is still an original.
    std::fs::write(&paths[0], &photo).expect("again");
    assert_eq!(run().len(), 1);

    // An original the user restored stays.
    {
        let journal = svelpix_runtime::Journal::open(&journal_path).expect("journal");
        let last = journal.list(1).expect("list")[0].id;
        svelpix_runtime::replace::restore(&journal, last).expect("restore");
    }
    assert!(run().is_empty());
    assert_eq!(std::fs::read(&paths[0]).expect("restored"), photo);
}

#[test]
fn optimizes_tree_into_separate_output_and_leaves_sources_untouched() {
    let dir = tempfile::tempdir().expect("tmp");
    let src = dir.path().join("Fotos de férias");
    std::fs::create_dir_all(src.join("dia 1")).expect("mkdir");
    let big = jpeg(100);
    std::fs::write(src.join("dia 1/praia.jpg"), &big).expect("w");
    std::fs::write(src.join("broken.jpg"), b"\xFF\xD8\xFF\xE0garbage").expect("w");
    let mut motion = jpeg(95);
    motion.extend_from_slice(b"\0\0\0\x18ftypmp42video");
    std::fs::write(src.join("motion.jpg"), &motion).expect("w");
    // Output folder nested inside the source tree must not be re-discovered.
    let out = src.join("Optimized");

    let events = Mutex::new(Vec::new());
    let summary = run_batch(
        &request(vec![src.clone()], &out, false),
        &BatchControl::default(),
        &|e| {
            if let BatchEvent::Finished(r) = e {
                events.lock().expect("lock").push(*r);
            }
        },
    );
    let results = events.into_inner().expect("lock");
    assert_eq!(summary.discovered, 3, "{results:#?}");
    assert_eq!(summary.processed, 3);
    assert_eq!(summary.optimized, 1, "{results:#?}");

    let ok = results
        .iter()
        .find(|r| r.status == FileStatus::Optimized)
        .expect("optimized");
    let out_path = ok.output_path.as_ref().expect("path");
    assert!(out_path.ends_with(Path::new("Optimized/Fotos de férias/dia 1/praia.jpg")));
    let written = std::fs::read(out_path).expect("read out");
    assert!(written.len() < big.len());
    assert_eq!(summary.saved_bytes, (big.len() - written.len()) as u64);
    // Originals untouched.
    assert_eq!(std::fs::read(src.join("dia 1/praia.jpg")).expect("r"), big);
    assert_eq!(std::fs::read(src.join("motion.jpg")).expect("r"), motion);

    let reasons: Vec<_> = results.iter().filter_map(|r| r.reason).collect();
    assert!(reasons.contains(&ReasonCode::InvalidContainer));
    assert!(reasons.contains(&ReasonCode::UnsupportedMotionPhoto));

    // Second run: the identical output is reused, never overwritten or
    // duplicated (renaming a different file is covered by the copy test).
    let again = run_batch(
        &request(vec![src.join("dia 1")], &out.join("Fotos de férias"), false),
        &BatchControl::default(),
        &|_| {},
    );
    assert_eq!((again.optimized, again.skipped), (0, 1));
    assert!(!out.join("Fotos de férias/dia 1/praia (1).jpg").exists());
    assert_eq!(std::fs::read(out_path).expect("r"), written);
}

#[test]
fn dry_run_writes_nothing() {
    let dir = tempfile::tempdir().expect("tmp");
    std::fs::write(dir.path().join("a.jpg"), jpeg(100)).expect("w");
    let out = dir.path().join("out");
    let summary = run_batch(
        &request(vec![dir.path().join("a.jpg")], &out, true),
        &BatchControl::default(),
        &|_| {},
    );
    assert_eq!(summary.optimized, 1);
    assert!(summary.saved_bytes > 0);
    assert!(!out.exists());
}

#[test]
fn png_batch_preserves_extension_original_and_history_identity() {
    let dir = tempfile::tempdir().expect("tmp");
    let source = dir.path().join("photo.PNG");
    let out = dir.path().join("output");
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 80, 80);
    encoder.set_compression(png::Compression::NoCompression);
    let mut writer = encoder.write_header().expect("header");
    writer.write_image_data(&[42; 80 * 80]).expect("pixels");
    writer.finish().expect("end");
    std::fs::write(&source, &bytes).expect("source");

    let batch = request(vec![source.clone()], &out, false);
    let run = |batch: &BatchRequest| {
        let result = Mutex::new(Vec::new());
        run_batch(batch, &BatchControl::default(), &|event| {
            if let BatchEvent::Finished(file) = event {
                result.lock().expect("lock").push(*file);
            }
        });
        result.into_inner().expect("results")
    };
    let results = run(&batch);
    let written = results.first().expect("result");
    assert_eq!(written.status, FileStatus::Optimized, "{written:?}");
    let path = written.output_path.as_ref().expect("output");
    assert_eq!(path.extension(), source.extension());
    assert_eq!(std::fs::read(&source).expect("original"), bytes);
    assert_eq!(
        run(&batch)[0].reason,
        Some(ReasonCode::IdenticalOutputExists)
    );

    let mut history = History::open(&dir.path().join("history.sqlite3")).expect("history");
    let context = RunContext {
        interface: "test",
        profile: batch.policy.profile,
        privacy_mode: true,
    };
    history.record(&context, &results, 1).expect("record");
    let mut again = request(vec![path.clone()], &dir.path().join("again"), false);
    again.known_outputs = Arc::new(history.known_outputs().expect("known"));
    assert_eq!(run(&again)[0].reason, Some(ReasonCode::AlreadyOptimized));
}

fn uncompressed_png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_compression(png::Compression::NoCompression);
    let mut writer = encoder.write_header().expect("header");
    let pixels: Vec<u8> = (0..width * height).map(|i| (i % 7 * 30) as u8).collect();
    writer.write_image_data(&pixels).expect("pixels");
    writer.finish().expect("end");
    bytes
}

#[test]
fn apng_batch_keeps_extension_and_enforces_maximum_bytes() {
    let dir = tempfile::tempdir().expect("tmp");
    let input = dir.path().join("input");
    std::fs::create_dir(&input).expect("input directory");
    let source = input.join("photo.APNG");
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 80, 80);
    encoder.set_compression(png::Compression::NoCompression);
    encoder.set_animated(2, 3).expect("animation");
    let mut writer = encoder.write_header().expect("header");
    for shade in [42, 17] {
        writer.write_image_data(&[shade; 80 * 80]).expect("frame");
    }
    writer.finish().expect("end");
    std::fs::write(&source, &bytes).expect("source");

    for (limit, expected) in [(1_000, FileStatus::Optimized), (16, FileStatus::Skipped)] {
        let out = dir.path().join(format!("limit-{limit}"));
        let mut batch = request(vec![input.clone()], &out, false);
        batch.operation = Operation::Export(ExportOptions::optimize_to_fit(90.0, limit));
        let result = Mutex::new(None);
        run_batch(&batch, &BatchControl::default(), &|event| {
            if let BatchEvent::Finished(file) = event {
                *result.lock().expect("result lock") = Some(file);
            }
        });
        let result = result
            .into_inner()
            .expect("result lock")
            .expect("discovered APNG");
        assert_eq!(result.status, expected, "{result:?}");
        if let Some(output) = result.output_path {
            assert_eq!(output.extension(), source.extension());
            let copy = std::fs::read(output).expect("copy");
            let parsed = svelpix_codecs::lossless::png::Apng::parse(&copy).expect("APNG");
            assert_eq!((parsed.frames, parsed.plays), (2, 3));
        } else {
            assert_eq!(result.reason, Some(ReasonCode::SizeLimitNotMet));
        }
        assert_eq!(std::fs::read(&source).expect("original"), bytes);
    }
}

/// Replacement is not limited to JPEG: a PNG is replaced in place with a
/// verified backup.
#[test]
fn in_place_replaces_a_png_with_a_backup() {
    let dir = tempfile::tempdir().expect("tmp");
    let photo = dir.path().join("photos").join("a.png");
    std::fs::create_dir_all(photo.parent().expect("p")).expect("mkdir");
    let original = uncompressed_png(80, 60);
    std::fs::write(&photo, &original).expect("w");
    let cfg = dir.path().join("cfg");
    let journal = svelpix_runtime::Journal::open(&cfg.join("journal.sqlite3")).expect("journal");
    let mut req = request(vec![dir.path().join("photos")], Path::new("unused"), false);
    req.output_dir = None;
    req.in_place = Some(Arc::new(svelpix_runtime::InPlace {
        journal,
        backup_dir: Some(cfg.join("backups")),
    }));
    let results = Mutex::new(Vec::new());
    let summary = run_batch(&req, &BatchControl::default(), &|e| {
        if let BatchEvent::Finished(r) = e {
            results.lock().expect("lock").push(*r);
        }
    });
    let results = results.into_inner().expect("results");
    assert_eq!(summary.optimized, 1, "{results:#?}");
    let result = &results[0];
    assert!(result.replaced_original);
    let replaced = std::fs::read(&photo).expect("replaced");
    assert!(replaced.len() < original.len());
    assert!(replaced.starts_with(b"\x89PNG"));
    let backup = result.backup_path.as_ref().expect("backup");
    assert_eq!(std::fs::read(backup).expect("backup"), original);
}

/// A signed PNG is replaced only with the separate opt-in for originals; the
/// one for copies is not enough.
#[test]
fn in_place_omits_a_png_credential_only_when_asked() {
    let dir = tempfile::tempdir().expect("tmp");
    let photos = dir.path().join("photos");
    std::fs::create_dir_all(&photos).expect("mkdir");
    let photo = photos.join("a.png");
    // A made-up `caBX` chunk after IHDR, as a signing tool places it.
    let mut original = uncompressed_png(80, 60);
    let mut chunk = b"\0\0\0\x08caBXmade-up!".to_vec();
    let crc = !chunk[4..].iter().fold(!0u32, |crc, &byte| {
        (0..8).fold(crc ^ u32::from(byte), |crc, _| {
            (crc >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1))
        })
    });
    chunk.extend(crc.to_be_bytes());
    original.splice(33..33, chunk);
    std::fs::write(&photo, &original).expect("w");
    let cfg = dir.path().join("cfg");
    let journal = svelpix_runtime::Journal::open(&cfg.join("journal.sqlite3")).expect("journal");
    let mut req = request(vec![photos], Path::new("unused"), false);
    req.output_dir = None;
    req.policy.unsigned_copies = true;
    req.in_place = Some(Arc::new(svelpix_runtime::InPlace {
        journal,
        backup_dir: Some(cfg.join("backups")),
    }));
    let run = |req: &BatchRequest| {
        let results = Mutex::new(Vec::new());
        run_batch(req, &BatchControl::default(), &|e| {
            if let BatchEvent::Finished(r) = e {
                results.lock().expect("lock").push(*r);
            }
        });
        results.into_inner().expect("results").remove(0)
    };

    let kept = run(&req);
    assert_eq!(
        kept.reason,
        Some(ReasonCode::ContentCredentials),
        "{kept:?}"
    );
    assert_eq!(std::fs::read(&photo).expect("original"), original);

    req.unsigned_in_place = true;
    let replaced = run(&req);
    assert!(replaced.replaced_original, "{replaced:?}");
    let written = std::fs::read(&photo).expect("replaced");
    assert!(!written.windows(4).any(|kind| kind == b"caBX"));
    let backup = replaced.backup_path.as_ref().expect("backup");
    assert_eq!(std::fs::read(backup).expect("backup"), original);
}

/// Resizing is not limited to JPEG: a PNG copy keeps its format and name.
#[test]
fn export_resizes_a_png_into_a_png() {
    let dir = tempfile::tempdir().expect("tmp");
    let source = dir.path().join("big.png");
    std::fs::write(&source, uncompressed_png(200, 100)).expect("w");
    let out = dir.path().join("out");
    let mut req = request(vec![source.clone()], &out, false);
    let mut options = ExportPreset::Custom.options();
    options.max_width = 50;
    req.operation = Operation::Export(options);
    let results = Mutex::new(Vec::new());
    run_batch(&req, &BatchControl::default(), &|e| {
        if let BatchEvent::Finished(r) = e {
            results.lock().expect("lock").push(*r);
        }
    });
    let results = results.into_inner().expect("results");
    let result = &results[0];
    assert_eq!(result.status, FileStatus::Exported, "{result:?}");
    assert_eq!(result.export_size, Some((50, 25)));
    assert_eq!(result.progressive, None);
    let written = std::fs::read(result.output_path.as_ref().expect("path")).expect("out");
    let decoder = png::Decoder::new(std::io::Cursor::new(written));
    let reader = decoder.read_info().expect("png");
    assert_eq!((reader.info().width, reader.info().height), (50, 25));
}

#[test]
fn cancelled_batch_writes_nothing() {
    let dir = tempfile::tempdir().expect("tmp");
    std::fs::write(dir.path().join("a.jpg"), jpeg(100)).expect("w");
    let out = dir.path().join("out");
    let control = BatchControl::default();
    control
        .cancel
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let summary = run_batch(
        &request(vec![dir.path().to_path_buf()], &out, false),
        &control,
        &|_| {},
    );
    assert_eq!(summary.optimized, 0);
    assert_eq!(std::fs::read_dir(&out).map(|d| d.count()).unwrap_or(0), 0);
}

#[test]
fn outputs_recorded_in_history_are_not_recompressed() {
    let dir = tempfile::tempdir().expect("tmp");
    let src = dir.path().join("in");
    std::fs::create_dir_all(&src).expect("mkdir");
    std::fs::write(src.join("a.jpg"), jpeg(100)).expect("w");
    let out = dir.path().join("out");
    let collect = |req: &BatchRequest| {
        let events = Mutex::new(Vec::new());
        run_batch(req, &BatchControl::default(), &|e| {
            if let BatchEvent::Finished(r) = e {
                events.lock().expect("lock").push(*r);
            }
        });
        events.into_inner().expect("lock")
    };
    let first = collect(&request(vec![src.clone()], &out, false));
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].status, FileStatus::Optimized);
    let written = std::fs::read(first[0].output_path.as_ref().expect("path")).expect("read");
    let out_hash = first[0].output_hash.clone().expect("output hash");
    assert_eq!(out_hash, blake3::hash(&written).to_hex().to_string());
    assert!(first[0].source_hash.is_some());

    let mut history = History::open(&dir.path().join("history.sqlite3")).expect("history");
    let ctx = RunContext {
        interface: "cli",
        profile: svelpix_core::Profile::Balanced,
        privacy_mode: false,
    };
    history.record(&ctx, &first, 1).expect("record");

    // Feed the output folder back in as a source.
    let mut again = request(vec![out.clone()], &dir.path().join("out2"), false);
    again.known_outputs = Arc::new(history.known_outputs().expect("known"));
    again.policy.profile = Profile::MaximumCompression;
    let second = collect(&again);
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].status, FileStatus::Skipped);
    assert_eq!(second[0].reason, Some(ReasonCode::AlreadyOptimized));
    assert_eq!(second[0].source_hash.as_deref(), Some(out_hash.as_str()));
    assert!(!dir.path().join("out2").join("out").join("a.jpg").exists());
}

#[test]
fn named_copies_are_reoptimized_when_picked_or_without_their_source() {
    let dir = tempfile::tempdir().expect("tmp");
    let album = dir.path().join("Album");
    std::fs::create_dir_all(&album).expect("mkdir");
    let source = album.join("photo.jpg");
    std::fs::write(&source, jpeg(100)).expect("photo");
    let request = |root: &Path, profile, reoptimize_copies| {
        let mut req = request(vec![root.to_path_buf()], dir.path(), false);
        req.output_dir = None;
        req.copy_suffix = Some("-svelpix".into());
        req.policy.profile = profile;
        req.policy.reoptimize_copies = reoptimize_copies;
        req
    };
    let strongest = Profile::MaximumCompression;
    let first = run(&request(&source, Profile::Balanced, false));
    assert_eq!(first[0].status, FileStatus::Optimized, "{first:?}");
    let copy = album.join("photo-svelpix.jpg");
    let made = std::fs::read(&copy).expect("copy");

    // Off: never fed back, even when picked.
    assert!(run(&request(&copy, strongest, false)).is_empty());
    // On: a folder leaves the copy out while its source is there.
    let folder = run(&request(&album, strongest, true));
    assert_eq!(folder.len(), 1, "{folder:?}");
    // Compared resolved: the temp folder can be a short name or a link.
    assert_eq!(
        folder[0].source_path.canonicalize().expect("source"),
        source.canonicalize().expect("photo")
    );
    // The picked copy is compressed from the same photo: the same bytes.
    std::fs::remove_file(folder[0].output_path.as_ref().expect("written")).expect("remove");
    // Picked, it reports why nothing can be gained, or gets smaller.
    let same = run(&request(&copy, Profile::Balanced, true));
    assert_eq!(same[0].reason, Some(ReasonCode::AlreadyOptimized));
    // Also when picked through a path that is not in its resolved form.
    let indirect = album.join("..").join("Album").join("photo-svelpix.jpg");
    let same = run(&request(&indirect, Profile::Balanced, true));
    assert_eq!(same.len(), 1, "{same:?}");
    let picked = run(&request(&copy, strongest, true));
    assert_eq!(picked[0].status, FileStatus::Optimized, "{picked:?}");
    assert_eq!(std::fs::read(&copy).expect("copy"), made);
    let named = |results: &[svelpix_runtime::FileResult]| {
        let path = results[0].output_path.as_ref().expect("output");
        path.file_name()
            .expect("name")
            .to_string_lossy()
            .into_owned()
    };
    assert_eq!(named(&picked), "photo-svelpix001.jpg");
    // The same bytes are reused, whatever their number.
    std::fs::rename(
        album.join("photo-svelpix001.jpg"),
        album.join("photo-svelpix4.jpg"),
    )
    .expect("rename");
    let same = run(&request(&copy, strongest, true));
    assert_eq!(same[0].reason, Some(ReasonCode::IdenticalOutputExists));
    assert_eq!(named(&same), "photo-svelpix4.jpg");
    // The next number follows the highest one; gaps stay, and other files
    // do not count.
    for other in [
        "photo-svelpix100.jpg",
        "photo-svelpix300.png",
        "b-svelpix500.jpg",
    ] {
        std::fs::write(album.join(other), b"other").expect("other");
    }
    let next = run(&request(&copy, Profile::HighCompression, true));
    assert_eq!(next[0].status, FileStatus::Optimized, "{next:?}");
    assert_eq!(named(&next), "photo-svelpix101.jpg");
    // A wider number already in the folder sets the width.
    std::fs::rename(
        album.join("photo-svelpix101.jpg"),
        album.join("photo-svelpix0101.jpg"),
    )
    .expect("rename");
    std::fs::remove_file(album.join("photo-svelpix4.jpg")).expect("remove");
    let wide = run(&request(&copy, strongest, true));
    assert_eq!(named(&wide), "photo-svelpix0102.jpg");

    // Without the source the copy is all there is. A rerun adds nothing.
    let alone = dir.path().join("Copies");
    std::fs::create_dir_all(&alone).expect("mkdir");
    std::fs::write(alone.join("Photo-Svelpix.jpg"), &made).expect("copy");
    assert!(run(&request(&alone, strongest, false)).is_empty());
    let found = run(&request(&alone, strongest, true));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].status, FileStatus::Optimized, "{found:?}");
    let again = run(&request(&alone, strongest, true));
    assert_eq!(again.len(), 1, "{again:?}");
    assert_eq!(again[0].reason, Some(ReasonCode::IdenticalOutputExists));
}

#[test]
fn history_only_copies_need_a_stronger_profile_or_a_real_resize() {
    let dir = tempfile::tempdir().expect("tmp");
    let source = dir.path().join("photo.jpg");
    let photo = jpeg(100);
    std::fs::write(&source, &photo).expect("photo");
    let hash = blake3::hash(&photo).to_hex().to_string();
    let profiles = |id: &str| Arc::new([(hash.clone(), id.to_owned())].into());
    let mut req = request(vec![source], &dir.path().join("out"), true);
    req.known_outputs = profiles("maximum_quality");
    req.policy.reoptimize_copies = true;
    for profile in [Profile::Lossless, Profile::MaximumQuality] {
        req.policy.profile = profile;
        assert_eq!(run(&req)[0].reason, Some(ReasonCode::AlreadyOptimized));
    }

    req.policy.profile = Profile::MaximumCompression;
    let stronger = run(&req);
    assert_eq!(
        stronger[0].status,
        FileStatus::WouldOptimize,
        "{stronger:?}"
    );
    req.known_outputs = profiles("custom");
    assert_eq!(run(&req)[0].reason, Some(ReasonCode::AlreadyOptimized));

    req.operation = Operation::Export(ExportOptions {
        optimize_fallback: true,
        ..ExportOptions::with_rules(
            ResizeRules {
                long_edge: 400,
                ..Default::default()
            },
            70.0,
        )
    });
    assert_eq!(run(&req)[0].reason, Some(ReasonCode::AlreadyOptimized));
    req.operation = Operation::Export(ExportOptions {
        optimize_fallback: true,
        ..ExportOptions::with_rules(
            ResizeRules {
                long_edge: 160,
                ..Default::default()
            },
            70.0,
        )
    });
    let resized = run(&req);
    assert_eq!(resized[0].status, FileStatus::WouldExport, "{resized:?}");
    assert_eq!(resized[0].export_size, Some((160, 120)));
}

#[test]
fn file_over_the_memory_budget_is_skipped_not_decoded() {
    let dir = tempfile::tempdir().expect("tmp");
    std::fs::write(dir.path().join("a.jpg"), jpeg(100)).expect("w");
    let mut req = request(
        vec![dir.path().join("a.jpg")],
        &dir.path().join("out"),
        true,
    );
    req.policy.limits.memory_budget_bytes = 1024 * 1024;
    let events = Mutex::new(Vec::new());
    run_batch(&req, &BatchControl::default(), &|e| {
        if let BatchEvent::Finished(r) = e {
            events.lock().expect("lock").push(*r);
        }
    });
    let results = events.into_inner().expect("lock");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].status, FileStatus::Skipped);
    assert_eq!(results[0].reason, Some(ReasonCode::ResourceLimit));
    assert!(
        results[0]
            .detail
            .as_deref()
            .unwrap_or("")
            .contains("working memory"),
        "{:?}",
        results[0].detail
    );
}

/// Review finding: an in-place run over a folder that contains the journal
/// folder never touches the backups, even with backups off for this run.
#[test]
fn in_place_run_never_optimizes_the_journal_folder() {
    let dir = tempfile::tempdir().expect("tmp");
    let photo = dir.path().join("photos").join("a.jpg");
    std::fs::create_dir_all(photo.parent().expect("p")).expect("mkdir");
    let big = jpeg(100);
    std::fs::write(&photo, &big).expect("w");
    let cfg = dir.path().join("cfg");
    let old_backup = cfg.join("backups").join("1-abc").join("old.jpg");
    std::fs::create_dir_all(old_backup.parent().expect("p")).expect("mkdir");
    std::fs::write(&old_backup, &big).expect("w");
    let custom = dir
        .path()
        .join(svelpix_runtime::settings::backup_folder_name())
        .join("1-abc")
        .join("b.jpg");
    std::fs::create_dir_all(custom.parent().expect("p")).expect("mkdir");
    std::fs::write(&custom, &big).expect("w");
    let journal = svelpix_runtime::Journal::open(&cfg.join("journal.sqlite3")).expect("journal");
    let mut req = request(vec![dir.path().to_path_buf()], Path::new("unused"), false);
    req.output_dir = None;
    req.in_place = Some(Arc::new(svelpix_runtime::InPlace {
        journal,
        backup_dir: None,
    }));
    let summary = run_batch(&req, &BatchControl::default(), &|_| {});
    assert_eq!(summary.discovered, 1);
    assert_eq!(summary.optimized, 1);
    assert!(std::fs::read(&photo).expect("r").len() < big.len());
    assert_eq!(std::fs::read(&custom).expect("custom backup"), big);
    assert_eq!(
        std::fs::read(&old_backup).expect("r"),
        big,
        "backup untouched"
    );
}

#[test]
fn same_folder_copies_sit_next_to_sources_and_are_not_reprocessed() {
    let dir = tempfile::tempdir().expect("tmp");
    let src = dir.path().join("Album");
    std::fs::create_dir_all(src.join("sub")).expect("mkdir");
    let big = jpeg(100);
    std::fs::write(src.join("a.jpg"), &big).expect("w");
    std::fs::write(src.join("sub/b.JPG"), &big).expect("w");
    let run = || {
        let mut req = request(vec![src.clone()], dir.path(), false);
        req.output_dir = None;
        req.copy_suffix = Some("-svelpix".into());
        let events = Mutex::new(Vec::new());
        let summary = run_batch(&req, &BatchControl::default(), &|e| {
            if let BatchEvent::Finished(r) = e {
                events.lock().expect("lock").push(*r);
            }
        });
        (summary, events.into_inner().expect("lock"))
    };

    let (summary, results) = run();
    assert_eq!(summary.optimized, 2, "{results:#?}");
    assert!(src.join("a-svelpix.jpg").is_file());
    assert!(src.join("sub/b-svelpix.JPG").is_file());
    assert_eq!(std::fs::read(src.join("a.jpg")).expect("r"), big);
    assert_eq!(std::fs::read(src.join("sub/b.JPG")).expect("r"), big);

    // A second run never treats the copies as new sources. Copies with the
    // same bytes are reused, not duplicated.
    let first = std::fs::read(src.join("a-svelpix.jpg")).expect("r");
    let (again, results) = run();
    assert_eq!(again.discovered, 2, "{results:#?}");
    assert_eq!(again.optimized, 0, "{results:#?}");
    for r in &results {
        assert_eq!(r.status, FileStatus::Skipped, "{r:#?}");
        assert_eq!(r.reason, Some(ReasonCode::IdenticalOutputExists));
        assert!(r.output_path.as_ref().is_some_and(|p| p.is_file()));
    }
    assert!(!src.join("a-svelpix (1).jpg").exists());
    assert!(!src.join("a-svelpix-svelpix.jpg").exists());
    assert_eq!(std::fs::read(src.join("a-svelpix.jpg")).expect("r"), first);

    // A different file under the copy's name is never overwritten.
    std::fs::write(src.join("a-svelpix.jpg"), b"edited").expect("w");
    let (third, results) = run();
    assert_eq!(third.optimized, 1, "{results:#?}");
    assert!(src.join("a-svelpix (1).jpg").is_file());
    assert_eq!(
        std::fs::read(src.join("a-svelpix.jpg")).expect("r"),
        b"edited"
    );
}

#[test]
fn exports_resized_copies_and_honours_exclusions() {
    let dir = tempfile::tempdir().expect("tmp");
    let src = dir.path().join("in");
    std::fs::create_dir_all(src.join("skip")).expect("mkdir");
    let photo = jpeg(95);
    std::fs::write(src.join("a.jpg"), &photo).expect("w");
    std::fs::write(src.join("skip/b.jpg"), &photo).expect("w");
    std::fs::write(src.join("c.tmp.jpg"), &photo).expect("w");
    let out = dir.path().join("out");
    let mut req = request(vec![src.clone()], &out, false);
    req.operation = Operation::Export(ExportOptions {
        preset: ExportPreset::Custom,
        max_width: 160,
        max_height: 160,
        min_score: 70.0,
        ..Default::default()
    });
    req.filter = DiscoveryFilter {
        exclude: vec!["*.tmp.jpg".into(), "in/skip/**".into()],
        ..Default::default()
    };
    let results = Mutex::new(Vec::new());
    let summary = run_batch(&req, &BatchControl::default(), &|e| {
        if let BatchEvent::Finished(r) = e {
            results.lock().expect("lock").push(*r);
        }
    });
    let results = results.into_inner().expect("lock");
    assert_eq!(results.len(), 1, "{results:#?}");
    let r = &results[0];
    assert_eq!(r.status, FileStatus::Exported, "{r:#?}");
    assert_eq!(r.export_size, Some((160, 120)));
    assert_eq!(summary.exported, 1);
    assert_eq!((summary.optimized, summary.saved_bytes), (0, 0));
    let written = std::fs::read(out.join("in/a.jpg")).expect("exported file");
    let d = svelpix_codecs::decode_jpeg(&written).expect("decode");
    assert_eq!((d.width, d.height), (160, 120));
    // Sources untouched.
    assert_eq!(std::fs::read(src.join("a.jpg")).expect("r"), photo);

    // A dry run writes nothing but reports the export.
    let mut dry = request(vec![src.join("a.jpg")], &out, true);
    dry.operation = req.operation;
    let summary = run_batch(&dry, &BatchControl::default(), &|_| {});
    assert_eq!(summary.exported, 1, "dry run reports would_export");
}

#[test]
fn resize_rules_crop_into_same_folder_copies_and_skip_unchanged_photos() {
    use svelpix_core::{AspectRatio, ResizeRules};
    let dir = tempfile::tempdir().expect("tmp");
    let src = dir.path().join("Album");
    std::fs::create_dir_all(&src).expect("mkdir");
    // 320x240 is cropped to a square; the long-edge rule leaves it at 240.
    let photo = jpeg(100);
    std::fs::write(src.join("a.jpg"), &photo).expect("w");
    let mut req = request(vec![src.clone()], dir.path(), false);
    req.output_dir = None;
    req.copy_suffix = Some("-svelpix".into());
    req.operation = Operation::Export(ExportOptions {
        optimize_fallback: true,
        ..ExportOptions::with_rules(
            ResizeRules {
                aspect: Some(AspectRatio::new(1, 1)),
                long_edge: 4000,
                ..Default::default()
            },
            70.0,
        )
    });
    let collect = |req: &BatchRequest| {
        let results = Mutex::new(Vec::new());
        run_batch(req, &BatchControl::default(), &|e| {
            if let BatchEvent::Finished(r) = e {
                results.lock().expect("lock").push(*r);
            }
        });
        results.into_inner().expect("lock")
    };
    let results = collect(&req);
    assert_eq!(results.len(), 1, "{results:#?}");
    assert_eq!(results[0].status, FileStatus::Exported, "{results:#?}");
    assert_eq!(results[0].export_size, Some((240, 240)));
    let copy = std::fs::read(src.join("a-svelpix.jpg")).expect("same-folder copy");
    let d = svelpix_codecs::decode_jpeg(&copy).expect("decode");
    assert_eq!((d.width, d.height), (240, 240));
    assert_eq!(std::fs::read(src.join("a.jpg")).expect("r"), photo);

    // Rules that would not change the photo optimize it instead.
    let other = dir.path().join("Other");
    std::fs::create_dir_all(&other).expect("mkdir");
    std::fs::write(other.join("b.jpg"), &photo).expect("w");
    let mut keep = request(vec![other.clone()], dir.path(), false);
    keep.output_dir = None;
    keep.copy_suffix = Some("-svelpix".into());
    keep.operation = Operation::Export(ExportOptions {
        optimize_fallback: true,
        ..ExportOptions::with_rules(
            ResizeRules {
                long_edge: 4000,
                ..Default::default()
            },
            70.0,
        )
    });
    let results = collect(&keep);
    assert_eq!(results[0].status, FileStatus::Optimized, "{results:#?}");
    assert_eq!(results[0].export_size, None);

    // A photo that cannot be resized safely (here an HDR gain map) is still
    // optimized, with the reason it kept its size.
    use svelpix_container::gainmap::fixture;
    let hdr = dir.path().join("Hdr");
    std::fs::create_dir_all(&hdr).expect("mkdir");
    let ultra = fixture::ultra_hdr(&photo, &fixture::gain_map(&jpeg(85), fixture::PARAMS), 0);
    std::fs::write(hdr.join("c.jpg"), &ultra).expect("w");
    let mut fallback = request(vec![hdr.clone()], dir.path(), false);
    fallback.output_dir = None;
    fallback.copy_suffix = Some("-svelpix".into());
    fallback.operation = req.operation;
    let results = collect(&fallback);
    assert_eq!(results[0].status, FileStatus::Optimized, "{results:#?}");
    assert!(results[0].hdr_detected);
    assert_eq!(results[0].export_size, None);
    assert_eq!(
        results[0].not_resized,
        Some(ReasonCode::UnsupportedOperation)
    );
    assert!(
        results[0]
            .detail
            .as_deref()
            .is_some_and(|d| d.starts_with("not resized: ")),
        "{results:#?}"
    );
    // Without the fallback the same photo is skipped, as before.
    if let Operation::Export(options) = &mut fallback.operation {
        options.optimize_fallback = false;
    }
    std::fs::remove_file(hdr.join("c-svelpix.jpg")).expect("rm copy");
    let results = collect(&fallback);
    assert_eq!(results[0].status, FileStatus::Skipped, "{results:#?}");
    assert_eq!(std::fs::read(hdr.join("c.jpg")).expect("r"), ultra);

    // In place, an export is refused rather than written over the original.
    let mut in_place = request(vec![other.join("b.jpg")], dir.path(), false);
    in_place.output_dir = None;
    in_place.operation = req.operation;
    in_place.in_place = Some(Arc::new(svelpix_runtime::InPlace {
        journal: svelpix_runtime::replace::Journal::open_in_memory().expect("journal"),
        backup_dir: None,
    }));
    let results = collect(&in_place);
    assert_eq!(results[0].status, FileStatus::Failed, "{results:#?}");
    assert_eq!(results[0].reason, Some(ReasonCode::UnsupportedOperation));
    assert_eq!(std::fs::read(other.join("b.jpg")).expect("r"), photo);
}

fn run(req: &BatchRequest) -> Vec<svelpix_runtime::FileResult> {
    let results = Mutex::new(Vec::new());
    run_batch(req, &BatchControl::default(), &|e| {
        if let BatchEvent::Finished(r) = e {
            results.lock().expect("lock").push(*r);
        }
    });
    let mut results = results.into_inner().expect("lock");
    results.sort_by(|a, b| a.source_path.cmp(&b.source_path));
    results
}

#[test]
fn a_size_limit_lowers_quality_only_where_optimizing_is_not_enough() {
    let dir = tempfile::tempdir().expect("tmp");
    let src = dir.path().join("in");
    let out = dir.path().join("out");
    std::fs::create_dir_all(&src).expect("mkdir");
    let big = jpeg(98);
    let small = jpeg(50);
    std::fs::write(src.join("big.jpg"), &big).expect("w");
    std::fs::write(src.join("small.jpg"), &small).expect("w");
    let with_limit = |limit: u64| {
        let mut req = request(vec![src.clone()], &out, false);
        req.operation = Operation::Export(ExportOptions {
            optimize_fallback: true,
            max_bytes: Some(limit),
            ..ExportOptions::with_rules(Default::default(), 90.0)
        });
        req
    };

    // Far more than optimizing gives: nothing is encoded for the limit.
    let results = run(&with_limit(10 << 20));
    assert_eq!(results[0].status, FileStatus::Optimized, "{results:#?}");
    let optimized = results[0].output_bytes.expect("size");

    // Less than optimizing gives: the same file is encoded to fit.
    std::fs::remove_dir_all(&out).expect("rm");
    let limit = optimized * 3 / 4;
    assert!((small.len() as u64) < limit, "fixture");
    let results = run(&with_limit(limit));
    assert_eq!(results[0].status, FileStatus::Optimized, "{results:#?}");
    assert_eq!(results[0].method, Some("reencode"));
    let limited = |r: &svelpix_runtime::FileResult| {
        r.validation
            .as_ref()
            .is_some_and(|v| v.checks.iter().any(|c| c.id == "size_limit"))
    };
    assert!(limited(&results[0]), "{results:#?}");
    assert_eq!(
        results[0].saved_bytes,
        results[0].original_bytes - results[0].output_bytes.expect("size")
    );
    let copy = std::fs::read(out.join("in/big.jpg"))
        .or_else(|_| std::fs::read(out.join("big.jpg")))
        .expect("copy");
    assert!(copy.len() as u64 <= limit, "{} > {limit}", copy.len());
    let decoded = svelpix_codecs::decode_jpeg(&copy).expect("decode");
    assert_eq!((decoded.width, decoded.height), (320, 240));
    // The file that was small enough keeps its usual result.
    assert!(!limited(&results[1]), "{results:#?}");
    assert_ne!(results[1].reason, Some(ReasonCode::SizeLimitNotMet));

    // Impossible: no copy, and a reason.
    std::fs::remove_dir_all(&out).expect("rm");
    let results = run(&with_limit(300));
    for r in &results {
        assert_eq!(r.status, FileStatus::Skipped, "{results:#?}");
        assert_eq!(r.reason, Some(ReasonCode::SizeLimitNotMet));
        assert!(r.output_path.is_none());
    }
    assert_eq!(std::fs::read(src.join("big.jpg")).expect("r"), big);

    // An HDR photo cannot be encoded again: the limit is never ignored.
    use svelpix_container::gainmap::fixture;
    let hdr = dir.path().join("hdr.jpg");
    let ultra = fixture::ultra_hdr(&big, &fixture::gain_map(&jpeg(85), fixture::PARAMS), 0);
    std::fs::write(&hdr, &ultra).expect("w");
    let mut req = with_limit(limit);
    req.roots = vec![hdr.clone()];
    let results = run(&req);
    assert_eq!(results[0].status, FileStatus::Skipped, "{results:#?}");
    assert!(!out.join("hdr.jpg").exists());
    assert_eq!(std::fs::read(&hdr).expect("r"), ultra);
}

#[test]
fn a_known_output_over_the_limit_is_not_skipped_as_done() {
    let dir = tempfile::tempdir().expect("tmp");
    let photo = jpeg(98);
    let path = dir.path().join("a.jpg");
    std::fs::write(&path, &photo).expect("w");
    let mut req = request(vec![path], &dir.path().join("out"), false);
    req.known_outputs =
        Arc::new([(blake3::hash(&photo).to_hex().to_string(), "balanced".into())].into());
    req.operation = Operation::Export(ExportOptions {
        optimize_fallback: true,
        max_bytes: Some(photo.len() as u64),
        ..ExportOptions::with_rules(Default::default(), 90.0)
    });
    let results = run(&req);
    assert_eq!(results[0].reason, Some(ReasonCode::AlreadyOptimized));
    if let Operation::Export(options) = &mut req.operation {
        options.max_bytes = Some(photo.len() as u64 / 3);
    }
    let results = run(&req);
    assert_eq!(results[0].status, FileStatus::Optimized, "{results:#?}");
}

#[test]
fn name_patterns_name_copies_and_keep_folders_and_existing_files() {
    let dir = tempfile::tempdir().expect("tmp");
    let src = dir.path().join("in");
    let out = dir.path().join("out");
    std::fs::create_dir_all(src.join("nested")).expect("mkdir");
    let photo = jpeg(98);
    std::fs::write(src.join("a.JPG"), &photo).expect("w");
    std::fs::write(src.join("nested/b.jpg"), &photo).expect("w");
    let mut req = request(vec![src.clone()], &out, false);
    req.name_pattern = Some("{name}-{profile}-{width}x{height}".into());
    let results = run(&req);
    let paths: Vec<_> = results
        .iter()
        .map(|r| r.output_path.clone().expect("written"))
        .collect();
    assert!(paths[0].ends_with("a-balanced-320x240.JPG"), "{paths:?}");
    assert!(
        paths[1].ends_with("nested/b-balanced-320x240.jpg"),
        "{paths:?}"
    );

    // Next to the source, the pattern replaces the suffix. The bare name is
    // taken by the original, which stays as it is.
    req.roots = vec![src.join("nested")];
    req.output_dir = None;
    req.copy_suffix = Some("-x".into());
    req.name_pattern = Some("{name}".into());
    let results = run(&req);
    let written = results[0].output_path.clone().expect("written");
    assert!(written.ends_with("nested/b (1).jpg"), "{written:?}");
    assert_eq!(std::fs::read(src.join("nested/b.jpg")).expect("r"), photo);

    // An unusable pattern writes nothing.
    std::fs::remove_file(&written).expect("rm");
    req.name_pattern = Some("../{name}".into());
    let results = run(&req);
    assert_eq!(results[0].status, FileStatus::Failed);
    assert_eq!(results[0].reason, Some(ReasonCode::PathNotAllowed));
}

/// A copy made with Balanced, and the request that compresses it further.
fn copy_and_request(dir: &Path) -> (std::path::PathBuf, std::path::PathBuf, BatchRequest) {
    let album = dir.join("Album");
    std::fs::create_dir_all(&album).expect("mkdir");
    let source = album.join("photo.jpg");
    std::fs::write(&source, jpeg(100)).expect("photo");
    let mut req = request(vec![source.clone()], dir, false);
    req.output_dir = None;
    req.copy_suffix = Some("-svelpix".into());
    let first = run(&req);
    assert_eq!(first[0].status, FileStatus::Optimized, "{first:?}");
    let copy = first[0].output_path.clone().expect("copy");
    req.roots = vec![copy.clone()];
    req.policy.reoptimize_copies = true;
    req.policy.profile = Profile::MaximumCompression;
    (source, copy, req)
}

#[test]
fn a_copy_is_compressed_from_the_original_beside_it() {
    let dir = tempfile::tempdir().expect("tmp");
    let (source, copy, mut req) = copy_and_request(dir.path());
    let photo = std::fs::read(&source).expect("photo");
    let made = std::fs::read(&copy).expect("copy");
    // What the original gives with this profile.
    let mut direct = req.clone();
    direct.roots = vec![source.clone()];
    direct.dry_run = true;
    let expected = run(&direct)[0].output_hash.clone().expect("hash");

    let found = run(&req);
    assert_eq!(found[0].status, FileStatus::Optimized, "{found:?}");
    assert_eq!(found[0].output_hash, Some(expected.clone()));
    let used = found[0].compressed_from.as_ref().expect("original");
    assert!(used.ends_with("Album/photo.jpg"), "{used:?}");
    // The result still describes the copy.
    assert_eq!(found[0].source_path, copy);
    assert_eq!(found[0].original_bytes, made.len() as u64);
    let output = found[0].output_path.clone().expect("output");
    assert!(output.ends_with("photo-svelpix001.jpg"), "{output:?}");
    let written = std::fs::metadata(&output).expect("output").len();
    assert_eq!(found[0].saved_bytes, made.len() as u64 - written);
    let same = run(&req);
    assert_eq!(same[0].reason, Some(ReasonCode::IdenticalOutputExists));
    assert_eq!(std::fs::read(&source).expect("photo"), photo);
    assert_eq!(std::fs::read(&copy).expect("copy"), made);
    std::fs::remove_file(&output).expect("rm");

    // A resize starts from it too.
    req.dry_run = true;
    let optimize = req.operation;
    req.operation = Operation::Export(ExportOptions {
        optimize_fallback: true,
        ..ExportOptions::with_rules(
            ResizeRules {
                long_edge: 160,
                ..Default::default()
            },
            70.0,
        )
    });
    let resized = run(&req);
    assert_eq!(resized[0].export_size, Some((160, 120)), "{resized:?}");
    assert!(resized[0].compressed_from.is_some());
    req.operation = optimize;

    // The new copy must save space over the copy, not over the original.
    req.policy.min_savings.percent = 100.0 * (1.0 - written as f64 / made.len() as f64) + 1.0;
    let small = run(&req);
    assert_eq!(small[0].reason, Some(ReasonCode::InsufficientSavings));
    req.policy.min_savings = Default::default();

    // Outside the permitted folders it is not read.
    let elsewhere = dir.path().join("Elsewhere");
    std::fs::create_dir_all(&elsewhere).expect("mkdir");
    req.original_roots = Some(vec![elsewhere.canonicalize().expect("path")]);
    let refused = run(&req);
    assert_eq!(refused[0].status, FileStatus::WouldOptimize);
    assert_eq!(refused[0].compressed_from, None);
    req.original_roots = None;

    // Another photo with that name is not the original.
    let other = {
        let mut image = svelpix_codecs::decode_jpeg(&photo).expect("decode");
        image.pixels.reverse();
        encode_jpeg(
            &image,
            &JpegEncodeParams {
                quality: 100,
                sampling: ChromaSampling { h: 2, v: 2 },
                tables: QuantTables::AnnexK,
                progressive: false,
            },
        )
        .expect("encode")
    };
    std::fs::write(&source, &other).expect("other");
    let from_copy = run(&req);
    assert_eq!(from_copy[0].status, FileStatus::WouldOptimize);
    assert_eq!(from_copy[0].compressed_from, None);
    assert_ne!(from_copy[0].output_hash, Some(expected));
}

#[test]
fn the_history_leads_to_an_original_in_another_folder() {
    let dir = tempfile::tempdir().expect("tmp");
    let (source, copy, mut req) = copy_and_request(dir.path());
    let hash = |path: &Path| {
        blake3::hash(&std::fs::read(path).expect("read"))
            .to_hex()
            .to_string()
    };
    let moved = dir.path().join("Copies");
    std::fs::create_dir_all(&moved).expect("mkdir");
    let alone = moved.join("renamed.jpg");
    std::fs::rename(&copy, &alone).expect("move");
    req.roots = vec![alone.clone()];
    req.dry_run = true;
    assert_eq!(run(&req)[0].compressed_from, None);

    // Recorded by a normal run, and read back from the history.
    let mut history = History::open(&dir.path().join("history.sqlite3")).expect("history");
    let mut first = req.clone();
    first.roots = vec![source.clone()];
    first.policy = OptimizationPolicy::default();
    first.dry_run = false;
    let made = run(&first);
    assert_eq!(made[0].output_hash, Some(hash(&alone)));
    let ctx = RunContext {
        interface: "cli",
        profile: Profile::Balanced,
        privacy_mode: false,
    };
    history.record(&ctx, &made, 1).expect("record");
    req.load_known(&history).expect("known");
    let found = run(&req);
    assert_eq!(found[0].status, FileStatus::WouldOptimize, "{found:?}");
    let used = found[0].compressed_from.as_ref().expect("original");
    assert!(used.ends_with("Album/photo.jpg"), "{used:?}");

    // Changed since then: these are not the recorded bytes any more.
    std::fs::write(&source, jpeg(99)).expect("changed");
    let changed = run(&req);
    assert_eq!(changed[0].status, FileStatus::WouldOptimize);
    assert_eq!(changed[0].compressed_from, None);
}

#[test]
fn a_copy_of_a_copy_is_named_after_the_original() {
    let dir = tempfile::tempdir().expect("tmp");
    let source = dir.path().join("photo.jpg");
    std::fs::write(&source, jpeg(100)).expect("photo");
    let mut history = History::open_in_memory().expect("history");
    let mut req = request(vec![source.clone()], dir.path(), false);
    req.output_dir = None;
    req.copy_suffix = Some("-svelpix".into());
    req.name_pattern = Some("-{profile}".into());
    req.policy.reoptimize_copies = true;
    let mut make = |from: &Path, profile: Profile| {
        req.roots = vec![from.to_path_buf()];
        req.policy.profile = profile;
        req.load_known(&history).expect("known");
        let made = run(&req);
        let ctx = RunContext {
            interface: "cli",
            profile,
            privacy_mode: false,
        };
        history.record(&ctx, &made, 1).expect("record");
        made[0].output_path.clone().expect("output")
    };
    let first = make(&source, Profile::Balanced);
    assert!(first.ends_with("photo-balanced.jpg"), "{first:?}");
    let second = make(&first, Profile::HighCompression);
    assert!(second.ends_with("photo-high-compression.jpg"), "{second:?}");
    // Through both copies, also when the original is gone.
    std::fs::remove_file(&source).expect("remove");
    let third = make(&second, Profile::MaximumCompression);
    assert!(
        third.ends_with("photo-maximum-compression.jpg"),
        "{third:?}"
    );

    // A name the user gave the copy stays.
    let renamed = dir.path().join("beach.jpg");
    std::fs::rename(&first, &renamed).expect("rename");
    let named = make(&renamed, Profile::WebSharing);
    assert!(named.ends_with("beach-web-sharing.jpg"), "{named:?}");

    // The usual suffix needs no history.
    let usual = dir.path().join("other-svelpix.jpg");
    std::fs::rename(&renamed, &usual).expect("rename");
    let named = make(&usual, Profile::WebSharing);
    assert!(named.ends_with("other-web-sharing.jpg"), "{named:?}");
}

#[test]
fn a_batch_whose_workers_all_die_ends_instead_of_waiting_for_good() {
    let dir = tempfile::tempdir().expect("tmp");
    let src = dir.path().join("in");
    std::fs::create_dir_all(&src).expect("create source tree");
    // More than the queue between discovery and the workers holds.
    for i in 0..400 {
        std::fs::write(src.join(format!("{i}.jpg")), b"not a photo").expect("write fixture");
    }
    let mut req = request(vec![src], &dir.path().join("out"), false);
    req.workers = 1;
    let (ended, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let control = BatchControl::default();
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run_batch(&req, &control, &|event| {
                if matches!(event, BatchEvent::Started { .. }) {
                    std::panic::resume_unwind(Box::new("the worker dies"));
                }
            })
        }));
        let _ = ended.send(run.is_err());
    });
    let panicked = wait.recv_timeout(std::time::Duration::from_secs(60));
    assert_eq!(panicked, Ok(true), "the batch must end, by the panic");
}

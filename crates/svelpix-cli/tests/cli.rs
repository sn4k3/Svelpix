use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use svelpix_codecs::{ChromaSampling, JpegEncodeParams, QuantTables, encode_jpeg, synthetic};

const BIN: &str = env!("CARGO_BIN_EXE_svelpix");

fn write_jpeg(path: &Path, quality: u8) -> Vec<u8> {
    let bytes = encode_jpeg(
        &synthetic::photo_like(320, 240),
        &JpegEncodeParams {
            quality,
            sampling: ChromaSampling { h: 2, v: 2 },
            tables: QuantTables::AnnexK,
            progressive: false,
        },
    )
    .expect("encode");
    std::fs::write(path, &bytes).expect("write");
    bytes
}

/// The binary with an isolated settings/history folder, so tests never
/// touch the user's real configuration.
fn cmd(cfg: &Path) -> Command {
    let mut c = Command::new(BIN);
    c.env("SVELPIX_CONFIG_DIR", cfg);
    c
}

fn run(cfg: &Path, args: &[&str]) -> std::process::Output {
    cmd(cfg)
        .args(["--language", "en"])
        .args(args)
        .output()
        .expect("spawn")
}

#[test]
fn inspect_json_is_clean_and_versioned() {
    let dir = tempfile::tempdir().expect("tmp");
    let p = dir.path().join("a.jpg");
    write_jpeg(&p, 90);
    let out = run(
        &dir.path().join("cfg"),
        &["inspect", "--json", p.to_str().expect("utf8")],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("stdout is JSON only");
    assert_eq!(v["schema_version"], "1.0");
    assert_eq!(v["results"][0]["inspection"]["format"], "jpeg");
    assert_eq!(
        v["results"][0]["inspection"]["capability"]["optimize_same_format"],
        true
    );
}

#[test]
fn disable_format_is_repeatable_and_beats_unsupported() {
    let dir = tempfile::tempdir().expect("tmp");
    let png = dir.path().join("a.png");
    let heif = dir.path().join("b.heic");
    let jpeg = dir.path().join("c.jpg");
    std::fs::write(&png, b"\x89PNG\r\n\x1a\n").expect("PNG signature");
    std::fs::write(&heif, b"\0\0\0\0ftypheic").expect("HEIF signature");
    std::fs::write(&jpeg, b"\xff\xd8\xff").expect("JPEG signature");
    let out = run(
        &dir.path().join("cfg"),
        &[
            "optimize",
            "--dry-run",
            "--json",
            "--no-history",
            "--disable-format",
            "png",
            "--disable-format",
            "heif",
            "--disable-format",
            "jpeg",
            jpeg.to_str().expect("path"),
            png.to_str().expect("path"),
            heif.to_str().expect("path"),
        ],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).expect("json");
    let results = value["results"].as_array().expect("results");
    assert_eq!(results.len(), 3);
    assert!(
        results
            .iter()
            .all(|result| result["reason"] == "FORMAT_DISABLED"),
        "{value}"
    );
}

#[test]
fn encoder_flags_are_bounded_and_available_for_optimization() {
    let dir = tempfile::tempdir().expect("tmp");
    let cfg = dir.path().join("cfg");
    let png = dir.path().join("a.png");
    std::fs::write(&png, b"\x89PNG\r\n\x1a\n").expect("PNG signature");
    let path = png.to_str().expect("path");
    let accepted = run(
        &cfg,
        &[
            "optimize",
            "--dry-run",
            "--no-history",
            "--disable-format",
            "png",
            "--png-level",
            "6",
            "--avif-speed",
            "0",
            "--jxl-effort",
            "10",
            path,
        ],
    );
    assert!(
        accepted.status.success(),
        "{}",
        String::from_utf8_lossy(&accepted.stderr)
    );
    for (flag, invalid) in [
        ("--png-level", "7"),
        ("--avif-speed", "11"),
        ("--jxl-effort", "0"),
    ] {
        let rejected = run(&cfg, &["optimize", "--dry-run", flag, invalid, path]);
        assert_eq!(rejected.status.code(), Some(2));
    }
}

#[test]
fn optimize_requires_output_unless_dry_run() {
    let dir = tempfile::tempdir().expect("tmp");
    let out = run(
        &dir.path().join("cfg"),
        &["optimize", dir.path().to_str().expect("utf8")],
    );
    assert_eq!(out.status.code(), Some(2));
    let out = run(&dir.path().join("cfg"), &["optimize", "--bogus-flag"]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn optimize_json_writes_separate_output() {
    let dir = tempfile::tempdir().expect("tmp");
    let src = dir.path().join("in");
    std::fs::create_dir_all(&src).expect("mkdir");
    let original = write_jpeg(&src.join("photo.jpg"), 100);
    std::fs::write(src.join("notes.jpg"), b"not really a jpeg").expect("w");
    let out_dir = dir.path().join("out");
    let out = run(
        &dir.path().join("cfg"),
        &[
            "optimize",
            src.to_str().expect("utf8"),
            "--output",
            out_dir.to_str().expect("utf8"),
            "--json",
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("json");
    assert_eq!(v["summary"]["optimized"], 1);
    assert_eq!(v["summary"]["skipped"], 1);
    let skipped = v["results"]
        .as_array()
        .expect("results")
        .iter()
        .find(|r| r["status"] == "skipped")
        .expect("skipped");
    assert_eq!(skipped["reason"], "UNSUPPORTED_FORMAT");
    assert!(out_dir.join("in/photo.jpg").exists());
    assert_eq!(std::fs::read(src.join("photo.jpg")).expect("r"), original);
}

#[test]
fn human_output_is_localized() {
    let dir = tempfile::tempdir().expect("tmp");
    let p = dir.path().join("a.jpg");
    write_jpeg(&p, 100);
    let out = cmd(&dir.path().join("cfg"))
        .args([
            "--language",
            "pt-PT",
            "optimize",
            "--dry-run",
            p.to_str().expect("utf8"),
        ])
        .output()
        .expect("spawn");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("ficheiro processado"), "{text}");
    assert!(text.contains("Pouparia"), "{text}");
}

#[test]
fn mcp_stdio_session_speaks_only_json_rpc() {
    let dir = tempfile::tempdir().expect("tmp");
    write_jpeg(&dir.path().join("a.jpg"), 90);
    let out = tempfile::tempdir().expect("out");
    let mut child = cmd(&dir.path().join("cfg"))
        .args([
            "mcp",
            "serve",
            "--stdio",
            "--allow-read",
            dir.path().to_str().expect("utf8"),
            "--allow-write",
            out.path().to_str().expect("utf8"),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn");
    let mut stdin = child.stdin.take().expect("stdin");
    let mut stdout = BufReader::new(child.stdout.take().expect("stdout"));
    let mut send = |v: serde_json::Value| {
        writeln!(stdin, "{v}").expect("send");
        stdin.flush().expect("flush");
    };
    let mut recv = || {
        let mut line = String::new();
        stdout.read_line(&mut line).expect("read");
        serde_json::from_str::<serde_json::Value>(&line)
            .unwrap_or_else(|_| panic!("non-JSON on stdout: {line:?}"))
    };

    send(
        serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
        "protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"svelpix-test","version":"0"}}}),
    );
    let init = recv();
    assert_eq!(init["id"], 1);
    assert_eq!(init["result"]["serverInfo"]["name"], "svelpix");
    assert!(init["result"]["capabilities"]["tools"].is_object());
    send(serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"}));

    send(serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
    let list = recv();
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert_eq!(names.len(), 9, "{names:?}");
    for expected in [
        "get_capabilities",
        "inspect_image",
        "plan_optimization",
        "optimize_images",
        "validate_image",
        "export_images",
        "get_job_status",
        "get_job_results",
        "cancel_job",
    ] {
        assert!(names.contains(&expected), "missing {expected}: {names:?}");
    }
    let optimize_tool = list["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .find(|t| t["name"] == "optimize_images")
        .expect("optimize_images");
    assert_eq!(optimize_tool["annotations"]["readOnlyHint"], false);
    assert_eq!(optimize_tool["annotations"]["destructiveHint"], false);

    send(
        serde_json::json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{
        "name":"inspect_image","arguments":{"path":"a.jpg"}}}),
    );
    let call = recv();
    assert_eq!(
        call["result"]["structuredContent"]["format"], "jpeg",
        "{call}"
    );
    assert_eq!(call["result"]["structuredContent"]["optimizable"], true);

    send(
        serde_json::json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{
        "name":"inspect_image","arguments":{"path":"../../../../Windows/win.ini"}}}),
    );
    let denied = recv();
    let text = denied.to_string();
    assert!(text.contains("PATH_NOT_ALLOWED"), "{text}");

    send(
        serde_json::json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{
        "name":"optimize_images","arguments":{"paths":["a.jpg"],"output_dir":"o","wait_seconds":60}}}),
    );
    let job = recv();
    let sc = &job["result"]["structuredContent"];
    assert_eq!(sc["state"], "completed", "{job}");
    assert_eq!(sc["summary"]["processed"], 1, "{job}");
    assert!(
        sc["job_id"]
            .as_str()
            .is_some_and(|id| id.starts_with("job_"))
    );

    send(
        serde_json::json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{
        "name":"optimize_images","arguments":{"paths":["a.jpg"],"output_dir":"../escape"}}}),
    );
    let escape = recv().to_string();
    assert!(escape.contains("PATH_NOT_ALLOWED"), "{escape}");

    drop(stdin);
    let status = child.wait().expect("wait");
    assert!(status.success(), "server exit {status:?}");
}

#[test]
fn history_dedupes_outputs_and_reports() {
    let dir = tempfile::tempdir().expect("tmp");
    let cfg = dir.path().join("cfg");
    let src = dir.path().join("in");
    std::fs::create_dir_all(&src).expect("mkdir");
    write_jpeg(&src.join("photo.jpg"), 100);
    let out1 = dir.path().join("out1");
    let out2 = dir.path().join("out2");
    let s = |p: &Path| p.to_str().expect("utf8").to_owned();

    // Without the optimization comment only the history recognizes the output.
    let first = run(
        &cfg,
        &[
            "optimize",
            &s(&src),
            "-o",
            &s(&out1),
            "--json",
            "--no-comment",
        ],
    );
    assert_eq!(
        first.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert!(cfg.join("history.sqlite3").exists());

    // The output fed back in is recognized and not recompressed.
    let second = run(&cfg, &["optimize", &s(&out1), "-o", &s(&out2), "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&second.stdout).expect("json");
    assert_eq!(v["results"][0]["reason"], "ALREADY_OPTIMIZED", "{v}");
    assert_eq!(v["summary"]["optimized"], 0);

    // --no-history neither reads nor writes it.
    let third = run(
        &cfg,
        &[
            "optimize",
            &s(&out1),
            "-o",
            &s(&out2),
            "--json",
            "--no-history",
        ],
    );
    let v: serde_json::Value = serde_json::from_slice(&third.stdout).expect("json");
    assert_ne!(v["results"][0]["reason"], "ALREADY_OPTIMIZED", "{v}");

    let stats = run(&cfg, &["history", "stats", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&stats.stdout).expect("json");
    assert_eq!(v["command"], "history_stats");
    assert_eq!(v["stats"]["entries"], 2);
    assert_eq!(v["stats"]["optimized"], 1);
    assert_eq!(v["stats"]["skipped"], 1);

    let list = run(&cfg, &["history", "list"]);
    let text = String::from_utf8_lossy(&list.stdout);
    assert!(text.contains("[ALREADY_OPTIMIZED]"), "{text}");

    let clear = run(&cfg, &["history", "clear"]);
    assert!(String::from_utf8_lossy(&clear.stdout).contains("2 history entries deleted"));
    let stats = run(&cfg, &["history", "stats"]);
    assert!(String::from_utf8_lossy(&stats.stdout).contains("empty"));
}

#[test]
fn reoptimize_copies_flag_admits_a_stronger_profile() {
    let dir = tempfile::tempdir().expect("tmp");
    let cfg = dir.path().join("cfg");
    let src = dir.path().join("photo.jpg");
    let out = dir.path().join("first");
    write_jpeg(&src, 100);
    let first = run(
        &cfg,
        &[
            "optimize",
            src.to_str().expect("UTF-8"),
            "-o",
            out.to_str().expect("UTF-8"),
            "--profile",
            "balanced",
            "--no-comment",
            "--json",
        ],
    );
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let mut args = vec![
        "optimize",
        out.to_str().expect("UTF-8"),
        "--dry-run",
        "--json",
        "--profile",
        "maximum-compression",
    ];
    let skipped = run(&cfg, &args);
    let json: serde_json::Value = serde_json::from_slice(&skipped.stdout).expect("JSON");
    assert_eq!(json["results"][0]["reason"], "ALREADY_OPTIMIZED", "{json}");
    args.push("--reoptimize-copies");
    let reprocessed = run(&cfg, &args);
    let json: serde_json::Value = serde_json::from_slice(&reprocessed.stdout).expect("JSON");
    assert_eq!(json["results"][0]["status"], "would_optimize", "{json}");
}

#[test]
fn replace_requires_yes_keeps_a_backup_and_restores() {
    let dir = tempfile::tempdir().expect("tmp");
    let cfg = dir.path().join("cfg");
    let photos = dir.path().join("photos");
    std::fs::create_dir(&photos).expect("mkdir");
    let src = photos.join("a.jpg");
    let original = write_jpeg(&src, 100);
    let photos_arg = photos.to_str().expect("utf8");

    // Without --yes nothing happens.
    let out = run(&cfg, &["optimize", photos_arg, "--replace"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--yes"));
    assert_eq!(std::fs::read(&src).expect("r"), original);
    // Permission to omit credentials is restricted to separate copies.
    let out = run(
        &cfg,
        &[
            "optimize",
            photos_arg,
            "--replace",
            "--yes",
            "--unsigned-copies",
        ],
    );
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(std::fs::read(&src).expect("r"), original);
    // --replace and --output are exclusive.
    let out = run(
        &cfg,
        &["optimize", photos_arg, "--replace", "--yes", "-o", "x"],
    );
    assert_eq!(out.status.code(), Some(2));

    let out = run(
        &cfg,
        &["optimize", photos_arg, "--replace", "--yes", "--json"],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("json");
    let r = &v["results"][0];
    assert_eq!(r["status"], "optimized", "{r}");
    assert_eq!(r["replaced_original"], true);
    let replaced = std::fs::read(&src).expect("r");
    assert!(replaced.len() < original.len());
    assert_eq!(
        r["output_hash"].as_str().expect("hash"),
        blake3::hash(&replaced).to_hex().as_str()
    );
    let backup = r["backup_path"].as_str().expect("backup");
    assert!(
        Path::new(backup).starts_with(&cfg),
        "backups live in the config folder"
    );
    assert_eq!(std::fs::read(backup).expect("backup"), original);
    // No temporary files are left next to the photo.
    assert_eq!(std::fs::read_dir(&photos).expect("ls").count(), 1);

    let out = run(&cfg, &["journal", "list", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("json");
    assert_eq!(v["command"], "journal_list");
    let entry = &v["entries"][0];
    assert_eq!(entry["state"], "committed");
    let id = entry["id"].as_i64().expect("id").to_string();

    let out = run(&cfg, &["journal", "restore", &id]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(std::fs::read(&src).expect("r"), original);
    let out = run(&cfg, &["journal", "list"]);
    assert!(String::from_utf8_lossy(&out.stdout).contains("restored"));
    // A second restore is refused.
    let out = run(&cfg, &["journal", "restore", &id]);
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn export_validate_and_benchmark_commands() {
    let dir = tempfile::tempdir().expect("tmp");
    let cfg = dir.path().join("cfg");
    let input = dir.path().join("in");
    std::fs::create_dir_all(input.join("skip")).expect("mkdir");
    let original = write_jpeg(&input.join("a.jpg"), 95);
    write_jpeg(&input.join("skip/b.jpg"), 95);
    let out = dir.path().join("out");
    let csv = dir.path().join("report.csv");
    let s = |p: &Path| p.to_str().expect("utf8").to_owned();

    // Export: resized copy, exclusions honoured, CSV written, original untouched.
    let o = run(
        &cfg,
        &[
            "export",
            "--preset",
            "custom",
            "--max-width",
            "160",
            "--max-height",
            "160",
            "--min-score",
            "75",
            "--exclude",
            "skip/**",
            "--csv",
            &s(&csv),
            "--json",
            "-o",
            &s(&out),
            &s(&input),
        ],
    );
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).expect("JSON");
    assert_eq!(v["summary"]["exported"], 1, "{v}");
    let r = &v["results"][0];
    assert_eq!(r["status"], "exported");
    assert_eq!(std::fs::read(input.join("a.jpg")).expect("read"), original);
    assert!(!out.join("skip").exists());
    let report = std::fs::read_to_string(&csv).expect("csv");
    assert_eq!(report.lines().count(), 2, "{report}");

    let o = run(
        &cfg,
        &[
            "export",
            "--format",
            "png",
            "--lossless",
            "-o",
            &s(&out),
            &s(&input.join("a.jpg")),
        ],
    );
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(out.join("a.png").is_file());

    // Validate: a re-encode at lower quality is compared; identical files
    // fail on savings with exit code 3.
    let candidate = dir.path().join("c.jpg");
    write_jpeg(&candidate, 80);
    let o = run(
        &cfg,
        &[
            "validate",
            "--json",
            &s(&input.join("a.jpg")),
            &s(&candidate),
        ],
    );
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).expect("JSON");
    assert!(
        v["result"]["report"]["checks"]
            .as_array()
            .is_some_and(|c| !c.is_empty()),
        "{v}"
    );
    let same = run(
        &cfg,
        &[
            "validate",
            &s(&input.join("a.jpg")),
            &s(&input.join("a.jpg")),
        ],
    );
    assert_eq!(same.status.code(), Some(3));

    // Benchmark: reports written, images untouched.
    let bench = dir.path().join("bench");
    let o = run(&cfg, &["benchmark", "-o", &s(&bench), &s(&input)]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(bench.join("benchmark.json").is_file());
    assert!(bench.join("benchmark.csv").is_file());
    assert_eq!(std::fs::read(input.join("a.jpg")).expect("read"), original);
}

#[test]
fn copies_take_a_size_limit_a_name_pattern_and_lose_their_location() {
    let dir = tempfile::tempdir().expect("tmp");
    let cfg = dir.path().join("cfg");
    let photo = dir.path().join("a.jpg");
    let original = write_jpeg(&photo, 95);
    // A comment-free XMP packet with a place, right after SOI.
    let mut xmp = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
    xmp.extend_from_slice(
        b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF \
          xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description \
          xmlns:photoshop=\"http://ns.adobe.com/photoshop/1.0/\" \
          photoshop:City=\"Lisboa\" photoshop:Credit=\"Someone\"/></rdf:RDF></x:xmpmeta>",
    );
    let mut placed = original[..2].to_vec();
    placed.extend_from_slice(&[0xFF, 0xE1]);
    placed.extend_from_slice(&(xmp.len() as u16 + 2).to_be_bytes());
    placed.extend_from_slice(&xmp);
    placed.extend_from_slice(&original[2..]);
    std::fs::write(&photo, &placed).expect("write");
    let out = dir.path().join("out");
    let s = |p: &Path| p.to_str().expect("utf8").to_owned();
    let limit = original.len() / 3;

    for (command, format) in [("optimize", None), ("export", Some("webp"))] {
        let mut args = vec![command.to_owned()];
        args.extend(["--json", "--no-history", "--strip-location", "--max-size"].map(String::from));
        args.extend([limit.to_string(), "--name".into(), "-{size}".into()]);
        if let Some(format) = format {
            args.retain(|a| a != "--no-history");
            args.extend(["--format".into(), format.into()]);
        }
        args.extend(["-o".into(), s(&out), s(&photo)]);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let o = run(&cfg, &args);
        assert_eq!(
            o.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&o.stderr)
        );
        let v: serde_json::Value = serde_json::from_slice(&o.stdout).expect("JSON");
        let copy = out.join(format!("a-320x240.{}", format.unwrap_or("jpg")));
        let bytes = std::fs::read(&copy).unwrap_or_else(|e| panic!("{command}: {e}: {v}"));
        assert!(bytes.len() <= limit, "{command}: {} > {limit}", bytes.len());
        let has = |text: &[u8]| bytes.windows(text.len()).any(|w| w == text);
        assert!(!has(b"Lisboa") && has(b"Someone"), "{command}");
    }
    assert_eq!(std::fs::read(&photo).expect("read"), placed);

    // Nothing acceptable fits in 200 bytes.
    let o = run(
        &cfg,
        &[
            "optimize",
            "--json",
            "--dry-run",
            "--max-size",
            "0.2kb",
            &s(&photo),
        ],
    );
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).expect("JSON");
    assert_eq!(v["results"][0]["reason"], "SIZE_LIMIT_NOT_MET", "{v}");

    for (flag, value) in [
        ("--max-size", "0"),
        ("--max-size", "big"),
        ("--max-size", "5 parsecs"),
        ("--max-size", "1.2.3MB"),
        ("--name", ""),
        ("--name", "{name}-{unknown}"),
        ("--name", "../{name}"),
    ] {
        let o = run(&cfg, &["optimize", "--dry-run", flag, value, &s(&photo)]);
        assert_eq!(o.status.code(), Some(2), "{flag} {value}");
    }
    let o = run(
        &cfg,
        &[
            "optimize",
            "--replace",
            "--yes",
            "--max-size",
            "1MB",
            &s(&photo),
        ],
    );
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn saved_custom_profiles_are_used_by_name() {
    let dir = tempfile::tempdir().expect("tmp");
    let cfg = dir.path().join("cfg");
    let photo = dir.path().join("a.jpg");
    write_jpeg(&photo, 98);
    let tiny = svelpix_core::CustomProfile {
        quality: 40,
        min_score: 50,
        tables: QuantTables::AnnexK,
        ..Default::default()
    };
    svelpix_runtime::SettingsStore::at(cfg.join("settings.toml"))
        .save(&svelpix_runtime::Settings {
            custom_profiles: [("Tiny one".into(), tiny), ("balanced".into(), tiny)].into(),
            ..Default::default()
        })
        .expect("save");
    let s = |p: &Path| p.to_str().expect("utf8").to_owned();
    let results = |args: &[&str]| -> serde_json::Value {
        let o = run(&cfg, args);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        serde_json::from_slice(&o.stdout).expect("JSON")
    };

    for (profile, folder, id) in [
        ("Tiny one", "custom", "custom"),
        // The built-in profile wins over the saved one of the same name.
        ("balanced", "built-in", "balanced"),
    ] {
        let out = dir.path().join(folder);
        let v = results(&[
            "optimize",
            &s(&photo),
            "-o",
            &s(&out),
            "--profile",
            profile,
            "--name",
            "{name}-{profile}",
            "--no-history",
            "--json",
        ]);
        assert_eq!(v["profile"], id, "{v}");
        assert_eq!(v["results"][0]["quality"] == 40, id == "custom", "{v}");
        let written = v["results"][0]["output_path"].as_str().expect("output");
        assert_eq!(written.contains("Tiny"), id == "custom", "{written}");
    }

    let v = results(&[
        "validate",
        &s(&photo),
        &s(&dir.path().join("built-in/a-balanced.jpg")),
        "--profile",
        "Tiny one",
        "--json",
    ]);
    assert_eq!(v["result"]["threshold"], 50.0, "{v}");
    let bench = dir.path().join("bench");
    let o = run(
        &cfg,
        &[
            "benchmark",
            &s(&photo),
            "-o",
            &s(&bench),
            "--profile",
            "Tiny one",
        ],
    );
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));

    let out = dir.path().join("unknown");
    for command in ["optimize", "benchmark", "watch"] {
        let o = run(
            &cfg,
            &[command, &s(&photo), "-o", &s(&out), "--profile", "tiny one"],
        );
        assert_eq!(o.status.code(), Some(2), "{command}");
        let error = String::from_utf8_lossy(&o.stderr);
        assert!(
            error.contains("tiny one")
                && error.contains("maximum-compression")
                && error.contains("web-sharing, Tiny one"),
            "{command}: {error}"
        );
        assert!(!out.exists(), "{command}");
    }
}

#[test]
fn export_fills_transparency_and_drops_unknown_data_on_request() {
    let dir = tempfile::tempdir().expect("tmp");
    let cfg = dir.path().join("cfg");
    let plain = write_jpeg(&dir.path().join("plain.jpg"), 95);
    // A private APP9 segment right after SOI.
    let segment = b"\xFF\xE9\0\x15PRIVATE\0camera data";
    let private = dir.path().join("private.jpg");
    std::fs::write(&private, [&plain[..2], segment, &plain[2..]].concat()).expect("write");
    let clear = dir.path().join("clear.png");
    let png = svelpix_codecs::lossless::png::encode(
        &svelpix_codecs::Samples {
            width: 32,
            height: 32,
            channels: 4,
            alpha: true,
            data: vec![0; 32 * 32 * 4],
        },
        8,
        0,
        &Default::default(),
        None,
    )
    .expect("png");
    std::fs::write(&clear, png).expect("write");
    let s = |p: &Path| p.to_str().expect("utf8").to_owned();
    let out = dir.path().join("out");
    let export = |source: &Path, extra: &[&str]| -> serde_json::Value {
        let (source, out) = (s(source), s(&out));
        let mut args = vec!["export", source.as_str(), "-o", out.as_str(), "--json"];
        args.extend_from_slice(extra);
        let o = run(&cfg, &args);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let v: serde_json::Value = serde_json::from_slice(&o.stdout).expect("JSON");
        v["results"][0].clone()
    };

    let r = export(&clear, &["--format", "jpeg"]);
    assert_eq!(r["reason"], "CONVERSION_ALPHA_UNSUPPORTED", "{r}");
    let r = export(&clear, &["--format", "jpeg", "--background", "#FF0000"]);
    assert_eq!(r["status"], "exported", "{r}");
    let pixels = svelpix_codecs::decode_jpeg(&std::fs::read(out.join("clear.jpg")).expect("read"))
        .expect("decode")
        .pixels;
    assert!(
        pixels[0] > 240 && pixels[1] < 16 && pixels[2] < 16,
        "{:?}",
        &pixels[..3]
    );

    let r = export(&private, &["--format", "png"]);
    assert_eq!(r["reason"], "UNKNOWN_AUXILIARY_DATA", "{r}");
    let r = export(&private, &["--format", "png", "--drop-unknown-metadata"]);
    assert_eq!(r["status"], "exported", "{r}");

    let bad = dir.path().join("bad");
    for extra in [
        &["--format", "png", "--background", "red"][..],
        &["--format", "png", "--background", "#12345"],
        &["--background", "#FF0000"],
        &["--drop-unknown-metadata"],
    ] {
        let (source, bad) = (s(&private), s(&bad));
        let mut args = vec!["export", source.as_str(), "-o", bad.as_str()];
        args.extend_from_slice(extra);
        assert_eq!(run(&cfg, &args).status.code(), Some(2), "{extra:?}");
    }
    assert!(!bad.exists());
}

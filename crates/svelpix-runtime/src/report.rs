//! CSV reports of batch results (RFC 4180).
//!
//! Column names and values are invariant (stable status and reason codes,
//! raw byte counts, `.` decimal separator) so spreadsheets and scripts can
//! rely on them in every language. Cells that a spreadsheet would treat as
//! a formula (`=`, `+`, `-`, `@`, tab, CR at the start) are prefixed with
//! `'` because file names are untrusted input.

use std::io::Write;

use crate::batch::{FileResult, FileStatus};

/// Header row; a stable machine contract like the JSON field names.
pub const CSV_COLUMNS: [&str; 17] = [
    "job_id",
    "source_path",
    "output_path",
    "status",
    "reason",
    "format",
    "original_bytes",
    "output_bytes",
    "saved_bytes",
    "method",
    "quality",
    "score",
    "hdr_detected",
    "motion_detected",
    "replaced_original",
    "duration_ms",
    "detail",
];

fn status_id(s: FileStatus) -> &'static str {
    match s {
        FileStatus::Optimized => "optimized",
        FileStatus::WouldOptimize => "would_optimize",
        FileStatus::Skipped => "skipped",
        FileStatus::Failed => "failed",
        FileStatus::Cancelled => "cancelled",
        FileStatus::Exported => "exported",
        FileStatus::WouldExport => "would_export",
    }
}

fn cell(value: &str) -> String {
    let guarded = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{value}")
    } else {
        value.to_owned()
    };
    if guarded.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded
    }
}

/// Write the header and one row per result.
pub fn write_csv(out: &mut impl Write, results: &[FileResult]) -> std::io::Result<()> {
    writeln!(out, "{}", CSV_COLUMNS.join(","))?;
    for r in results {
        let opt = |v: Option<String>| v.unwrap_or_default();
        let row = [
            r.job_id.to_string(),
            cell(&r.source_path.to_string_lossy()),
            cell(&opt(r
                .output_path
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()))),
            status_id(r.status).to_owned(),
            opt(r.reason.map(|c| c.code().to_owned())),
            format!("{:?}", r.format).to_ascii_lowercase(),
            r.original_bytes.to_string(),
            opt(r.output_bytes.map(|b| b.to_string())),
            r.saved_bytes.to_string(),
            opt(r.method.map(str::to_owned)),
            opt(r.quality.map(|q| q.to_string())),
            opt(r.score.map(|s| format!("{s:.3}"))),
            r.hdr_detected.to_string(),
            r.motion_detected.to_string(),
            r.replaced_original.to_string(),
            r.duration_ms.to_string(),
            cell(r.detail.as_deref().unwrap_or_default()),
        ];
        writeln!(out, "{}", row.join(","))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_quotes_commas_and_formulas() {
        assert_eq!(cell("plain.jpg"), "plain.jpg");
        assert_eq!(cell("a,b.jpg"), "\"a,b.jpg\"");
        assert_eq!(cell("say \"hi\".jpg"), "\"say \"\"hi\"\".jpg\"");
        assert_eq!(cell("=HYPERLINK(1)"), "'=HYPERLINK(1)");
        assert_eq!(cell("-1.jpg"), "'-1.jpg");
    }
}

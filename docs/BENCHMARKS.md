# Benchmarks

Status: **one developer machine, mostly synthetic images.** A reproducible
runner and a deterministic synthetic corpus exist (see below); there is no
corpus of real photographs yet, only a small set of
[real 200 MP photos](#real-200-mp-photos-2026-12-25). The numbers are sanity
checks, not performance claims. For current timings see that section and
[Runner results after the speed-up](#runner-results-after-the-speed-up-2026-12-24);
the dated sections before it, and the other memory tables, were measured
with older, slower builds.

## Method used so far

- Release build (`cargo build --release`), `svelpix optimize --workers 1`, Balanced
  profile, output on the same local disk.
- Images generated with Pillow (libjpeg-turbo) from synthetic photo-like
  content in a temporary folder that was deleted after the run. No private
  photographs were used.
- Wall-clock time as reported in the CLI's JSON (`duration_ms`).

## Results (Windows 11 x64, Gate A, December 2026)

| Input | Result | Candidates | Notes |
| --- | --- | --- | --- |
| 600×800, Pillow q95 4:2:0, 141,071 B | Optimized to 131,166 B (−7.0%) at encoder q96, SSIMULACRA2 90.34 | — | PSNR of output vs source: 45.7 dB |
| 4000×3000 (12 MP), Pillow q95 4:2:0, 3,331,394 B, noisy synthetic | Skipped `INSUFFICIENT_SAVINGS` after 12.3 s | 5 | Smallest passing candidate was 3,842,690 B, larger than the original |

## Results after lossless transcoding (Gate B, same machine, 2026-12-13)

Synthetic photo-like images (gradient blended with blurred noise), saved by
Pillow 13.0.0 with standard Huffman tables, 4:2:0. `--dry-run --workers 1`.

| Input | Lossless profile | Balanced profile |
| --- | --- | --- |
| 600×800 q95, 81,767 B | 76,724 B (−6.2%), pixel-exact, 2 candidates, 25 ms | 61,015 B (−25.4%), re-encode q93, SSIMULACRA2 91.81, 7 candidates, 0.58 s |
| 4000×3000 q95, 1,990,010 B | 1,868,910 B (−6.1%), pixel-exact, 0.51 s | 1,643,434 B (−17.4%), re-encode q94, SSIMULACRA2 90.04, 8 candidates, 13.8 s |
| 1600×1200 q85, 148,929 B | 129,861 B (−12.8%), pixel-exact, 54 ms | 129,861 B: the lossless candidate won (no re-encode passed the threshold more cheaply), 9 candidates, 2.9 s |

The noisy 12 MP image from the first table was not regenerated, so it is not
directly comparable with these rows.

## With the regional check (2026-12-13, `--workers 2`, dry run)

Same generator, plus `d_sky`: a 2048×1536 image whose upper two thirds are a
smooth gradient and whose lower third is textured (Pillow q95).

| Input | Balanced | Maximum compression |
| --- | --- | --- |
| a 600×800 q95 | 61,015 B, q93, global 91.81, worst region 92.70 | 23,470 B, q80, global 81.89, worst region 82.78 |
| b 12 MP q95 | 1,643,434 B, q94, global 90.04, worst region 93.11 | 560,018 B, q80, global 80.43, worst region 82.66 |
| c 2 MP q85 | 129,861 B, lossless transcode | 103,000 B, q80, global 82.31, worst region 83.62 |
| d sky q95, 228,114 B | 123,408 B, q90, global 90.66, worst region 90.27 | 50,900 B, q75, global 82.70, worst region 78.55 |

The regional check did not change any selection here (sizes match the
earlier run). On these synthetic images the worst region stays within about
4 points of the global score. Real photographs with localized artifacts are
needed to calibrate the margin.

## Source quality estimate (2026-12-13, `--workers 1`, dry run, debug build)

A 1200×900 synthetic image (gradient and blurred discs) saved by Pillow at
q60, q85 and q95. `svelpix inspect` reported `60`, `85` and `95 (standard
tables)`. Candidates evaluated (including the two lossless ones), with the
estimate cap and with it disabled (headroom 255) in the same build:

| Profile, input | Selected (both runs) | With cap | Without cap |
| --- | --- | --- | --- |
| Balanced q60 | lossless, 45,088 B | 4 | 3 |
| Balanced q85 | lossless, 77,240 B | 4 | 3 |
| Balanced q95 | lossless, 136,429 B | 3 | 3 |
| Maximum compression q60 | lossless, 45,088 B | 10 | 14 |
| Maximum compression q85 | q74, 58,931 B | 11 | 14 |
| Maximum compression q95 | q74, 58,382 B | 14 | 14 |

The selection did not change in any case. When no lossy quality passes, the
cap costs one extra candidate; when lower qualities pass, it saves several.
Three images are not a corpus; this only shows the mechanism works.

## What this shows

- The full-resolution "encode, splice, decode, score" loop cost about 2.5 s per
  candidate at 12 MP with one worker with the crate's metric, and about 1 s
  with the streamed metric. With the AVX2 metric the 12 MP corpus file takes
  about 0.4 to 0.6 s per candidate, averaged over scored and lossless ones
  (see the runner results). Larger batches use several workers
  (default: half the logical CPUs, up to 8).
- Recompressing a q95 source with different quantization tables needs a
  higher encoder quality to stay above the Balanced threshold, and that can
  produce a larger file. Lossless transcoding now gives such files a
  pixel-exact fallback. The source quality estimate now orders the lossy
  search (see above).

## Benchmark runner (Gate B)

`scripts/bench.ps1` (PowerShell 7) runs `svelpix optimize <corpus> --dry-run
--json --no-history` several times with an isolated settings folder and
writes a JSON report (`schema: svelpix-bench/1`) to the temp folder plus a
Markdown summary. It records CPU, logical cores, RAM, OS, `rustc` version,
the svelpix version line, the git commit (`unavailable` without one, `-dirty`
with local changes), profile, workers, number of runs and the SHA-256 of the
corpus `manifest.json`. Per file it reports the selection, sizes, score,
candidates, median duration over the runs and milliseconds per candidate,
and whether the selection was identical in every run. Peak memory is the
process's peak working set sampled every 50 ms (a lower bound).

`scripts/bench-corpus.py` generates the synthetic corpus: 8 seeded images
(gradients, shapes, seeded noise, strokes; 0.3 to 12 MP; q75 to q95; 4:2:0
and 4:4:4) with a manifest of parameters, Pillow and libjpeg-turbo versions
and SHA-256 per file. Two generations on the same machine were
byte-identical. It is synthetic only; a corpus of real photographs with
provenance is still missing (see [ROADMAP](ROADMAP.md#owner-side-items)).

```powershell
cargo build --release -p svelpix-cli
python -I scripts/bench-corpus.py $env:TEMP\svelpix-corpus   # folder must be empty
./scripts/bench.ps1 -Corpus $env:TEMP\svelpix-corpus -Runs 3 -Workers 1
```

## Micro-benchmarks (criterion)

`crates/svelpix-core/benches/engine.rs` times the engine's building blocks
on a seeded synthetic image: decode, encode, resize, SSIMULACRA2 and
Butteraugli scoring, inspection, and a full Lossless and Balanced
optimization. They complement the corpus runner and are meant for
before/after comparisons of one change on one machine.

```powershell
cargo bench -p svelpix-core --bench engine             # full run, HTML in target/criterion
cargo bench -p svelpix-core --bench engine -- --test   # smoke run, one iteration each
```

The CLI also has `svelpix benchmark` for a folder of your own photos (see
[CLI.md](CLI.md)). No reference numbers are recorded yet.

## Runner results (2026-12-13, release build, Balanced, 1 worker, 3 runs)

i9-13900K (32 logical cores, 64 GiB), Windows 11 (10.0.26300), rustc
1.100.1, no commit yet. Corpus from Pillow 13.0.0 / libjpeg-turbo 3.2.0,
manifest SHA-256 `2fcdaca4…2bcd1f` (regenerated byte-identical for the second
run).

| File | Selected | Before (B) | After (B) | Score | Candidates | Median ms (crate metric) | Median ms (streamed metric) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| mixed-12mp-q95 | lossless | 4,503,273 | 4,131,970 | | 6 | 17,408 | 6,325 |
| shapes-1mp-q75 | lossless | 81,465 | 75,633 | | 4 | 743 | 277 |
| shapes-1mp-q95 | lossless | 162,939 | 146,381 | | 3 | 412 | 188 |
| smooth-sky-2mp-q85 | q83 | 50,571 | 20,720 | 93.78 | 8 | 4,720 | 1,522 |
| smooth-sky-2mp-q95 | q86 | 99,080 | 22,123 | 90.25 | 10 | 6,371 | 2,064 |
| strokes-small-q90 | lossless | 68,808 | 58,085 | | 6 | 446 | 170 |
| texture-3mp-q92-444 | lossless | 1,912,495 | 1,785,146 | | 6 | 5,387 | 2,278 |
| texture-3mp-q92 | lossless | 1,850,209 | 1,740,974 | | 7 | 6,302 | 2,573 |

Saved 747,808 of 8,728,840 bytes (8.6 %) in both runs, with the same
selections and scores. With the `ssimulacra2` crate's metric: median wall
time 41.9 s, peak working set 1,933 MiB. With the streamed metric
([ADR 0013](adr/0013-streamed-metric.md)): 15.4 s, 388 MiB. Selections
identical in all runs.

## Runner results after the speed-up (2026-12-24)

Same machine and corpus generator (the source files have the same sizes),
Svelpix 1.0.0 at commit `6d84739`, release build, 1 worker, dry run, median of
3 runs. This build has the AVX2 metric
([ADR 0013](adr/0013-streamed-metric.md)). Candidates include two lossless
transcodes, which are not scored.

| File | Balanced | Candidates | Median ms | Maximum compression | Candidates | Median ms |
| --- | --- | ---: | ---: | --- | ---: | ---: |
| mixed-12mp-q95 | lossless | 7 | 4,469 | q90 | 9 | 3,437 |
| shapes-1mp-q75 | lossless | 4 | 190 | q68 | 9 | 372 |
| shapes-1mp-q95 | lossless | 4 | 212 | q71 | 8 | 336 |
| smooth-sky-2mp-q85 | q83 | 8 | 758 | q75 | 9 | 520 |
| smooth-sky-2mp-q95 | q86 | 8 | 888 | q75 | 9 | 505 |
| strokes-small-q90 | lossless | 7 | 135 | q88 | 10 | 109 |
| texture-3mp-q92-444 | lossless | 7 | 1,813 | q90 | 9 | 1,412 |
| texture-3mp-q92 | lossless | 8 | 1,819 | q91 | 9 | 1,284 |

| Profile | Saved | Median wall time | Wall time range | Peak working set |
| --- | ---: | ---: | ---: | ---: |
| Balanced | 8.6 % | 10.5 s | 8.9 to 16.6 s | 427 MiB |
| Maximum compression | 26.9 % | 8.0 s | 8.0 to 8.7 s | 426 MiB |

Selections were identical in every run. Balanced selects the same qualities
as on 2026-12-13. The Balanced runs varied a lot in wall time, so treat its
timings as approximate and do not compare the two profiles' speed.

### Score-guided JPEG search (unreleased)

The tables above predate this change. Quality ladder of commit `6d84739`
against the score-guided search, in one release harness, over the four scored
built-in profiles. Scored trials exclude the lossless and progressive
candidates. The photos are Windows wallpapers with their metadata removed
losslessly; the other files are the synthetic corpus and Windows keyboard
themes. The search constants were chosen on these same images, so expect
somewhat less elsewhere.

| Set | Images | Trials before | Trials after | Change |
| --- | ---: | ---: | ---: | ---: |
| Photos | 24 | 399 | 301 | −25 % |
| Synthetic and themes | 16 | 288 | 257 | −11 % |
| All | 40 | 687 | 558 | −19 % |

Measured alone on one thread, six of the photos took 13 % less time (55.1 s to
48.1 s, one run). One of the 160 outputs grew, from 222,044 to 253,889 bytes:
its score dips 0.03 below the target at one quality, and the search settled
above the dip instead of below it. The others kept their size.

### Starting quality for AVIF and JPEG XL (unreleased)

Commit `6d84739` against a search that starts at the usual answer for the
target score instead of quality 100. Optimization also stops early when no
passing quality can save enough. The starting qualities are medians from 13
wallpaper photos; the results below are from 13 others, at targets 80, 85, 90
and 95. Conversions use an 800x800 crop and a 1200-pixel copy of each photo;
optimization uses the crops, encoded at qualities 82 and 96.

| Operation | Format | Searches | Trials before | Trials after | Change |
| --- | --- | ---: | ---: | ---: | ---: |
| Convert | AVIF | 104 | 466 | 389 | −17 % |
| Convert | JPEG XL | 104 | 460 | 405 | −12 % |
| Optimize | AVIF | 104 | 527 | 400 | −24 % |
| Optimize | JPEG XL | 104 | 486 | 414 | −15 % |

All conversions had the same size as before, and no skip reason changed. When
optimizing, one AVIF file got smaller, and with JPEG XL six got smaller and
four larger (0.2 % larger in total, at most 8 % for one file). At target 95
conversions still start at 100, because about 30 % of the photos cannot reach
it. Run alone, one at a time, conversions of four crops at the four targets
took 34 % less time for AVIF (55.5 s to 36.7 s) and 10 % less for JPEG XL
(6.2 s to 5.5 s), one run each.

### Conversions

Same files and build, `svelpix export --preset original-size --format F
--dry-run --workers 1`, target score 90, **one run only**. Each cell is the
number of candidates and the time.

| File | JPEG XL | AVIF | WebP |
| --- | ---: | ---: | ---: |
| mixed-12mp-q95 | 6, 7.2 s | 4, 12.9 s | not met, 3.9 s |
| shapes-1mp-q75 | 5, 1.4 s | 5, 11.8 s | not met, 0.4 s |
| shapes-1mp-q95 | 5, 2.1 s | 5, 7.9 s | not met, 0.4 s |
| smooth-sky-2mp-q85 | 4, 3.5 s | 7, 5.6 s | not met, 0.4 s |
| smooth-sky-2mp-q95 | 6, 6.2 s | 10, 12.9 s | not met, 0.5 s |
| strokes-small-q90 | 5, 2.3 s | 5, 5.1 s | 3, 0.3 s |
| texture-3mp-q92-444 | 5, 7.5 s | 3, 9.9 s | 5, 7.0 s |
| texture-3mp-q92 | 5, 4.2 s | 5, 12.0 s | 5, 6.0 s |

"Not met": WebP at quality 100 scored below the target, so the file was
skipped (`QUALITY_THRESHOLD_NOT_MET`).

## Memory per image (streamed metric, one process per file, 1 worker)

Peak working set sampled every 20 ms. The 50 and 100 MP files are seeded
synthetic photos (blurred noise with rectangles, Pillow q95 4:2:0) made for
this measurement only.

| Image | Balanced peak | Balanced time | Lossless peak | Crate metric, Balanced |
| --- | ---: | ---: | ---: | ---: |
| 0.3 MP | 29 MiB (98 B/px) | 0.5 s | | 59 MiB (203 B/px) |
| 1.0 MP | 57 MiB (59 B/px) | 0.3 s | | 178 MiB (182 B/px) |
| 2.1 MP | 96 MiB (48 B/px) | 2.2 s | | 345 MiB (174 B/px) |
| 3.1 MP | 123 MiB (41 B/px) | 2.7 s | | 522 MiB (174 B/px) |
| 12.0 MP | 383 MiB (33 B/px) | 6.4 s | 119 MiB (10 B/px) | 1,933 MiB (169 B/px) |
| 50.0 MP | 1,505 MiB (32 B/px) | 29.2 s | 490 MiB (10 B/px) | |
| 100.8 MP | 2,993 MiB (31 B/px) | 68.1 s | 975 MiB (10 B/px) | |

Scoring keeps the reference image's XYB pyramid (16 B/px) and streams the
candidate's full-resolution scale; the decoded original and candidate add
6 B/px. Small images are dominated by fixed overhead. The batch runner
reserves an estimate before decoding: 40 B/px when candidates are scored,
24 B/px for Lossless, plus twice the file size and 24 MiB
(`svelpix_core::estimate_job_memory`). Workers share a budget
(`ResourceLimits::memory_budget_bytes`, default 8 GiB; CLI
`--memory-budget-mib`). Large photos then run with fewer files in parallel,
and a photo whose estimate exceeds the whole budget is skipped with
`RESOURCE_LIMIT`. At the default budget a scored photo fits up to roughly
200 MP (estimate for 200 MP: about 7.6 GiB). Real 200 MP photos confirm this
(see [below](#real-200-mp-photos-2026-12-25)).

Whole corpus, 8 workers, dry run (streamed metric):

| Budget | Peak working set | Wall time | Result |
| --- | ---: | ---: | --- |
| 8 GiB (default) | 735 MiB | 7.9 s | 8 optimized |
| 700 MiB | 413 MiB | 9.9 s | 8 optimized (the 12 MP file ran mostly alone) |
| 400 MiB | 286 MiB | 4.9 s | 7 optimized, 12 MP file skipped (`RESOURCE_LIMIT`) |

## Real 200 MP photos (2026-12-25)

Nine vivo X200 Ultra photos supplied by the owner, used locally only (not
committed, not published): seven of 200.5 MP (16320×12288 or 12288×16320) and two of
50.3 MP (8192×6144 or 6144×8192). All are baseline 4:2:0 JPEGs with
standard tables at an estimated quality of 95, without a gain map.

i9-13900K (32 logical cores, 64 GiB), Windows 11 (10.0.26300), rustc 1.100.1,
Svelpix 1.0.0 at commit `4f6ab94`, release build. `svelpix optimize --dry-run
--workers 1`, one process per photo, **one run per photo and profile**. Peak
working set sampled every 20 ms (a lower bound). Lossless and Balanced
selected the same lossless transcode for every photo, so they share a column.

| Photo | MP | Before (B) | Lossless and Balanced (B) | Lossless s | Balanced s | Maximum compression (B) | Score | Maximum compression s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 200.5 | 34,761,656 | 32,207,590 (−7.3 %) | 13.2 | 23.4 | q87, 13,367,121 (−61.5 %) | 80.09 | 34.7 |
| 2 | 200.5 | 54,927,576 | 52,146,482 (−5.1 %) | 18.6 | 26.1 | q93, 42,486,090 (−22.7 %) | 81.25 | 48.4 |
| 3 | 200.5 | 53,235,711 | 50,600,757 (−4.9 %) | 17.7 | 24.9 | q90, 31,499,012 (−40.8 %) | 81.44 | 40.7 |
| 4 | 200.5 | 63,016,562 | 58,733,231 (−6.8 %) | 13.8 | 27.1 | q92, 44,700,031 (−29.1 %) | 80.05 | 52.5 |
| 5 | 200.5 | 43,506,582 | 39,480,579 (−9.3 %) | 9.3 | 22.8 | q81, 13,681,873 (−68.6 %) | 80.01 | 26.2 |
| 6 | 200.5 | 46,898,011 | 42,304,961 (−9.8 %) | 12.3 | 29.0 | q77, 15,626,292 (−66.7 %) | 80.12 | 41.6 |
| 7 | 200.5 | 46,989,482 | 44,791,215 (−4.7 %) | 17.5 | 24.0 | q92, 31,869,249 (−32.2 %) | 80.40 | 45.5 |
| 8 | 50.3 | 11,036,867 | 9,932,851 (−10.0 %) | 3.5 | 5.9 | q86, 5,292,710 (−52.0 %) | 80.54 | 11.7 |
| 9 | 50.3 | 12,838,976 | 11,444,410 (−10.9 %) | 3.9 | 6.0 | q85, 6,138,425 (−52.2 %) | 80.04 | 13.7 |

| Profile | Photos | Saved | Candidates | Median time (range) | Peak working set | B/px |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Lossless | 200.5 MP (7) | 6.7 % | 2 | 13.8 s (9.3 to 18.6) | 1,893 to 2,025 MiB | 9.9 to 10.6 |
| Lossless | 50.3 MP (2) | 10.5 % | 2 | 3.7 s (3.5 to 3.9) | 494 to 502 MiB | 10.3 to 10.5 |
| Balanced | 200.5 MP (7) | 6.7 % | 4 to 5 | 24.9 s (22.8 to 29.0) | 5,886 to 6,023 MiB | 30.8 to 31.5 |
| Balanced | 50.3 MP (2) | 10.5 % | 4 | 6.0 s (5.9 to 6.0) | 1,507 to 1,519 MiB | 31.4 to 31.6 |
| Maximum compression | 200.5 MP (7) | 43.7 % | 5 to 8 | 41.6 s (26.2 to 52.5) | 5,852 to 6,539 MiB | 30.6 to 34.2 |
| Maximum compression | 50.3 MP (2) | 52.1 % | 8 to 9 | 12.7 s (11.7 to 13.7) | 1,638 to 1,650 MiB | 34.1 to 34.4 |

- Every 200 MP photo fits the default 8 GiB budget. The job estimate for them
  is 7,740 to 7,794 MiB when candidates are scored, above every measured peak.
  Only one such photo fits the budget at a time.
- Balanced scored candidates for each photo but kept the lossless transcode,
  so on these photos it saved nothing more than Lossless and took longer.
- Timings are approximate. Photo 1 was also run three more times with
  Balanced: 38.3 s on the very first run, before the table was recorded, then
  22.0 and 21.1 s after it. Size and candidates were the same in all four runs.
- Nine photos from one camera are not a corpus, and nothing was written to
  disk in these runs.

## Ultra HDR memory (2026-12-14, release, Balanced, 1 worker)

Synthetic photo-like images at quality 95 (4:2:0), each as a plain JPEG and
as an Ultra HDR file with a quarter-size single-channel gain map
([ADR 0016](adr/0016-ultra-hdr-gain-maps.md)). Peak working set sampled
every 20 ms, one process per file. The HDR reference is built up front for
every scored file, so the extra memory is paid even when, as here, the
lossless transcode is selected.

| Image | Plain JPEG | Ultra HDR | Extra |
| --- | ---: | ---: | ---: |
| 2.1 MP | 96 MiB, 1.6 s | 128 MiB, 2.2 s | +32 MiB |
| 12 MP | 383 MiB, 2.8 s | 565 MiB, 3.0 s | +182 MiB (15 B/px) |
| 50 MP | 1,515 MiB, 11.2 s | 2,280 MiB, 12.8 s | +765 MiB (15 B/px) |

The job estimate uses 56 B/px for scored Ultra HDR files (40 for others).
## Encoder comparison (Jpegli)

Jpegli (`jpegli` 0.1.0) against `jpeg-encoder` at matched SSIMULACRA2 on the
synthetic corpus, with the harness `scripts/jpegli-eval`: results, method and
reproduction steps are in [ADR 0014](adr/0014-jpegli-evaluation.md). In short:
no consistent size gain (−20 % on texture, up to +119 % on smooth gradients
at the Balanced threshold) and much slower encoding in this build.

## Still planned

- A corpus of real photographs with recorded provenance and licenses (see
  [tests/fixtures/README.md](../tests/fixtures/README.md)).
- Comparison against the source file only. No comparisons against other
  products without reproducible settings.
# ADR 0014: Jpegli evaluated, not adopted yet

Status: Accepted (Gate B). Revisit with a real-photo corpus.

## Context

The specification names Google Jpegli as the lossy JPEG encoder, to be
compared with other encoders at matched measured quality. Svelpix encodes with
`jpeg-encoder` 0.7.1 (pure Rust, Robidoux tables, optimized Huffman; ADR
0003). The only Rust binding for Jpegli on crates.io is `jpegli` 0.1.0
(BSD-3-Clause), which builds Jpegli and Highway from C++ source through
`jpegli-sys`. `jpegli-rs` (a pure-Rust port) has no published documentation
and little use, so it was not evaluated.

## Evaluation (2026-12-13)

Harness: `scripts/jpegli-eval` (standalone, not a workspace member). For
each image of the synthetic benchmark corpus (`scripts/bench-corpus.py`,
manifest SHA-256 `2fcdaca4…2bcd1f`) it decodes the source with
libjpeg-turbo, encodes it with both encoders at quality 50 to 100 in steps
of 2 (4:2:0, or 4:4:4 for the 4:4:4 file; optimized Huffman, baseline),
re-decodes and scores SSIMULACRA2 against the decoded source. The table
lists the smallest output that reaches the threshold.

| File | Balanced (≥ 90): Jpegli vs jpeg-encoder | Max compression (≥ 80) |
| --- | ---: | ---: |
| mixed-12mp-q95 | +14.7 % | −1.5 % |
| shapes-1mp-q75 | neither passes | −1.4 % |
| shapes-1mp-q95 | neither passes | +11.0 % |
| smooth-sky-2mp-q85 | +55.9 % | +16.0 % |
| smooth-sky-2mp-q95 | +119.1 % | +34.1 % |
| strokes-small-q90 | −16.7 % | −11.2 % |
| texture-3mp-q92-444 | −15.3 % | −12.4 % |
| texture-3mp-q92 | −20.4 % | −5.5 % |

Jpegli was smaller on textured content and much larger on smooth gradients,
where its adaptive quantization costs bits that SSIMULACRA2 does not reward.
Mean encode time at 12 MP: 210 ms for `jpeg-encoder`, 16.4 s for Jpegli in
this build. That time is far above what Jpegli is known for and may come
from how `jpegli-sys` configures the C++ build; it was not investigated.

Integration problems found with `jpegli` 0.1.0:

- It does not link on Windows/MSVC as published: the build script looks for
  `jpegli-static.lib` and `hwy.lib` outside CMake's `Release` folder. The
  harness needed extra `-L` paths.
- It builds against the dynamic C runtime (`LNK4098` with libjpeg-turbo),
  while Svelpix links the static CRT (ADR 0004).
- Errors unwind Rust panics through C++ frames; the crate itself says this
  is "not guaranteed to work". Svelpix's rule is no panics on untrusted input.

## Decision

Keep `jpeg-encoder` as the only lossy encoder. Do not add `jpegli` now.

Revisit when (a) a real-photo corpus with provenance exists, because
synthetic gradients exaggerate Jpegli's weakness, and (b) a binding exists
that builds with the static CRT and returns errors without unwinding through
C++ (or a maintained pure-Rust port). The likely shape is then an additional
candidate family in the adaptive search, keeping the smallest passing
output, not a replacement: on this corpus neither encoder wins everywhere.

## Consequences

- No new native dependency, no change in results.
- The spec's Jpegli item stays open on the roadmap as "evaluated, not
  adopted"; MozJPEG was not compared (no lawful binary or binding was set up).
- Eight synthetic images and quality steps of 2 are not a corpus; this
  evaluation supports only "no consistent gain", not any ranking claim.

## Reproduce

```powershell
$t = Join-Path ([IO.Path]::GetTempPath()) "jpegli-eval-$([guid]::NewGuid())"
New-Item -ItemType Directory -Force "$t\corpus" | Out-Null
python -I scripts/bench-corpus.py "$t\corpus"
cargo build --release --manifest-path scripts/jpegli-eval/Cargo.toml --target-dir "$t\target"
# If linking fails with LNK1181 (jpegli-static.lib), add the CMake Release folders:
$b = (Get-Item "$t\target\release\build\jpegli-sys\*\out\build" | Select-Object -First 1).FullName
$env:RUSTFLAGS = "-L native=$b\lib\Release -L native=$b\third_party\highway\Release"
cargo build --release --manifest-path scripts/jpegli-eval/Cargo.toml --target-dir "$t\target"
& "$t\target\release\jpegli-eval.exe" "$t\corpus" > "$t\sweep.csv"
```

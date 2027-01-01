# Third-party notices

Svelpix is licensed under Apache-2.0. The third-party
components below keep their own licenses. This file is maintained by hand for
the components that need specific attribution, and it is backed by a generated
Cargo inventory (see [Full Cargo inventory](#full-cargo-inventory)).

Status: reviewed for 1.2.0 (2026-12-28) on every shipped target (Windows,
Linux, macOS). New since 1.1.0 is the desktop tray: `tray-icon` 0.28.0 (MIT or
Apache-2.0) with `muda` 0.22.3 on Windows and macOS, and `ksni` 0.3.9
(Unlicense) on Linux, with a few permissively licensed supporting crates.
The components added since 1.2.0, listed under
[SVG and other added formats](#svg-and-other-added-formats), were reviewed on
2026-12-31.

In the current `zbus` 6.x dependency path, `zbus` and `zbus_macros` 6.10.0
and `zoter` 0.3.0 are all under MIT. This file ships in every package. Review
it again when dependencies change, before each release.

## Components that require attribution in binary distributions

### libjpeg-turbo 3.1.0 (statically linked, C/assembly source built from crates.io)

- Used for: JPEG decoding (the TurboJPEG API).
- Provenance: source bundled in the `turbojpeg-sys` 1.2.0 crate (`libjpeg-turbo/`
  directory), compiled with CMake and NASM at build time. No prebuilt binary
  is downloaded.
- Licenses: IJG License (libjpeg API library), Modified (3-clause) BSD License
  (TurboJPEG API and build system), zlib License (SIMD code, subsumed by the
  IJG License in the context of the library).
- Required statement: **This software is based in part on the work of the
  Independent JPEG Group.**
- Because the TurboJPEG API is used, the Modified BSD License text must be
  included in product documentation:

```text
The Modified (3-clause) BSD License

Copyright (C)2009-2024 D. R. Commander.  All Rights Reserved.
Copyright (C)2015 Viktor Szathmáry.  All Rights Reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

- Redistributions of source code must retain the above copyright notice,
  this list of conditions and the following disclaimer.
- Redistributions in binary form must reproduce the above copyright notice,
  this list of conditions and the following disclaimer in the documentation
  and/or other materials provided with the distribution.
- Neither the name of the libjpeg-turbo Project nor the names of its
  contributors may be used to endorse or promote products derived from this
  software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS",
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
ARE DISCLAIMED.  IN NO EVENT SHALL THE COPYRIGHT HOLDERS OR CONTRIBUTORS BE
LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
POSSIBILITY OF SUCH DAMAGE.
```

The full IJG README (`README.ijg`) and `LICENSE.md` are in the
`turbojpeg-sys-1.2.0/libjpeg-turbo/` directory of the crate source. They must
ship unaltered with any distribution that includes libjpeg-turbo source.

### jpeg-encoder 0.7.1

- Used for: JPEG encoding of candidates.
- License: `(MIT OR Apache-2.0) AND IJG`. The IJG terms cover the portions
  derived from the Independent JPEG Group's software (see `LICENSE-IJG` in the
  crate). The IJG attribution statement above satisfies its clause 2.

### Windows Imaging Component bindings

- `windows` 0.62.2 (MIT OR Apache-2.0) provides Microsoft’s WIC and COM bindings.
- The Windows HEIF and HEVC codecs are installed separately through the
  Microsoft Store. No HEVC codec is bundled with the application.
- On macOS, HEIC uses the system ImageIO framework. On Linux, HEIC uses the
  system libheif (LGPL-3.0) and its plugins, loaded at run time through
  `libloading` 0.9.1 (ISC) when installed. They are not distributed with
  the application.

### AVIF codecs

- `av1oxide` 0.6.2 (BSD-2-Clause) decodes AV1 in Rust. It incorporates work
  from dav1d and uses Rust SIMD. The notice follows below.
- `rav1e` 0.8.1 (BSD-2-Clause) encodes AV1. The source also includes the
  Alliance for Open Media Patent License 1.0 in `PATENTS`.
  `nasm-rs` 0.3.2 (MIT OR Apache-2.0) builds its optional assembly.
  `ravif` 0.13.0 (BSD-3-Clause) is used for generated AVIF fixtures.

```text
Copyright © 2026, av1oxide authors
Copyright © 2018-2025, VideoLAN and dav1d authors
Copyright © 2020, Two Orioles, LLC (AVX512ICL CDEF direction search)
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR
ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
(INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

```text
BSD 2-Clause License

Copyright (c) 2017-2023, the rav1e contributors
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

* Redistributions of source code must retain the above copyright notice, this
  list of conditions and the following disclaimer.

* Redistributions in binary form must reproduce the above copyright notice,
  this list of conditions and the following disclaimer in the documentation
  and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

### JPEG XL codecs

- `jxl-codec` 0.2.1 (MIT OR Apache-2.0) is the Rust wrapper.
  `jxl-codec-sys` 0.2.1 ((MIT OR Apache-2.0) AND BSD-3-Clause AND MIT)
  builds libjxl 0.13.0 (BSD-3-Clause) with Highway (Apache-2.0 OR
  BSD-3-Clause), Brotli (MIT), and skcms (BSD-3-Clause).
- `jxl-oxide` 0.12.6 and its component crates are MIT OR Apache-2.0.
  They include `jxl-bitstream` 1.1.0, `jxl-coding` 1.0.1, `jxl-color` 0.11.0,
  `jxl-frame` 0.13.3, `jxl-grid` 0.6.2, `jxl-image` 0.13.0, `jxl-jbr` 0.2.1,
  `jxl-modular` 0.11.3, `jxl-oxide-common` 1.0.0, `jxl-render` 0.12.4,
  `jxl-threadpool` 1.0.0 and `jxl-vardct` 0.11.1.
- `brotli-decompressor` 5.0.3 (BSD-3-Clause OR MIT), `alloc-no-stdlib` 2.0.4
  (BSD-3-Clause) and `alloc-stdlib` 0.2.4 (BSD-3-Clause) support decoding.
- Build-time bindings use `bindgen` 0.73.2 (BSD-3-Clause), `clang-sys` 1.9.1
  (Apache-2.0), `cexpr` 0.6.0 (Apache-2.0 OR MIT), `nom` 7.1.3 (MIT),
  `minimal-lexical` 0.2.1 (MIT OR Apache-2.0) and `prettyplease` 0.3.0
  (MIT OR Apache-2.0).

#### libjxl

```text
Copyright (c) the JPEG XL Project Authors.
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its
   contributors may be used to endorse or promote products derived from
   this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

#### Highway (BSD option)

```text
Copyright (c) The Highway Project Authors. All rights reserved.

Redistribution and use in source and binary forms, with or without modification,
are permitted provided that the following conditions are met:

1.  Redistributions of source code must retain the above copyright notice, this
    list of conditions and the following disclaimer.

2.  Redistributions in binary form must reproduce the above copyright notice,
    this list of conditions and the following disclaimer in the documentation
    and/or other materials provided with the distribution.

3.  Neither the name of the copyright holder nor the names of its
    contributors may be used to endorse or promote products derived from
    this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

#### Brotli

```text
Copyright (c) 2009, 2010, 2013-2016 by the Brotli Authors.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.  IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
```

#### skcms

```text
// Copyright (c) 2018 Google Inc. All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are
// met:
//
//    * Redistributions of source code must retain the above copyright
// notice, this list of conditions and the following disclaimer.
//    * Redistributions in binary form must reproduce the above
// copyright notice, this list of conditions and the following disclaimer
// in the documentation and/or other materials provided with the
// distribution.
//    * Neither the name of Google Inc. nor the names of its
// contributors may be used to endorse or promote products derived from
// this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
// "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
// LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
// A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
// OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
// SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
// LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
// DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
// THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

--------------------------------------------------------------------------------
```

### WebP and TIFF codecs

- `webp` 0.3.1 (MIT OR Apache-2.0) provides safe bindings through
  `libwebp-sys` 0.9.6 (MIT), which builds Google's libwebp 1.3.1 (BSD-3-Clause) from bundled source.
  The animation encoder is called through `libwebp-sys` directly.
- `image-webp` 0.2.5 (MIT OR Apache-2.0) decodes animated WebP copies to check them.
- `tiff` 0.11.3 (MIT) decodes TIFF samples.
- `flate2` 1.1.11 (MIT OR Apache-2.0) compresses TIFF strips.

The bundled libwebp notice follows.

```text
Copyright (c) 2010, Google Inc. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

  * Redistributions of source code must retain the above copyright
    notice, this list of conditions and the following disclaimer.

  * Redistributions in binary form must reproduce the above copyright
    notice, this list of conditions and the following disclaimer in
    the documentation and/or other materials provided with the
    distribution.

  * Neither the name of Google nor the names of its contributors may
    be used to endorse or promote products derived from this software
    without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

### SVG and other added formats

Used by the formats added after 1.2.0.

- `usvg` and `resvg` 0.51.0 (Apache-2.0 OR MIT) read and render SVG, with
  `roxmltree` 0.21.3 (MIT OR Apache-2.0), `tiny-skia` and `tiny-skia-path`
  0.12.0 (BSD-3-Clause, notice below) and, for text, `fontdb` 0.24.0 (MIT),
  `harfrust` 0.16.2 (MIT) and `skrifa` 0.50.0 (MIT OR Apache-2.0).
- `resvg` applies SVG filter effects with `filtra`, `filtra_core`,
  `filtra_kernels` and `filtra_types` 0.1.1 and `fearless_simd` 1.3.0
  (Apache-2.0 OR MIT).
- `image` 0.25.10 (MIT OR Apache-2.0) decodes TGA, QOI and Netpbm, with `qoi`
  0.4.1 (MIT or Apache-2.0) for QOI.
- `gamut-av1` 0.6.0, `gamut-bitstream` 0.3.0, `gamut-color` 4.0.0,
  `gamut-core` 4.0.0 and `gamut-dsp` 3.0.0 (MIT OR Apache-2.0) code the AVIF
  alpha plane.
- `fax` 0.2.7 (MIT) codes TIFF Group 4 strips.

The tiny-skia notice follows.

```text
Copyright (c) 2011 Google Inc. All rights reserved.
Copyright (c) 2020 Yevhenii Reizner All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

  * Redistributions of source code must retain the above copyright
    notice, this list of conditions and the following disclaimer.

  * Redistributions in binary form must reproduce the above copyright
    notice, this list of conditions and the following disclaimer in
    the documentation and/or other materials provided with the
    distribution.

  * Neither the name of the copyright holder nor the names of its
    contributors may be used to endorse or promote products derived
    from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

### PNG and GIF codecs

- `oxipng` 10.2.1 (MIT) recompresses PNG image data. Its library build uses
  `libdeflater` / `libdeflate-sys` 1.27.1 (Apache-2.0), which compiles and
  statically links the bundled libdeflate C source.
- `png` 0.18.1 (MIT OR Apache-2.0) decodes PNG pixels for exact validation.
- `gif` 0.14.2 (MIT OR Apache-2.0) decodes and losslessly re-encodes GIF frames.
- `crc32fast` 1.5.6 (MIT OR Apache-2.0) verifies PNG chunk checksums.

The bundled libdeflate implementation is MIT-licensed. Its notice follows.

```text
Copyright 2016 Eric Biggers
Copyright 2024 Google LLC

Permission is hereby granted, free of charge, to any person
obtaining a copy of this software and associated documentation files
(the "Software"), to deal in the Software without restriction,
including without limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of the Software,
and to permit persons to whom the Software is furnished to do so,
subject to the following conditions:

The above copyright notice and this permission notice shall be
included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS
BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN
ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

### ssimulacra2 0.5.1 (ssimulacra2-rs)

- Used for: perceptual quality scoring (colour conversion and the reference
  implementation in tests).
- License: BSD-2-Clause, Copyright (c) 2022-2022, the rav1e contributors.
- Derived code: `crates/svelpix-codecs/src/metric.rs` is a memory-lean
  restructuring of the crate's scoring (blur constants, SSIM and edge maps,
  downscale and weights are copied from it) and carries the same notice.
  Binary distributions must include the BSD-2-Clause license text and this
  copyright line.

### yuvxyb 0.4.2 and yuvxyb-math 0.1.1

- Used for: colour conversion, through ssimulacra2.
- License: MIT, Copyright (c) 2022 Josh Holmer.
- Derived code: the XYB conversion and cube root in
  `crates/svelpix-codecs/src/metric/kernels.rs`. The cube root is a port of
  FreeBSD's `cbrtf`, Copyright (C) 1993 by Sun Microsystems, Inc.; its
  permission notice is kept in that file.

### butteraugli 0.10.0

- Used for: the informational secondary metric in validation reports
  (never decides a result).
- Provenance: a pure-Rust port of the libjxl Butteraugli metric, published
  by Imazen; no C code.
- License: BSD-3-Clause, Copyright (c) the JPEG XL Project Authors. Binary
  distributions must include the BSD-3-Clause license text (the crate's
  `LICENSE`) and this copyright line.

### tracing 0.1.45, tracing-subscriber 0.3.24, notify 9.0.1

- Used for: diagnostic logging (`--verbose`, `SVELPIX_LOG`) and folder
  watching (`svelpix watch`; the desktop app already used `notify`).
- Licenses: MIT (tracing, tracing-subscriber); CC0-1.0 (notify). No attribution text is required beyond the generated inventory.

### turbojpeg 1.6.0 / turbojpeg-sys 1.2.0 (Rust bindings)

- License: MIT OR Unlicense (bindings only; see libjpeg-turbo above for the
  native library).

### GPUI (gpui-kit 1.1.0, gpui 0.3.0, gpui-base 1.1.0, gpui-component 1.1.0)

- Used for: the desktop UI.
- License: Apache-2.0. `gpui` and `gpui_platform` are the GPUI crates
  published from the Zed repository. Only the Apache-2.0 GPUI crates are used; no
  GPL-licensed Zed application code is included. See
  [ADR 0002](docs/adr/0002-gpui-distribution.md).
- `gpui-kit-assets` 1.1.0 (Apache-2.0) bundles the Lucide icons listed
  below. It ships no fonts.

### Lucide icons 1.43.0 (bundled through gpui-kit-assets 1.1.0)

- Used for: every icon in the desktop UI. `svelpix-desktop` embeds only
  gpui-kit's default component icons and the few extra icons the app uses
  (`crates/svelpix-desktop/src/assets.rs`), not the whole catalog.
- License: ISC; the icons derived from the Feather project are under MIT.
  Source: `LICENSE-LUCIDE` in the `gpui-kit-assets` crate.

```text
ISC License

Copyright (c) 2026 Lucide Icons and Contributors

Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
```

Icons derived from Feather (the list is in `LICENSE-LUCIDE`):

```text
The MIT License (MIT)

Copyright (c) 2013-present Cole Bemis

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

### Model Context Protocol SDK (rmcp 3.17.0)

- License: Apache-2.0.

### SQLite 3.55.0 (statically linked through rusqlite 0.44.0 / libsqlite3-sys 0.41.0)

- SQLite is in the public domain (the source carries the SQLite blessing
  instead of a license). No attribution is required; it is listed here for
  completeness.
- `rusqlite` and `libsqlite3-sys`: MIT.

### trash 5.4.2

The desktop uses this crate to send verified copies to the system trash.

```text
Copyright 2019 Artúr Barnabás Kovács

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
associated documentation files (the "Software"), to deal in the Software without restriction,
including without limitation the rights to use, copy, modify, merge, publish, distribute,
sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT
NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT
OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```

### Update check: ureq, rustls and ring

The update checker (`svelpix-update`) talks HTTPS to the GitHub releases API
with these crates. Certificates are checked by the operating system's verifier
(`rustls-platform-verifier`).

- `ureq` 3.6.0: MIT OR Apache-2.0.
- `rustls` 0.23.49: Apache-2.0 OR ISC OR MIT.
- `rustls-platform-verifier` 0.7.1: MIT OR Apache-2.0.
- `rustls-webpki` 0.103.17 (ISC-style, notice below; files under
  `third-party/chromium` carry the Chromium BSD-3-Clause license).
- `ring` 0.17.14: ISC-style for its own code (notice below); code taken from
  BoringSSL is under Apache-2.0, with the Go Authors and Chromium BSD-style
  notices in the crate's `LICENSE-BoringSSL`.

```text
ring: Copyright 2015-2025 Brian Smith.
rustls-webpki: Copyright 2015 Brian Smith.

Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY
SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN ACTION
OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF OR IN
CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
```

### Linux and macOS builds

Compared with Windows, the Linux build adds about 130 crates and the macOS
build about 20. Almost all are MIT and/or Apache-2.0 (`tiny-keccak` is
CC0-1.0). Three Linux-only crates are ISC-licensed and need their notice:

- `inotify` 0.11.5 and `inotify-sys` 0.1.8: Copyright (c) Hanno Braun and
  contributors.
- `libloading` 0.8.9: Copyright © 2015, Simonas Kazlauskas.

```text
Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY
SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN ACTION
OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF OR IN
CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
```

The AppImage also bundles `libxkbcommon`, `libxkbcommon-x11` (MIT-style) and
`libxcb-xkb` (X11/MIT), each with its Debian `copyright` file, and the
AppImage type2 runtime (MIT) with its license, under
`usr/share/doc/svelpix/`. The deb, rpm and Arch packages link these and the
rest of the windowing stack from the system instead.

## Reviewed license exceptions

These come from `cargo deny check licenses` and are recorded in `deny.toml`.

| Crate | License | Where it is used | Decision |
| --- | --- | --- | --- |
| `jpeg-encoder` 0.7.1 | IJG (in combination) | Encoder, all targets | Allowed; attribution above |
| `option-ext` 0.2.0 | MPL-2.0 | Via `directories` → `dirs-sys`, all targets | Allowed: unmodified, file-level copyleft only. Source is available from crates.io |
| `dwrote` 0.11.5 | MPL-2.0 | GPUI text stack; not linked on Windows MSVC in the current build | Allowed for the same reason; re-check per target |
| `cbindgen` 0.28.0 | MPL-2.0 | Build-time tool in the GPUI tree on non-Windows targets; not shipped | Allowed (build tool) |
| `self_cell` 1.3.0 | `Apache-2.0 OR GPL-2.0-only` | GPUI dependency | Used under Apache-2.0 |
| `r-efi` | `MIT OR Apache-2.0 OR LGPL-2.1-or-later` | UEFI targets only | Used under MIT/Apache-2.0; not linked on Windows |
| `webpki-root-certs` | CDLA-Permissive-2.0 | Via `rustls-platform-verifier` on wasm32 only; not shipped | Allowed (no shipped target links it) |

## Fonts, icons and test data

- The desktop app uses the system UI font and the Lucide icons bundled with
  `gpui-kit-assets` (see above). The app icon comes from the project's
  original SVG.
- Test images are generated at runtime from code (see
  [docs/TESTING.md](docs/TESTING.md)). No third-party photographs are
  committed.

## Full Cargo inventory

Regenerate the per-crate list (all license families and versions) with:

```powershell
cargo deny list -l license -f human
```

At this audit the graph contained these license families: 0BSD, Apache-2.0,
Apache-2.0 WITH LLVM-exception, BSD-2-Clause, BSD-3-Clause, BSL-1.0, CC0-1.0,
IJG, ISC, MIT, MIT-0, MPL-2.0, Unicode-3.0, Unlicense and Zlib. GPL-2.0-only
and LGPL-2.1-or-later appear only as alternatives in dual- or tri-licensed
crates. The graph covers every platform that GPUI supports, so it lists more
crates than a Windows build links.

The Windows portable ZIPs carry a CycloneDX SBOM (`sbom.cdx.json`; see
[docs/RELEASING.md](docs/RELEASING.md#sbom)).

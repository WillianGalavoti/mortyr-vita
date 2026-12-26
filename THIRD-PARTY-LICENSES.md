# Third-party licences

The source code of this project is licensed under the **GNU General Public License, version 3 or
later** ([LICENSE](LICENSE)). It uses the third-party work listed here. All of it can be combined
with GPL-3.0 code. Full licence texts are in [`licenses/`](licenses), and they ship inside the VPK
and the PC zip.

The rights to the game *Mortyr 2093-1944* belong to their owners. No game data or artwork is
included, and the licence of this project gives no rights to the game.

## Code included in this repository

| what | where | origin and licence |
|---|---|---|
| Indeo 3 / Indeo 5 constant tables | `mortyr-formats/src/indeo_tables.rs`, used by `indeo3.rs` and `indeo5.rs` | [FFmpeg](https://ffmpeg.org) (`libavcodec/indeo3data.h`, `indeo5data.h`, `ivi.c`), Copyright (c) 2009-2011 Maxim Poliakovski, LGPL-2.1-or-later. Converted to Rust and rearranged in 2026. [`LGPL-2.1.txt`](licenses/LGPL-2.1.txt) |
| 5x7 debug font | `mortyr-engine/src/text.rs` | "glcdfont" from [Adafruit GFX](https://github.com/adafruit/Adafruit-GFX-Library), Copyright (c) 2012 Adafruit Industries, BSD, six glyphs changed. [`Adafruit-GFX.txt`](licenses/Adafruit-GFX.txt) |

The three images in `mortyr-pc/vita/sce_sys` are drawn by `mortyr-pc/vita-imagens.py`. Their text
uses the font built into Pillow (Aileron, CC0).

## Rust crates (PC and Vita)

Copyright notices: [`rust-crates.txt`](licenses/rust-crates.txt). Apache text: [`Apache-2.0.txt`](licenses/Apache-2.0.txt).

| crate | licence |
|---|---|
| sdl2 0.37.0, simd-adler32 0.3.10 | MIT |
| sdl2-sys 0.37.0 | MIT and zlib |
| gl 0.14.0 | Apache-2.0 |
| zlib-rs 0.6.10 | zlib |
| adler2 2.0.1 | 0BSD or MIT or Apache-2.0 |
| miniz_oxide 0.8.9 and 0.9.1 | MIT or zlib or Apache-2.0 |
| bitflags 1.3.2, cfg-if 1.0.5, crc32fast 1.5.6, fdeflate 0.3.7, flate2 1.1.11, lazy_static 1.5.1, libc 0.2.191, png 0.17.16 | MIT or Apache-2.0 |
| build time only: gl_generator 0.14.0, khronos_api 3.1.0 (Apache-2.0), log 0.4.35 (MIT or Apache-2.0), version-compare 0.1.1, xml-rs 0.8.29 (MIT) | |

The Rust standard library is MIT or Apache-2.0, with a few other permissive parts. The packages
carry its own notice file as `licenses/rust-std.html`.

## PC package

| component | licence |
|---|---|
| [SDL 2.32.10](https://github.com/libsdl-org/SDL/releases/tag/release-2.32.10) (`SDL2.dll`, unmodified) | zlib, [`SDL2.txt`](licenses/SDL2.txt) |

## PS Vita package (statically linked)

The exact versions are given so that the corresponding source can be fetched. None of them was modified.

| component | source | licence |
|---|---|---|
| vitaGL | [commit 3dddc43e](https://github.com/Rinnegatamante/vitaGL/tree/3dddc43eff782a7ae7cc4b26498aba58fcf875c2) | LGPL-3.0-or-later, [`LGPL-3.0.txt`](licenses/LGPL-3.0.txt); bundled parts in [`vitaGL-bundled.txt`](licenses/vitaGL-bundled.txt) |
| vitaShaRK | [v1.5](https://github.com/Rinnegatamante/vitaShaRK/tree/v.1.5) | LGPL-3.0, [`LGPL-3.0.txt`](licenses/LGPL-3.0.txt) |
| SceShaccCgExt | [v1.0.1](https://github.com/bythos14/SceShaccCgExt/tree/v1.0.1) | LGPL-2.1, [`LGPL-2.1.txt`](licenses/LGPL-2.1.txt) |
| math-neon | [commit 0faab814](https://github.com/Rinnegatamante/math-neon/tree/0faab814782c071ff4015527f1ca955ab1ccc470) | MIT, [`math-neon.txt`](licenses/math-neon.txt) |
| taiHEN (stubs) | [v0.11](https://github.com/yifanlu/taiHEN/tree/v0.11) | MIT, [`taiHEN.txt`](licenses/taiHEN.txt) |
| SDL 2.24 for Vita with vitaGL | [Northfear/SDL f99bb638](https://github.com/Northfear/SDL/tree/f99bb638f7eb256fa812e9da15d4e295a170640c) | zlib, [`SDL2-vita.txt`](licenses/SDL2-vita.txt) |
| VitaSDK: vita-headers (stubs) | [c00157c2](https://github.com/vitasdk/vita-headers/tree/c00157c2abd6dfa05c126e7f2f4efb29e8431ba6) | MIT, [`vita-headers.txt`](licenses/vita-headers.txt) |
| VitaSDK: newlib and libgloss | [ae1fd167](https://github.com/vitasdk/newlib/tree/ae1fd167f9d08119b27186d7f8ec37a05ed54671) | BSD-style and others, [`newlib.txt`](licenses/newlib.txt), [`libgloss.txt`](licenses/libgloss.txt) |
| VitaSDK: pthread-embedded | [808fe17c](https://github.com/vitasdk/pthread-embedded/tree/808fe17c06a133f8f97f9dc5b0f56b1c7d96c766) | LGPL-2.1 and MIT, [`pthread-embedded.txt`](licenses/pthread-embedded.txt), [`LGPL-2.1.txt`](licenses/LGPL-2.1.txt) |
| libgcc, libstdc++ | [GCC](https://gcc.gnu.org), as built by VitaSDK | GPL-3.0-or-later with the GCC Runtime Library Exception, [`GCC-Runtime-Library-Exception.txt`](licenses/GCC-Runtime-Library-Exception.txt) |

`libshacccg.suprx`, the shader compiler that vitaGL loads at run time, is proprietary Sony
software. It is **not** included and not linked: each user supplies it.

# What is built into cogitata for Linux

cogitata itself is free software under the GNU General Public License, version 3 or later (`LICENSE`).
This file names what of other people's work is part of the program for Linux, built with both of
its front ends, and gives the notices their licences ask for.

Written by `packaging/third-party.py`; not changed by hand.

## Libraries

90 Rust crates are part of the program. Where a crate offers several licences, the
one in the third column is the one it is used under here. All of them allow the whole to be
given on under the GNU General Public License, version 3 or later.

| Crate | Offered under | Used under | Copyright |
|---|---|---|---|
| [ab_glyph](https://github.com/alexheretic/ab-glyph) 0.2.32 | Apache-2.0 | Apache-2.0 | by Alex Butler |
| [ab_glyph_rasterizer](https://github.com/alexheretic/ab-glyph) 0.1.10 | Apache-2.0 | Apache-2.0 | by Alex Butler |
| [adler2](https://github.com/oyvindln/adler2) 2.0.1 | 0BSD OR MIT OR Apache-2.0 | MIT | Copyright (C) Jonas Schievink <jonasschievink@gmail.com> |
| [ahash](https://github.com/tkaitchuck/ahash) 0.8.12 | MIT OR Apache-2.0 | MIT | Copyright (c) 2018 Tom Kaitchuck |
| [arrayref](https://github.com/droundy/arrayref) 0.3.9 | BSD-2-Clause | BSD-2-Clause | Copyright (c) 2015 David Roundy <roundyd@physics.oregonstate.edu> |
| [arrayvec](https://github.com/bluss/arrayvec) 0.7.8 | MIT OR Apache-2.0 | MIT | Copyright (c) Ulrik Sverdrup "bluss" 2015-2023 |
| [as-raw-xcb-connection](https://github.com/psychon/as-raw-xcb-connection) 1.0.1 | MIT OR Apache-2.0 | MIT | Copyright 2019 as-raw-xcb-connection Contributers |
| [bitflags](https://github.com/bitflags/bitflags) 2.13.2 | MIT OR Apache-2.0 | MIT | Copyright (c) 2014 The Rust Project Developers |
| [bytemuck](https://github.com/Lokathor/bytemuck) 1.25.2 | Zlib OR Apache-2.0 OR MIT | MIT | Copyright (c) 2019 Daniel "Lokathor" Gee; Copyright (c) 2019 Daniel "Lokathor" Gee |
| [byteorder-lite](https://github.com/image-rs/byteorder-lite) 0.1.0 | Unlicense OR MIT | MIT | Copyright (c) 2015 Andrew Gallant |
| [calloop](https://github.com/Smithay/calloop) 0.13.0 | MIT | MIT | Copyright (c) 2018 Victor Berger |
| [calloop-wayland-source](https://github.com/smithay/calloop-wayland-source) 0.3.0 | MIT | MIT | Copyright (c) 2023 Kirill Chibisov |
| [cfg-if](https://github.com/rust-lang/cfg-if) 1.0.5 | MIT OR Apache-2.0 | MIT | Copyright (c) 2014 Alex Crichton |
| [color_quant](https://github.com/image-rs/color_quant.git) 1.1.0 | MIT | MIT | Copyright (c) 2016 PistonDevelopers |
| [crc32fast](https://github.com/srijs/rust-crc32fast) 1.5.5 | MIT OR Apache-2.0 | MIT | Copyright (c) 2018 Sam Rijs, Alex Crichton and contributors |
| [ctor](https://github.com/mmastrac/rust-ctor) 0.10.1 | Apache-2.0 OR MIT | MIT | by Matt Mastracci |
| [cursor-icon](https://github.com/rust-windowing/cursor-icon) 1.2.0 | MIT OR Apache-2.0 OR Zlib | MIT | Copyright 2023 Kirill Chibisov; Copyright (c) 2023 Kirill Chibisov |
| [dlib](https://github.com/elinorbgr/dlib) 0.5.3 | MIT | MIT | Copyright (c) 2015 Victor Berger |
| [downcast-rs](https://github.com/marcianx/downcast-rs) 1.2.1 | MIT/Apache-2.0 | MIT | Copyright (c) 2020 Ashish Myles and contributors |
| [dpi](https://github.com/rust-windowing/winit) 0.1.2 | Apache-2.0 AND MIT | Apache-2.0 and MIT | Copyright (c) 2018 Jorge Aparicio; copyright:; Copyright © 2005-2020 Rich Felker, et al; Copyright © 1993,2004 Sun Microsystems or |
| [drm](https://github.com/Smithay/drm-rs) 0.14.1 | MIT | MIT | by Tyler Slabinski, Victoria Brekenfeld |
| [drm-ffi](https://github.com/Smithay/drm-rs) 0.9.1 | MIT | MIT | by Tyler Slabinski |
| [drm-fourcc](https://github.com/danielzfranklin/drm-fourcc-rs) 2.2.0 | MIT | MIT | by Daniel Franklin |
| [drm-sys](https://github.com/Smithay/drm-rs) 0.8.1 | MIT | MIT | by Tyler Slabinski |
| [fastrand](https://github.com/smol-rs/fastrand) 2.5.0 | Apache-2.0 OR MIT | MIT | by Stjepan Glavina |
| [fdeflate](https://github.com/image-rs/fdeflate) 0.3.7 | MIT OR Apache-2.0 | MIT | by The image-rs Developers |
| [flate2](https://github.com/rust-lang/flate2-rs) 1.1.11 | MIT OR Apache-2.0 | MIT | Copyright (c) 2014-2026 Alex Crichton |
| [gethostname](https://codeberg.org/swsnr/gethostname.rs.git) 1.1.0 | Apache-2.0 | Apache-2.0 | by Sebastian Wiesner |
| [getrandom](https://github.com/rust-random/getrandom) 0.3.4 | MIT OR Apache-2.0 | MIT | Copyright (c) 2018-2025 The rust-random Project Developers; Copyright (c) 2014 The Rust Project Developers |
| [gif](https://github.com/image-rs/image-gif) 0.14.2 | MIT OR Apache-2.0 | MIT | Copyright (c) 2015 nwin |
| [image](https://github.com/image-rs/image) 0.25.10 | MIT OR Apache-2.0 | MIT | by The image-rs Developers |
| [image-webp](https://github.com/image-rs/image-webp) 0.2.4 | MIT OR Apache-2.0 | MIT | by the authors of image-webp |
| [jpeg-decoder](https://github.com/image-rs/jpeg-decoder) 0.3.2 | MIT OR Apache-2.0 | MIT | Copyright (c) 2016 The jpeg-decoder Developers |
| [libc](https://github.com/rust-lang/libc) 0.2.191 | MIT OR Apache-2.0 | MIT | Copyright (c) The Rust Project Developers |
| [libloading](https://github.com/nagisa/rust_libloading/) 0.8.9 | ISC | ISC | Copyright © 2015, Simonas Kazlauskas |
| [linux-raw-sys](https://github.com/sunfishcode/linux-raw-sys) 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | MIT | by Dan Gohman |
| [linux-raw-sys](https://github.com/sunfishcode/linux-raw-sys) 0.4.15 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | MIT | by Dan Gohman |
| [linux-raw-sys](https://github.com/sunfishcode/linux-raw-sys) 0.9.4 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | MIT | by Dan Gohman |
| [log](https://github.com/rust-lang/log) 0.4.35 | MIT OR Apache-2.0 | MIT | Copyright (c) 2014 The Rust Project Developers |
| [memmap2](https://github.com/RazrFalcon/memmap2-rs) 0.9.12 | MIT OR Apache-2.0 | MIT | Copyright [2015] [Dan Burkert]; Copyright (c) 2020 Yevhenii Reizner; Copyright (c) 2015 Dan Burkert |
| [miniz_oxide](https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide) 0.8.9 | MIT OR Zlib OR Apache-2.0 | MIT | Copyright 2013-2014 RAD Game Tools and Valve Software; Copyright 2010-2014 Rich Geldreich and Tenacious Software LLC; Copyright (c) 2017 Frommi; Copyright (c) 2017-2024 oyvindln |
| [miniz_oxide](https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide) 0.9.1 | MIT OR Zlib OR Apache-2.0 | MIT | Copyright 2013-2014 RAD Game Tools and Valve Software; Copyright 2010-2014 Rich Geldreich and Tenacious Software LLC; Copyright (c) 2017 Frommi; Copyright (c) 2017-2024 oyvindln |
| [moxcms](https://github.com/awxkee/moxcms.git) 0.8.1 | BSD-3-Clause OR Apache-2.0 | Apache-2.0 | Copyright 2024 Radzivon Bartoshyk; Copyright (c) Radzivon Bartoshyk. All rights reserved |
| [num-traits](https://github.com/rust-num/num-traits) 0.2.19 | MIT OR Apache-2.0 | MIT | Copyright (c) 2014 The Rust Project Developers |
| [once_cell](https://github.com/matklad/once_cell) 1.21.4 | MIT OR Apache-2.0 | MIT | by Aleksey Kladov |
| [owned_ttf_parser](https://github.com/alexheretic/owned-ttf-parser) 0.25.1 | Apache-2.0 | Apache-2.0 | by Alex Butler |
| [percent-encoding](https://github.com/servo/rust-url/) 2.3.2 | MIT OR Apache-2.0 | MIT | Copyright (c) 2013-2025 The rust-url developers |
| [pin-project-lite](https://github.com/taiki-e/pin-project-lite) 0.2.18 | Apache-2.0 OR MIT | MIT | by the authors of pin-project-lite |
| [png](https://github.com/image-rs/image-png) 0.18.1 | MIT OR Apache-2.0 | MIT | Copyright (c) 2015 nwin |
| [polling](https://github.com/smol-rs/polling) 3.11.0 | Apache-2.0 OR MIT | MIT | by Stjepan Glavina, John Nunley |
| [pxfm](https://github.com/awxkee/pxfm) 0.1.30 | BSD-3-Clause OR Apache-2.0 | Apache-2.0 | Copyright 2024 Radzivon Bartoshyk; Copyright (c) Radzivon Bartoshyk. All rights reserved |
| [quick-error](http://github.com/tailhook/quick-error) 2.0.1 | MIT/Apache-2.0 | MIT | Copyright (c) 2015 The quick-error Developers |
| [raw-window-handle](https://github.com/rust-windowing/raw-window-handle) 0.6.2 | MIT OR Apache-2.0 OR Zlib | MIT | Copyright (c) 2019 Osspial; Copyright (c) 2020 Osspial |
| [rustix](https://github.com/bytecodealliance/rustix) 0.38.44 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | MIT | by Dan Gohman, Jakub Konka |
| [rustix](https://github.com/bytecodealliance/rustix) 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | MIT | by Dan Gohman, Jakub Konka |
| [scoped-tls](https://github.com/alexcrichton/scoped-tls) 1.0.1 | MIT/Apache-2.0 | MIT | Copyright (c) 2014 Alex Crichton |
| [sctk-adwaita](https://github.com/PolyMeilex/sctk-adwaita) 0.10.1 | MIT | MIT | Copyright (c) 2022 Bartłomiej Maryńczak |
| [simd-adler32](https://github.com/mcountryman/simd-adler32) 0.3.10 | MIT | MIT | Copyright (c) [2021] [Marvin Countryman] |
| [slab](https://github.com/tokio-rs/slab) 0.4.12 | MIT | MIT | Copyright (c) 2019 Carl Lerche |
| [smallvec](https://github.com/smallvec/smallvec) 1.16.6 | MIT OR Apache-2.0 | MIT | Copyright (c) 2018 The Servo Project Developers |
| [smithay-client-toolkit](https://github.com/smithay/client-toolkit) 0.19.2 | MIT | MIT | Copyright (c) 2018 Victor Berger |
| [smol_str](https://github.com/rust-analyzer/smol_str) 0.2.2 | MIT OR Apache-2.0 | MIT | by Aleksey Kladov |
| [softbuffer](https://github.com/rust-windowing/softbuffer) 0.4.8 | MIT OR Apache-2.0 | MIT | Copyright 2022 Kirill Chibisov |
| [strict-num](https://github.com/RazrFalcon/strict-num) 0.1.1 | MIT | MIT | Copyright (c) 2022 Yevhenii Reizner |
| [thiserror](https://github.com/dtolnay/thiserror) 1.0.69 | MIT OR Apache-2.0 | MIT | by David Tolnay |
| [tiny-skia](https://github.com/RazrFalcon/tiny-skia) 0.11.4 | BSD-3-Clause | BSD-3-Clause | Copyright (c) 2011 Google Inc. All rights reserved; Copyright (c) 2020 Yevhenii Reizner All rights reserved |
| [tiny-skia-path](https://github.com/RazrFalcon/tiny-skia/tree/master/path) 0.11.4 | BSD-3-Clause | BSD-3-Clause | Copyright (c) 2011 Google Inc. All rights reserved; Copyright (c) 2020 Yevhenii Reizner All rights reserved |
| [tiny-xlib](https://github.com/rust-windowing/tiny-xlib) 0.2.5 | MIT OR Apache-2.0 OR Zlib | MIT | Copyright (c) 2023 John Nunley |
| [tracing](https://github.com/tokio-rs/tracing) 0.1.44 | MIT | MIT | Copyright (c) 2019 Tokio Contributors |
| [tracing-core](https://github.com/tokio-rs/tracing) 0.1.36 | MIT | MIT | Copyright (c) 2019 Tokio Contributors |
| [ttf-parser](https://github.com/harfbuzz/ttf-parser) 0.25.1 | MIT OR Apache-2.0 | MIT | Copyright (c) 2018 Yevhenii Reizner |
| [wayland-backend](https://github.com/smithay/wayland-rs) 0.3.17 | MIT | MIT | Copyright (c) 2015 Elinor Berger |
| [wayland-client](https://github.com/smithay/wayland-rs) 0.31.15 | MIT | MIT | Copyright (c) 2015 Elinor Berger |
| [wayland-csd-frame](https://github.com/rust-windowing/wayland-csd-frame) 0.3.0 | MIT | MIT | Copyright (c) 2023 Kirill Chibisov |
| [wayland-cursor](https://github.com/smithay/wayland-rs) 0.31.14 | MIT | MIT | Copyright (c) 2015 Elinor Berger |
| [wayland-protocols](https://github.com/smithay/wayland-rs) 0.32.13 | MIT | MIT | Copyright (c) 2015 Elinor Berger |
| [wayland-protocols-plasma](https://github.com/smithay/wayland-rs) 0.3.12 | MIT | MIT | Copyright (c) 2015 Elinor Berger |
| [wayland-protocols-wlr](https://github.com/smithay/wayland-rs) 0.3.12 | MIT | MIT | Copyright (c) 2015 Elinor Berger |
| [wayland-sys](https://github.com/smithay/wayland-rs) 0.31.11 | MIT | MIT | Copyright (c) 2015 Elinor Berger |
| [weezl](https://github.com/image-rs/weezl) 0.1.12 | MIT OR Apache-2.0 | MIT | Copyright (c) HeroicKatora 2020 |
| [winit](https://github.com/rust-windowing/winit) 0.30.13 | Apache-2.0 | Apache-2.0 | by The winit contributors, Pierre Krieger |
| [x11-dl](https://github.com/AltF02/x11-rs.git) 2.21.0 | MIT | MIT | by daggerbot, Erle Pereira, AltF02 |
| [x11rb](https://github.com/psychon/x11rb) 0.13.2 | MIT OR Apache-2.0 | MIT | Copyright 2019 x11rb Contributers |
| [x11rb-protocol](https://github.com/psychon/x11rb) 0.13.2 | MIT OR Apache-2.0 | MIT | Copyright 2019 x11rb Contributers |
| [xcursor](https://github.com/esposm03/xcursor-rs) 0.3.11 | MIT | MIT | Copyright (c) 2020 Samuele Esposito |
| [xkbcommon-dl](https://github.com/rust-windowing/xkbcommon-dl) 0.4.2 | MIT | MIT | Copyright (c) 2023 Kirill Chibisov |
| [xkeysym](https://github.com/notgull/xkeysym) 0.2.1 | MIT OR Apache-2.0 OR Zlib | MIT | Copyright 2022-2023 John Nunley; Copyright (c) 2022-2023 John Nunley |
| [zerocopy](https://github.com/google/zerocopy) 0.8.64 | BSD-2-Clause OR Apache-2.0 OR MIT | MIT | Copyright 2023 The Fuchsia Authors; Copyright 2019 The Fuchsia Authors |
| [zune-core](https://github.com/etemesi254/zune-image) 0.5.3 | MIT OR Apache-2.0 OR Zlib | MIT | Copyright (c) zune-image developers |
| [zune-jpeg](https://github.com/etemesi254/zune-image/tree/dev/crates/zune-jpeg) 0.5.15 | MIT OR Apache-2.0 OR Zlib | MIT | Copyright (c) zune-image developers |

## Data

- Hyphenation patterns for English (American and British), German and French, from the hyph-utf8 package of the TeX project, unchanged. Their notices and licences are in `crates/hyphen/patterns/LICENCES.txt`.
- The fonts Noto Serif (regular, bold, italic, bold italic), when the program is built with its own fonts: SIL Open Font License 1.1, `crates/bundled-fonts/fonts/OFL.txt`.

## The licences

### MIT

For every crate used under it, with the copyright lines of the table above:

```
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

### Apache-2.0

For ab_glyph, ab_glyph_rasterizer, dpi, gethostname, moxcms, owned_ttf_parser, pxfm, winit:

```
Apache License
                           Version 2.0, January 2004
                        http://www.apache.org/licenses/

   TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION

   1. Definitions.

      "License" shall mean the terms and conditions for use, reproduction,
      and distribution as defined by Sections 1 through 9 of this document.

      "Licensor" shall mean the copyright owner or entity authorized by
      the copyright owner that is granting the License.

      "Legal Entity" shall mean the union of the acting entity and all
      other entities that control, are controlled by, or are under common
      control with that entity. For the purposes of this definition,
      "control" means (i) the power, direct or indirect, to cause the
      direction or management of such entity, whether by contract or
      otherwise, or (ii) ownership of fifty percent (50%) or more of the
      outstanding shares, or (iii) beneficial ownership of such entity.

      "You" (or "Your") shall mean an individual or Legal Entity
      exercising permissions granted by this License.

      "Source" form shall mean the preferred form for making modifications,
      including but not limited to software source code, documentation
      source, and configuration files.

      "Object" form shall mean any form resulting from mechanical
      transformation or translation of a Source form, including but
      not limited to compiled object code, generated documentation,
      and conversions to other media types.

      "Work" shall mean the work of authorship, whether in Source or
      Object form, made available under the License, as indicated by a
      copyright notice that is included in or attached to the work
      (an example is provided in the Appendix below).

      "Derivative Works" shall mean any work, whether in Source or Object
      form, that is based on (or derived from) the Work and for which the
      editorial revisions, annotations, elaborations, or other modifications
      represent, as a whole, an original work of authorship. For the purposes
      of this License, Derivative Works shall not include works that remain
      separable from, or merely link (or bind by name) to the interfaces of,
      the Work and Derivative Works thereof.

      "Contribution" shall mean any work of authorship, including
      the original version of the Work and any modifications or additions
      to that Work or Derivative Works thereof, that is intentionally
      submitted to Licensor for inclusion in the Work by the copyright owner
      or by an individual or Legal Entity authorized to submit on behalf of
      the copyright owner. For the purposes of this definition, "submitted"
      means any form of electronic, verbal, or written communication sent
      to the Licensor or its representatives, including but not limited to
      communication on electronic mailing lists, source code control systems,
      and issue tracking systems that are managed by, or on behalf of, the
      Licensor for the purpose of discussing and improving the Work, but
      excluding communication that is conspicuously marked or otherwise
      designated in writing by the copyright owner as "Not a Contribution."

      "Contributor" shall mean Licensor and any individual or Legal Entity
      on behalf of whom a Contribution has been received by Licensor and
      subsequently incorporated within the Work.

   2. Grant of Copyright License. Subject to the terms and conditions of
      this License, each Contributor hereby grants to You a perpetual,
      worldwide, non-exclusive, no-charge, royalty-free, irrevocable
      copyright license to reproduce, prepare Derivative Works of,
      publicly display, publicly perform, sublicense, and distribute the
      Work and such Derivative Works in Source or Object form.

   3. Grant of Patent License. Subject to the terms and conditions of
      this License, each Contributor hereby grants to You a perpetual,
      worldwide, non-exclusive, no-charge, royalty-free, irrevocable
      (except as stated in this section) patent license to make, have made,
      use, offer to sell, sell, import, and otherwise transfer the Work,
      where such license applies only to those patent claims licensable
      by such Contributor that are necessarily infringed by their
      Contribution(s) alone or by combination of their Contribution(s)
      with the Work to which such Contribution(s) was submitted. If You
      institute patent litigation against any entity (including a
      cross-claim or counterclaim in a lawsuit) alleging that the Work
      or a Contribution incorporated within the Work constitutes direct
      or contributory patent infringement, then any patent licenses
      granted to You under this License for that Work shall terminate
      as of the date such litigation is filed.

   4. Redistribution. You may reproduce and distribute copies of the
      Work or Derivative Works thereof in any medium, with or without
      modifications, and in Source or Object form, provided that You
      meet the following conditions:

      (a) You must give any other recipients of the Work or
          Derivative Works a copy of this License; and

      (b) You must cause any modified files to carry prominent notices
          stating that You changed the files; and

      (c) You must retain, in the Source form of any Derivative Works
          that You distribute, all copyright, patent, trademark, and
          attribution notices from the Source form of the Work,
          excluding those notices that do not pertain to any part of
          the Derivative Works; and

      (d) If the Work includes a "NOTICE" text file as part of its
          distribution, then any Derivative Works that You distribute must
          include a readable copy of the attribution notices contained
          within such NOTICE file, excluding those notices that do not
          pertain to any part of the Derivative Works, in at least one
          of the following places: within a NOTICE text file distributed
          as part of the Derivative Works; within the Source form or
          documentation, if provided along with the Derivative Works; or,
          within a display generated by the Derivative Works, if and
          wherever such third-party notices normally appear. The contents
          of the NOTICE file are for informational purposes only and
          do not modify the License. You may add Your own attribution
          notices within Derivative Works that You distribute, alongside
          or as an addendum to the NOTICE text from the Work, provided
          that such additional attribution notices cannot be construed
          as modifying the License.

      You may add Your own copyright statement to Your modifications and
      may provide additional or different license terms and conditions
      for use, reproduction, or distribution of Your modifications, or
      for any such Derivative Works as a whole, provided Your use,
      reproduction, and distribution of the Work otherwise complies with
      the conditions stated in this License.

   5. Submission of Contributions. Unless You explicitly state otherwise,
      any Contribution intentionally submitted for inclusion in the Work
      by You to the Licensor shall be under the terms and conditions of
      this License, without any additional terms or conditions.
      Notwithstanding the above, nothing herein shall supersede or modify
      the terms of any separate license agreement you may have executed
      with Licensor regarding such Contributions.

   6. Trademarks. This License does not grant permission to use the trade
      names, trademarks, service marks, or product names of the Licensor,
      except as required for reasonable and customary use in describing the
      origin of the Work and reproducing the content of the NOTICE file.

   7. Disclaimer of Warranty. Unless required by applicable law or
      agreed to in writing, Licensor provides the Work (and each
      Contributor provides its Contributions) on an "AS IS" BASIS,
      WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or
      implied, including, without limitation, any warranties or conditions
      of TITLE, NON-INFRINGEMENT, MERCHANTABILITY, or FITNESS FOR A
      PARTICULAR PURPOSE. You are solely responsible for determining the
      appropriateness of using or redistributing the Work and assume any
      risks associated with Your exercise of permissions under this License.

   8. Limitation of Liability. In no event and under no legal theory,
      whether in tort (including negligence), contract, or otherwise,
      unless required by applicable law (such as deliberate and grossly
      negligent acts) or agreed to in writing, shall any Contributor be
      liable to You for damages, including any direct, indirect, special,
      incidental, or consequential damages of any character arising as a
      result of this License or out of the use or inability to use the
      Work (including but not limited to damages for loss of goodwill,
      work stoppage, computer failure or malfunction, or any and all
      other commercial damages or losses), even if such Contributor
      has been advised of the possibility of such damages.

   9. Accepting Warranty or Additional Liability. While redistributing
      the Work or Derivative Works thereof, You may choose to offer,
      and charge a fee for, acceptance of support, warranty, indemnity,
      or other liability obligations and/or rights consistent with this
      License. However, in accepting such obligations, You may act only
      on Your own behalf and on Your sole responsibility, not on behalf
      of any other Contributor, and only if You agree to indemnify,
      defend, and hold each Contributor harmless for any liability
      incurred by, or claims asserted against, such Contributor by reason
      of your accepting any such warranty or additional liability.

   END OF TERMS AND CONDITIONS
```

### BSD-2-Clause, as arrayref has it

```
Copyright (c) 2015 David Roundy <roundyd@physics.oregonstate.edu>
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

1. Redistributions of source code must retain the above copyright
   notice, this list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright
   notice, this list of conditions and the following disclaimer in the
   documentation and/or other materials provided with the
   distribution.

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

### BSD-3-Clause, as tiny-skia has it

```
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

### BSD-3-Clause, as tiny-skia-path has it

```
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

### ISC, as libloading has it

```
Copyright © 2015, Simonas Kazlauskas

Permission to use, copy, modify, and/or distribute this software for any purpose with or without
fee is hereby granted, provided that the above copyright notice and this permission notice appear
in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES WITH REGARD TO THIS
SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE
AUTHOR BE LIABLE FOR ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN ACTION OF CONTRACT,
NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF
THIS SOFTWARE.
```

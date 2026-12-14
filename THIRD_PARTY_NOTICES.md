# Third-party notices

JunimoBox's companion mod ("Junimo Config" settings hub) includes an API interface
derived from Generic Mod Config Menu
(https://github.com/spacechase0/StardewValleyMods/tree/develop/framework/GenericModConfigMenu),
used under the MIT License below.

-------------------------------------------------------------------------------

MIT License

Copyright (c) 2021 Chase W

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


### Live Photo and Timelapse video encoder (packaged FFmpeg executable)

Release packages include a separate FFmpeg command-line program built from pinned
FFmpeg, VideoLAN x264, and zlib sources. The build enables GPL components and FFmpeg's
GPLv3 configuration. The `FFmpeg` directory in each package contains the precise
source archives, the build script, and the relevant license texts. JunimoBOX
invokes the helper locally; no FFmpeg download or manual installation is required.
When upgrading an older Linux tarball that only replaced the main executable,
download the new full tarball and run its `install.sh` once, or use the AppImage.
Windows portable users should extract the complete ZIP, not just JunimoBox.exe.

### Local room-code QR rendering

JunimoBOX uses the qrcode Rust crate (0.14.1, https://crates.io/crates/qrcode)
under its MIT option. Room codes are rendered locally and are not sent to a QR service.

Copyright (c) 2016 kennytm

### Windows graphics fallback

The Direct3D 12 fallback uses the following Rust crates under the MIT option:

- wgpu 24 and related wgpu crates: Copyright (c) 2021 The gfx-rs developers
- range-alloc 0.1.5: Copyright (c) 2023 The gfx-rs developers
- gpu-allocator 0.27.0: Copyright (c) 2021 Traverse Research B.V.
- presser 0.3.1: Copyright (c) 2019 Embark Studios

### MIT license for QR rendering and the Windows graphics components above

Permission is hereby granted, free of charge, to any person obtaining a copy of
this software and associated documentation files (the "Software"), to deal in
the Software without restriction, including without limitation the rights to
use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software is furnished to do so,
subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS
FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER
IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

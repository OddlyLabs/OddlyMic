# Source and licensing

This directory is a modified version of Microsoft's SimpleAudioSample:

- Repository: https://github.com/microsoft/Windows-driver-samples
- Commit: bc620750290b6bd463a8168ade5e54255ab9cac7
- Source subtree: audio/simpleaudiosample/Source
- Original copyright: Microsoft Corporation. All rights reserved.
- License: Microsoft Public License (MS-PL), reproduced in LICENSE.

The source in this driver directory, including OddlyMic additions, is distributed
under MS-PL. The Rust application remains covered by the workspace MIT license.

OddlyMic modifications: capture-only registration and 48 kHz mono PCM16 format;
default/raw mode support; private access-controlled PCM writer and diagnostics;
ring buffer and lifecycle clearing; removal of the WDF sideband and generated-tone
paths; removal of simulated hardware volume/mute and microphone-array properties;
timer teardown ordering; bounded catch-up after delayed callbacks; packet-start capture timestamps; 64-bit clock
arithmetic; private capture history with stable complete-packet publication;
source-generation invalidation across reset/pause boundaries;
packet-aligned allocation and failure cleanup; own INF, resource metadata,
setup helper, and user-mode tests.

The WDK is a separate Microsoft build dependency, downloaded into .tools by the
optional build restore step. It is not included in the distributable driver package.
No WO Mic or VB-CABLE binary or source code is included.

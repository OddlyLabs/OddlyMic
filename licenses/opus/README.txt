OddlyMic 0.6.0 statically includes libopus 1.6.1 via opus 0.4.0 and opusic-sys 0.7.9.

The accompanying files reproduce the upstream notices unchanged:
- libopus-COPYING.txt: libopus copyright, redistribution terms and patent notice.
- opusic-sys-BSD.txt: Rust FFI bindings.
- opus-rs-MIT.txt and opus-rs-APACHE.txt: Rust safe wrapper, dual MIT/Apache-2.0 license.

Source versions and checksums are pinned by Cargo.lock. DRED and OSCE are disabled.
Original projects:
https://opus-codec.org/
https://github.com/SpaceManiac/opus-rs
https://github.com/DoumanAsh/opusic-sys

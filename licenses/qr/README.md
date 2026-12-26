# QR pairing dependencies

- QR Code generator for Rust: `qrcodegen 1.8.0`, Project Nayuki, MIT. The license text is copied from the published crate source header, `src/lib.rs`.
- Android camera/decoder integration: `com.journeyapps:zxing-android-embedded:4.3.0`, Apache-2.0. License copied from the upstream `v4.3.0` tag.
- Android QR decoder: `com.google.zxing:core:3.5.3`, Apache-2.0. License copied from the upstream `zxing-3.5.3` tag.

These libraries run locally. OddlyMic uses only QR decoding and does not save, upload, or log scanned camera images or pairing payloads. AndroidX support dependencies are resolved by Gradle and are covered by the accompanying AndroidX Apache-2.0 license.

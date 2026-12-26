//! Execute the production receiver, playback and queue feeder on Android. This is not
//! Windows device/driver acceptance; those tests remain confined to VMware.
#![cfg(target_os = "android")]
#![allow(dead_code)]
#[path = "../../oddlymic-desktop/src/controls.rs"]
mod controls;
#[path = "../../oddlymic-desktop/src/driver/feeder.rs"]
mod feeder;
#[path = "../../oddlymic-desktop/src/playback.rs"]
mod playback;
#[path = "../../oddlymic-desktop/src/receiver.rs"]
mod receiver;
#[path = "../../oddlymic-desktop/src/driver/status.rs"]
mod status;
use status::Status;

use crate::{audio, driver, playback::AudioPipe};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Backend {
    #[default]
    VirtualCable,
    NativeDriver,
}

pub enum Output {
    Cable(audio::Output),
    Native(driver::Output),
}

/// Restore an absent or failed endpoint without replacing the receiver session.
/// The caller limits retry frequency; only one output may own the audio reader.
pub fn recover(
    active: &mut Option<Output>,
    backend: Backend,
    device: &str,
    buffer: Arc<AudioPipe>,
) -> Result<bool> {
    if active
        .as_ref()
        .is_some_and(|output| output.error().is_none())
    {
        return Ok(false);
    }
    *active = None;
    *active = Some(Output::start(backend, device, buffer)?);
    Ok(true)
}
impl Output {
    pub fn start(backend: Backend, device: &str, buffer: Arc<AudioPipe>) -> Result<Self> {
        match backend {
            Backend::VirtualCable => Ok(Self::Cable(audio::start(device, buffer)?)),
            Backend::NativeDriver => Ok(Self::Native(driver::Output::start(buffer)?)),
        }
    }
    pub fn error(&self) -> Option<String> {
        match self {
            Self::Cable(output) => output.error.lock().unwrap().clone(),
            Self::Native(output) => output.error.lock().unwrap().clone(),
        }
    }
    pub fn driver_status(&self) -> Option<driver::PumpSnapshot> {
        match self {
            Self::Native(output) => Some(*output.status.lock().unwrap()),
            _ => None,
        }
    }
}

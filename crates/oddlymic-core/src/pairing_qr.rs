//! Local rendering of the same validated invitation used by text pairing.
//! Contains a pairing secret: do not log, serialize settings, or persist images here.
use crate::pairing::Invitation;
use anyhow::{ensure, Result};
use qrcodegen::{QrCode, QrCodeEcc};

pub const QUIET_ZONE: usize = 4;

pub struct PairingQr {
    payload: String,
    code: QrCode,
}

impl PairingQr {
    pub fn new(text: &str) -> Result<Self> {
        let payload = Invitation::parse(text)?.encode();
        let code = QrCode::encode_text(&payload, QrCodeEcc::Medium)?;
        Ok(Self { payload, code })
    }

    pub fn payload(&self) -> &str {
        &self.payload
    }

    /// Includes a white border on all four sides; use integer pixel scaling.
    pub fn size(&self) -> usize {
        self.code.size() as usize + 2 * QUIET_ZONE
    }

    pub fn dark(&self, x: usize, y: usize) -> bool {
        x >= QUIET_ZONE
            && y >= QUIET_ZONE
            && x < self.size() - QUIET_ZONE
            && y < self.size() - QUIET_ZONE
            && self
                .code
                .get_module((x - QUIET_ZONE) as i32, (y - QUIET_ZONE) as i32)
    }

    pub fn luminance(&self, scale: usize) -> Result<Vec<u8>> {
        ensure!((1..=16).contains(&scale), "QR scale must be 1..16");
        let side = self.size() * scale;
        Ok((0..side * side)
            .map(|i| {
                if self.dark(i % side / scale, i / side / scale) {
                    0
                } else {
                    255
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_invitation_cannot_be_presented_as_a_pairing_qr() {
        for text in ["https://example.com", "ODDLYMIC2|tcp|auto|1|bad", ""] {
            assert!(PairingQr::new(text).is_err());
        }
        let key = "ab".repeat(32);
        assert!(PairingQr::new(&format!("ODDLYMIC1|tcp|0.0.0.0|1|{key}")).is_err());
        assert!(PairingQr::new(&format!("ODDLYMIC1|opus|auto|0|{key}")).is_err());
    }

    #[test]
    fn normalized_invitation_has_quiet_zone_and_bounded_integer_rendering() {
        let key = "AB".repeat(32);
        let qr = PairingQr::new(&format!(" ODDLYMIC1|opus|auto|48763|{key}\n")).unwrap();
        assert_eq!(
            qr.payload(),
            format!("ODDLYMIC1|opus|auto|48763|{}", key.to_lowercase())
        );
        let size = qr.size();
        for y in 0..size {
            for x in 0..size {
                if x < 4 || y < 4 || x >= size - 4 || y >= size - 4 {
                    assert!(!qr.dark(x, y));
                }
            }
        }
        for scale in [1, 3, 8, 16] {
            let image = qr.luminance(scale).unwrap();
            assert_eq!(image.len(), (size * scale).pow(2));
            assert!(image.contains(&0) && image.contains(&255));
        }
        assert!(!qr.dark(usize::MAX, usize::MAX));
        assert!(qr.luminance(0).is_err() && qr.luminance(usize::MAX).is_err());
    }
}

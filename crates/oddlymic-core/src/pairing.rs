//! Explicit, user-transferred pairing invitations. Never log the encoded secret.
use crate::{datagram::Transport, protocol::parse_key};
use anyhow::{ensure, Context, Result};
use std::net::IpAddr;

pub struct Invitation {
    pub host: Option<IpAddr>,
    pub port: u16,
    pub transport: Transport,
    pub key: [u8; 32],
}

pub fn validate_host(host: IpAddr) -> Result<()> {
    ensure!(
        !host.is_unspecified() && !host.is_multicast(),
        "Use a unicast PC address"
    );
    if let IpAddr::V4(ip) = host {
        ensure!(!ip.is_broadcast(), "Broadcast is not a PC address");
    }
    Ok(())
}

impl Invitation {
    pub fn parse(text: &str) -> Result<Self> {
        ensure!(text.len() <= 256, "Pairing code is too long");
        let fields: Vec<_> = text.trim().split('|').collect();
        ensure!(
            fields.len() == 5 && fields[0] == "ODDLYMIC1",
            "Invalid pairing code or unsupported version"
        );
        let transport = Transport::from_code(fields[1])?;
        let host = if fields[2] == "auto" {
            None
        } else {
            let ip = fields[2].parse::<IpAddr>().context("Invalid PC address")?;
            validate_host(ip)?;
            Some(ip)
        };
        let port = fields[3].parse::<u16>().context("Invalid port")?;
        ensure!(port != 0, "Port must be 1..65535");
        Ok(Self {
            host,
            port,
            transport,
            key: parse_key(fields[4])?,
        })
    }

    pub fn encode(&self) -> String {
        let mode = self.transport.code();
        let host = self.host.map_or_else(|| "auto".into(), |ip| ip.to_string());
        let key: String = self.key.iter().map(|byte| format!("{byte:02x}")).collect();
        format!("ODDLYMIC1|{mode}|{host}|{}|{key}", self.port)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invitations_preserve_settings_and_reject_unsafe_destinations() {
        for host in [
            None,
            Some("192.168.1.20".parse().unwrap()),
            Some("::1".parse().unwrap()),
        ] {
            for transport in [Transport::Tcp, Transport::Udp, Transport::Opus] {
                let original = Invitation {
                    host,
                    port: 48763,
                    transport,
                    key: [0xab; 32],
                };
                let parsed = Invitation::parse(&format!("\n{}\n", original.encode())).unwrap();
                assert_eq!(parsed.host, host);
                assert_eq!(parsed.transport, transport);
                assert_eq!(parsed.port, 48763);
                assert_eq!(parsed.key, original.key);
            }
        }
        let key = "ab".repeat(32);
        for host in [
            "0.0.0.0",
            "255.255.255.255",
            "224.0.0.1",
            "::",
            "ff02::1",
            "example.com",
            "",
            "127.0.0.1|extra",
        ] {
            assert!(Invitation::parse(&format!("ODDLYMIC1|tcp|{host}|48763|{key}")).is_err());
        }
        for text in [
            format!("ODDLYMIC2|tcp|auto|1|{key}"),
            format!("ODDLYMIC1|quic|auto|1|{key}"),
            format!("ODDLYMIC1|tcp|auto|0|{key}"),
            format!("ODDLYMIC1|tcp|auto|65536|{key}"),
            format!("ODDLYMIC1|tcp|auto|1|{key}extra"),
        ] {
            assert!(Invitation::parse(&text).is_err());
        }
    }
}

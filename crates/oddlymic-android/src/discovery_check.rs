//! A bounded discovery-only check. No sender, microphone, TCP or control session.
use anyhow::{ensure, Context, Result};
use oddlymic_core::{discovery, pairing::validate_host, protocol::parse_key};
use serde_json::json;
use std::{net::IpAddr, sync::atomic::AtomicBool, time::Duration};

pub fn check(host: &str, key: &str, auto_discover: bool) -> Result<String> {
    let key = parse_key(key)?;
    // A supplied address is checked directly, as it is also the sender's first
    // connection attempt. Broadcast is used only when the address is empty.
    let target = if host.is_empty() {
        ensure!(auto_discover, "Enter a PC address or enable LAN discovery");
        discovery::broadcast_target()
    } else {
        let ip: IpAddr = host.parse().context("Invalid PC address")?;
        validate_host(ip)?;
        if ip.is_loopback() {
            return Ok(json!({"version": 1, "kind": "loopback"}).to_string());
        }
        if ip.is_ipv6() {
            return Ok(json!({"version": 1, "kind": "ipv6"}).to_string());
        }
        (ip, discovery::PORT).into()
    };
    let result = discovery::inspect(
        target,
        &key,
        Duration::from_secs(2),
        &AtomicBool::new(false),
    )?;
    let receivers: Vec<_> = result
        .receivers
        .iter()
        .map(|receiver| {
            json!({
                "host": receiver.address.ip().to_string(),
                "port": receiver.address.port(),
                "transport": receiver.transport.code(),
            })
        })
        .collect();
    Ok(json!({
        "version": 1,
        "kind": "complete",
        "receivers": receivers,
        "truncated": result.truncated,
    })
    .to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_routes_are_not_reported_as_failed_connections() {
        let key = "ab".repeat(32);
        for host in ["127.0.0.1", "127.9.8.7", "::1"] {
            let result: serde_json::Value =
                serde_json::from_str(&check(host, &key, true).unwrap()).unwrap();
            assert_eq!(result["kind"], "loopback");
        }
        let result: serde_json::Value =
            serde_json::from_str(&check("fd00::123", &key, false).unwrap()).unwrap();
        assert_eq!(result["kind"], "ipv6");
    }

    #[test]
    fn invalid_settings_never_start_a_probe() {
        let key = "ab".repeat(32);
        for host in [
            "",
            "0.0.0.0",
            "255.255.255.255",
            "224.0.0.1",
            "example.com",
            "::",
        ] {
            assert!(check(host, &key, false).is_err());
        }
        assert!(check("127.0.0.1", "bad key", false).is_err());
    }
}

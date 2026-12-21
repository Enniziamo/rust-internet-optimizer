use super::{Risk, Tweak, command_exists, default_interface, sysctl_value};

pub fn tweaks() -> Vec<Tweak> {
    let mut list = Vec::new();

    list.push(match default_interface().filter(|_| command_exists("resolvectl")) {
        Some(iface) => Tweak {
            id: "linux-dns-cloudflare",
            title: "Use Cloudflare DNS".to_string(),
            description: format!(
                "Sets 1.1.1.1 and 1.0.0.1 on {iface} via systemd-resolved. Reverting restores the previous resolver configuration."
            ),
            risk: Risk::Medium,
            available: true,
            reason: None,
            apply: vec![format!("resolvectl dns {iface} 1.1.1.1 1.0.0.1")],
            revert: vec![format!("resolvectl revert {iface}")],
        },
        None => Tweak::unavailable(
            "linux-dns-cloudflare",
            "Use Cloudflare DNS",
            "systemd-resolved (resolvectl) or a default network interface was not found.",
        ),
    });

    let available_congestion =
        sysctl_value("net.ipv4.tcp_available_congestion_control").unwrap_or_default();
    if available_congestion.split_whitespace().any(|v| v == "bbr") {
        let previous =
            sysctl_value("net.ipv4.tcp_congestion_control").unwrap_or_else(|| "cubic".to_string());
        list.push(Tweak {
            id: "linux-bbr",
            title: "Enable BBR congestion control".to_string(),
            description: "BBR can improve throughput on high-latency or lossy links.".to_string(),
            risk: Risk::Medium,
            available: true,
            reason: None,
            apply: vec!["sysctl -w net.ipv4.tcp_congestion_control=bbr".to_string()],
            revert: vec![format!(
                "sysctl -w net.ipv4.tcp_congestion_control={previous}"
            )],
        });
    } else {
        list.push(Tweak::unavailable(
            "linux-bbr",
            "Enable BBR congestion control",
            "The BBR kernel module is not available on this system.",
        ));
    }

    let rmem = sysctl_value("net.core.rmem_max");
    let wmem = sysctl_value("net.core.wmem_max");
    if let (Some(rmem), Some(wmem)) = (rmem, wmem) {
        list.push(Tweak {
            id: "linux-socket-buffers",
            title: "Increase socket buffers".to_string(),
            description:
                "Raises the maximum receive/send buffer sizes to 16 MiB for high-bandwidth links."
                    .to_string(),
            risk: Risk::Medium,
            available: true,
            reason: None,
            apply: vec![
                "sysctl -w net.core.rmem_max=16777216".to_string(),
                "sysctl -w net.core.wmem_max=16777216".to_string(),
            ],
            revert: vec![
                format!("sysctl -w net.core.rmem_max={rmem}"),
                format!("sysctl -w net.core.wmem_max={wmem}"),
            ],
        });
    } else {
        list.push(Tweak::unavailable(
            "linux-socket-buffers",
            "Increase socket buffers",
            "Could not read the current sysctl buffer values.",
        ));
    }

    if let Some(previous) = sysctl_value("net.ipv4.tcp_fastopen") {
        list.push(Tweak {
            id: "linux-fastopen",
            title: "Enable TCP Fast Open".to_string(),
            description: "Allows data to be sent during the TCP handshake for supported servers."
                .to_string(),
            risk: Risk::Low,
            available: true,
            reason: None,
            apply: vec!["sysctl -w net.ipv4.tcp_fastopen=3".to_string()],
            revert: vec![format!("sysctl -w net.ipv4.tcp_fastopen={previous}")],
        });
    } else {
        list.push(Tweak::unavailable(
            "linux-fastopen",
            "Enable TCP Fast Open",
            "Could not read the current tcp_fastopen setting.",
        ));
    }

    if let Some(previous) = sysctl_value("net.ipv6.conf.all.disable_ipv6") {
        list.push(Tweak {
            id: "linux-disable-ipv6",
            title: "Disable IPv6".to_string(),
            description: "Forces IPv4 routing. Use only if IPv6 is misconfigured — IPv6-only services will stop working.".to_string(),
            risk: Risk::High,
            available: true,
            reason: None,
            apply: vec!["sysctl -w net.ipv6.conf.all.disable_ipv6=1".to_string()],
            revert: vec![format!("sysctl -w net.ipv6.conf.all.disable_ipv6={previous}")],
        });
    }

    list
}

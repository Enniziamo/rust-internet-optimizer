use super::{Risk, Tweak, command_exists, run_capture, sysctl_value};

pub fn tweaks() -> Vec<Tweak> {
    let mut list = Vec::new();

    let service = primary_service();
    if service.is_some() && command_exists("networksetup") {
        let service = service.unwrap();
        list.push(Tweak {
            id: "macos-dns-cloudflare",
            title: "Use Cloudflare DNS".to_string(),
            description: format!(
                "Sets 1.1.1.1 and 1.0.0.1 on the network service “{service}”. Reverting clears the custom DNS servers."
            ),
            risk: Risk::Medium,
            available: true,
            reason: None,
            apply: vec![format!(
                "networksetup -setdnsservers \"{service}\" 1.1.1.1 1.0.0.1"
            )],
            revert: vec![format!("networksetup -setdnsservers \"{service}\" empty")],
        });
    } else {
        list.push(Tweak::unavailable(
            "macos-dns-cloudflare",
            "Use Cloudflare DNS",
            "networksetup or a primary network service was not found.",
        ));
    }

    for (id, title, key, target) in [
        (
            "macos-recvspace",
            "Increase TCP receive buffer",
            "net.inet.tcp.recvspace",
            1_048_576,
        ),
        (
            "macos-sendspace",
            "Increase TCP send buffer",
            "net.inet.tcp.sendspace",
            1_048_576,
        ),
    ] {
        if let Some(previous) = sysctl_value(key) {
            list.push(Tweak {
                id,
                title: title.to_string(),
                description: format!(
                    "Raises {key} to {target} bytes for high-bandwidth transfers."
                ),
                risk: Risk::Medium,
                available: true,
                reason: None,
                apply: vec![format!("sysctl -w {key}={target}")],
                revert: vec![format!("sysctl -w {key}={previous}")],
            });
        } else {
            list.push(Tweak::unavailable(
                id,
                title,
                format!("Could not read {key} on this system."),
            ));
        }
    }

    list
}

fn primary_service() -> Option<String> {
    let out = run_capture("networksetup -listallnetworkservices 2>/dev/null")?;
    let mut candidates: Vec<String> = out
        .lines()
        .skip(1)
        .filter(|line| !line.starts_with('*'))
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect();
    candidates
        .iter()
        .position(|name| name.contains("Wi-Fi"))
        .or_else(|| candidates.iter().position(|name| name.contains("Ethernet")))
        .or(Some(0))
        .and_then(|idx| candidates.get(idx).cloned())
}

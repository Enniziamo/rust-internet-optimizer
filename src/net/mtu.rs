use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;
use tokio::time::timeout;

const IPV4_OVERHEAD: u16 = 28; // 20 byte IP header + 8 byte ICMP header

/// Finds the largest IPv4 payload that crosses the path without fragmentation.
/// Uses the system `ping` binary, so it works without raw-socket privileges on
/// most Linux and macOS installs. Returns `None` when ping is unavailable.
pub async fn discover(target: &str) -> Option<u16> {
    if Command::new("ping")
        .arg("-V")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await
        .is_err()
    {
        return None;
    }

    let mut low = 576u16;
    let mut high = 1500u16;
    let mut best = None;

    while low <= high {
        let mid = low + (high - low) / 2;
        if can_pass(target, mid - IPV4_OVERHEAD).await {
            best = Some(mid);
            low = mid + 1;
        } else {
            high = mid - 1;
        }
    }
    best
}

async fn can_pass(target: &str, payload: u16) -> bool {
    let mut command = Command::new("ping");
    if cfg!(target_os = "macos") {
        command
            .arg("-D")
            .arg("-c")
            .arg("1")
            .arg("-t")
            .arg("1")
            .arg("-s")
            .arg(payload.to_string());
    } else {
        command
            .arg("-M")
            .arg("do")
            .arg("-c")
            .arg("1")
            .arg("-W")
            .arg("1")
            .arg("-s")
            .arg(payload.to_string());
    }
    command
        .arg(target)
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    matches!(
        timeout(Duration::from_secs(3), command.status()).await,
        Ok(Ok(status)) if status.success()
    )
}

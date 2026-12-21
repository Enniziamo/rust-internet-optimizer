use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use futures_util::StreamExt;
use reqwest::Client;

#[derive(Debug, Clone, Default)]
pub struct SpeedResult {
    pub download_mbps: f64,
    pub upload_mbps: f64,
    pub downloaded_bytes: u64,
    pub uploaded_bytes: u64,
}

/// Streams a generated payload from (and to) a Cloudflare-compatible speed
/// endpoint. Both directions are measured separately so a slow upload is not
/// hidden by a fast download.
pub async fn measure(
    client: &Client,
    base_url: &str,
    download_bytes: u64,
    upload_bytes: usize,
) -> Result<SpeedResult> {
    let base = base_url.trim_end_matches('/');
    let mut result = SpeedResult {
        uploaded_bytes: upload_bytes as u64,
        ..Default::default()
    };

    let down_url = format!("{base}/__down?bytes={download_bytes}");
    let response = client
        .get(&down_url)
        .send()
        .await
        .with_context(|| format!("requesting {down_url}"))?
        .error_for_status()
        .context("download endpoint returned an error")?;

    let mut stream = response.bytes_stream();
    let started = Instant::now();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.context("reading download stream")?;
        result.downloaded_bytes += chunk.len() as u64;
    }
    let elapsed = started.elapsed().as_secs_f64().max(0.001);
    result.download_mbps = result.downloaded_bytes as f64 * 8.0 / elapsed / 1_000_000.0;

    let up_url = format!("{base}/__up");
    let payload = vec![0u8; upload_bytes];
    let started = Instant::now();
    client
        .post(&up_url)
        .body(payload)
        .send()
        .await
        .with_context(|| format!("requesting {up_url}"))?
        .error_for_status()
        .context("upload endpoint returned an error")?;
    let elapsed = started.elapsed().as_secs_f64().max(0.001);
    result.upload_mbps = upload_bytes as f64 * 8.0 / elapsed / 1_000_000.0;

    Ok(result)
}

pub fn client(timeout: Duration) -> Result<Client> {
    Client::builder()
        .timeout(timeout)
        .no_gzip()
        .build()
        .context("building HTTP client")
}

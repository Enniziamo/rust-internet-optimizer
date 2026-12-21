use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use tokio::net::UdpSocket;
use tokio::time::timeout;

#[derive(Debug, Clone)]
pub struct DnsResult {
    pub resolver: String,
    pub samples_ms: Vec<f64>,
    pub failures: usize,
}

impl DnsResult {
    pub fn avg(&self) -> f64 {
        if self.samples_ms.is_empty() {
            f64::INFINITY
        } else {
            self.samples_ms.iter().sum::<f64>() / self.samples_ms.len() as f64
        }
    }

    pub fn best(&self) -> f64 {
        self.samples_ms
            .iter()
            .copied()
            .fold(f64::INFINITY, f64::min)
    }
}

fn build_query(domain: &str, id: u16) -> Vec<u8> {
    let mut packet = Vec::with_capacity(64 + domain.len());
    packet.extend_from_slice(&id.to_be_bytes());
    packet.extend_from_slice(&[0x01, 0x00]); // standard query, recursion desired
    packet.extend_from_slice(&1u16.to_be_bytes()); // QDCOUNT
    packet.extend_from_slice(&[0; 6]); // ANCOUNT, NSCOUNT, ARCOUNT
    for label in domain.trim_end_matches('.').split('.') {
        packet.push(label.len() as u8);
        packet.extend_from_slice(label.as_bytes());
    }
    packet.push(0);
    packet.extend_from_slice(&1u16.to_be_bytes()); // TYPE A
    packet.extend_from_slice(&1u16.to_be_bytes()); // CLASS IN
    packet
}

fn skip_name(packet: &[u8], mut pos: usize) -> Option<usize> {
    loop {
        let len = *packet.get(pos)? as usize;
        if len & 0xC0 == 0xC0 {
            return Some(pos + 2);
        }
        if len == 0 {
            return Some(pos + 1);
        }
        pos += 1 + len;
        if pos >= packet.len() {
            return None;
        }
    }
}

fn valid_response(query: &[u8], response: &[u8]) -> bool {
    if response.len() < 12 || query.len() < 2 {
        return false;
    }
    if response[0..2] != query[0..2] {
        return false;
    }
    let flags = u16::from_be_bytes([response[2], response[3]]);
    if flags & 0x8000 == 0 || flags & 0x000F != 0 {
        return false; // not a response, or an error code
    }
    let qdcount = u16::from_be_bytes([response[4], response[5]]) as usize;
    let ancount = u16::from_be_bytes([response[6], response[7]]) as usize;
    let mut pos = 12;
    for _ in 0..qdcount {
        pos = match skip_name(response, pos) {
            Some(p) => p,
            None => return false,
        };
        if pos + 4 > response.len() {
            return false;
        }
        pos += 4;
    }
    for _ in 0..ancount {
        pos = match skip_name(response, pos) {
            Some(p) => p,
            None => return false,
        };
        if pos + 10 > response.len() {
            return false;
        }
        let rdlength = u16::from_be_bytes([response[pos + 8], response[pos + 9]]) as usize;
        pos += 10 + rdlength;
        if pos > response.len() {
            return false;
        }
    }
    ancount > 0
}

async fn query(resolver: &str, domain: &str, per_query: Duration) -> Result<f64> {
    let addr = if resolver.contains(':') {
        resolver.to_string()
    } else {
        format!("{resolver}:53")
    };
    let id = (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos()
        & 0xFFFF) as u16;
    let packet = build_query(domain, id);

    let socket = UdpSocket::bind("0.0.0.0:0")
        .await
        .context("binding UDP socket")?;
    let started = Instant::now();
    socket
        .send_to(&packet, &addr)
        .await
        .with_context(|| format!("sending DNS query to {addr}"))?;
    let mut buf = [0u8; 2048];
    let received = timeout(per_query, socket.recv_from(&mut buf))
        .await
        .context("DNS query timed out")?
        .context("reading DNS response")?;
    let elapsed = started.elapsed().as_secs_f64() * 1000.0;
    if !valid_response(&packet, &buf[..received.0]) {
        anyhow::bail!("invalid DNS response from {addr}");
    }
    Ok(elapsed)
}

pub async fn benchmark(resolvers: &[String], domain: &str, samples: usize) -> Vec<DnsResult> {
    let mut results = Vec::with_capacity(resolvers.len());
    for resolver in resolvers {
        let mut entry = DnsResult {
            resolver: resolver.clone(),
            samples_ms: Vec::with_capacity(samples),
            failures: 0,
        };
        for _ in 0..samples {
            match query(resolver, domain, Duration::from_secs(2)).await {
                Ok(ms) => entry.samples_ms.push(ms),
                Err(_) => entry.failures += 1,
            }
        }
        results.push(entry);
    }
    results.sort_by(|a, b| a.avg().total_cmp(&b.avg()));
    results
}

#[cfg(test)]
mod tests {
    use super::{build_query, valid_response};

    #[test]
    fn query_has_expected_header_and_question() {
        let query = build_query("example.com", 0x1234);
        assert_eq!(&query[0..2], &[0x12, 0x34]);
        assert_eq!(&query[2..4], &[0x01, 0x00]);
        assert_eq!(&query[4..6], &[0x00, 0x01]);
        assert_eq!(
            &query[12..20],
            &[7, b'e', b'x', b'a', b'm', b'p', b'l', b'e']
        );
        assert_eq!(query[20], 3);
        assert_eq!(&query[21..24], b"com");
        assert_eq!(query[24], 0);
        assert_eq!(&query[25..29], &[0, 1, 0, 1]);
    }

    #[test]
    fn validates_response_header_and_answers() {
        let query = build_query("example.com", 0x1234);
        let mut response = query.clone();
        response[2] = 0x81;
        response[3] = 0x80;
        response[7] = 0x01;
        response.extend_from_slice(&[
            0xC0, 0x0C, // compressed name pointer to offset 12
            0x00, 0x01, // A record
            0x00, 0x01, // IN class
            0, 0, 0, 60, // TTL
            0, 4, // RDLENGTH
            1, 1, 1, 1, // 1.1.1.1
        ]);
        assert!(valid_response(&query, &response));

        let mut wrong_id = response.clone();
        wrong_id[0] = 0xAB;
        assert!(!valid_response(&query, &wrong_id));

        let mut truncated = response;
        truncated.truncate(15);
        assert!(!valid_response(&query, &truncated));
    }
}

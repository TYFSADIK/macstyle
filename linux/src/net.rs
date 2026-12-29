// Downloads over HTTPS (Rust's own TLS, with the Mozilla root certificates built in).
use crate::sys::R;
use std::io::Read;
use std::sync::OnceLock;

fn agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        ureq::Agent::config_builder()
            .user_agent("macstyle-installer")
            .timeout_global(Some(std::time::Duration::from_secs(300)))
            .timeout_connect(Some(std::time::Duration::from_secs(30)))
            .http_status_as_error(false)
            .build()
            .new_agent()
    })
}

/// The HTTP status and body of a GET, following redirects.
pub fn fetch(url: &str) -> R<(u16, Vec<u8>)> {
    let mut resp = agent().get(url).call().map_err(|e| format!("{url}: {e}"))?;
    let status = resp.status().as_u16();
    let mut body = Vec::new();
    resp.body_mut().with_config().limit(1 << 31).reader().read_to_end(&mut body).map_err(|e| format!("{url}: {e}"))?;
    Ok((status, body))
}

/// The body of a GET that must succeed; three tries, as curl --retry 3 did.
pub fn get(url: &str) -> R<Vec<u8>> {
    let mut last = String::new();
    for attempt in 0..4 {
        if attempt > 0 {
            crate::sys::sleep_secs(attempt as f64);
        }
        match fetch(url) {
            Ok((200, body)) => return Ok(body),
            Ok((code @ 400..=499, _)) if code != 429 && code != 408 => return Err(format!("{url}: HTTP {code}")),
            Ok((code, _)) => last = format!("{url}: HTTP {code}"),
            Err(e) => last = e,
        }
    }
    Err(last)
}

pub fn get_text(url: &str) -> R<String> {
    get(url).map(|b| String::from_utf8_lossy(&b).into_owned())
}

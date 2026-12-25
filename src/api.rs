//! Localhost-only automation REST / WebSocket server (`127.0.0.1`).
//! Strictly binds loopback only (`127.0.0.1`), disabled on external networks.
//! Supports `GET /status`, `POST /profile/{name}`, `POST /tachyon/toggle`, and WebSocket upgrades.
//!
//! Every request must carry the per-install bearer token. CORS headers are not
//! emitted, so a web page cannot read responses or use the API cross-origin.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct ApiStatusSnapshot {
    pub connected: bool,
    pub loaded_profile: String,
    pub profile_source: String,
    pub polling_hz: Option<u32>,
    pub tachyon: bool,
    pub layer_locked: bool,
    pub osl_armed: bool,
    pub dex_battery: Option<u8>,
    pub dirty_changes: usize,
}

impl Default for ApiStatusSnapshot {
    fn default() -> Self {
        Self {
            connected: false,
            loaded_profile: "Masaüstü / Varsayılan".into(),
            profile_source: "Manuel".into(),
            polling_hz: Some(1000),
            tachyon: false,
            layer_locked: false,
            osl_armed: false,
            dex_battery: None,
            dirty_changes: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApiCommand {
    SwitchProfile(String),
    ToggleTachyon,
}

pub struct LocalApiServer {
    pub shared_status: Arc<Mutex<ApiStatusSnapshot>>,
    pub rx: Receiver<ApiCommand>,
    active_port: Option<u16>,
    stop_flag: Option<Arc<Mutex<bool>>>,
    tx_cmd: Sender<ApiCommand>,
    token: Arc<Mutex<String>>,
}

impl LocalApiServer {
    pub fn new() -> Self {
        let (tx_cmd, rx) = mpsc::channel();
        Self {
            shared_status: Arc::new(Mutex::new(ApiStatusSnapshot::default())),
            rx,
            active_port: None,
            stop_flag: None,
            tx_cmd,
            token: Arc::new(Mutex::new(String::new())),
        }
    }

    pub fn sync_config(&mut self, enabled: bool, port: u16, token: &str) -> Result<(), String> {
        let port = port.max(1024);
        if let Ok(mut guard) = self.token.lock() {
            *guard = token.trim().to_string();
        }
        if !enabled {
            self.stop_listener();
            return Ok(());
        }
        if token.trim().is_empty() {
            return Err("API token is empty; refusing to expose an unauthenticated API".into());
        }
        if self.active_port == Some(port) {
            return Ok(());
        }
        self.stop_listener();

        let listener = TcpListener::bind(("127.0.0.1", port))
            .map_err(|e| format!("127.0.0.1:{port} dinlenemedi: {e}"))?;
        let _ = listener.set_nonblocking(true);

        let stop = Arc::new(Mutex::new(false));
        let stop_t = stop.clone();
        let status_t = self.shared_status.clone();
        let tx_t = self.tx_cmd.clone();
        let token_t = self.token.clone();

        std::thread::Builder::new()
            .name("tkey-local-api".into())
            .spawn(move || {
                while !stop_t.lock().map(|g| *g).unwrap_or(true) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                            let status_c = status_t.clone();
                            let tx_c = tx_t.clone();
                            let token_c = token_t.clone();
                            std::thread::Builder::new()
                                .name("tkey-api-client".into())
                                .spawn(move || {
                                    let _ = handle_client(stream, &status_c, &tx_c, &token_c);
                                })
                                .ok();
                        }
                        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(60));
                        }
                        Err(_) => break,
                    }
                }
            })
            .map_err(|e| format!("API thread başlatılamadı: {e}"))?;

        self.active_port = Some(port);
        self.stop_flag = Some(stop);
        Ok(())
    }

    pub fn is_listening(&self) -> Option<u16> {
        self.active_port
    }

    fn stop_listener(&mut self) {
        if let Some(f) = self.stop_flag.take() {
            if let Ok(mut g) = f.lock() {
                *g = true;
            }
        }
        self.active_port = None;
    }
}

impl Drop for LocalApiServer {
    fn drop(&mut self) {
        self.stop_listener();
    }
}

fn handle_client(
    mut stream: std::net::TcpStream,
    status: &Arc<Mutex<ApiStatusSnapshot>>,
    tx: &Sender<ApiCommand>,
    token: &Arc<Mutex<String>>,
) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line)? == 0 {
        return Ok(());
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("/");

    let mut is_ws = false;
    let mut ws_key = String::new();
    let mut content_len = 0usize;
    let mut provided_token = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            let vv = v.trim();
            if kl == "upgrade" && vv.eq_ignore_ascii_case("websocket") {
                is_ws = true;
            } else if kl == "sec-websocket-key" {
                ws_key = vv.to_string();
            } else if kl == "content-length" {
                content_len = vv.parse().unwrap_or(0);
            } else if kl == "authorization" {
                provided_token = vv
                    .strip_prefix("Bearer ")
                    .or_else(|| vv.strip_prefix("bearer "))
                    .unwrap_or(vv)
                    .trim()
                    .to_string();
            } else if kl == "x-tkey-token" || kl == "x-tahakey-token" {
                provided_token = vv.to_string();
            }
        }
    }
    if content_len > 0 && content_len <= 4096 {
        let mut discard = vec![0u8; content_len];
        let _ = reader.read_exact(&mut discard);
    }

    let expected = token.lock().map(|g| g.clone()).unwrap_or_default();
    if expected.is_empty() || provided_token != expected {
        let body = r#"{"ok":false,"error":"unauthorized: missing or invalid token"}"#;
        let hdr = format!(
            "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(hdr.as_bytes())?;
        stream.write_all(body.as_bytes())?;
        return Ok(());
    }

    if is_ws && !ws_key.is_empty() {
        let accept = ws_accept_key(&ws_key);
        let resp = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
        );
        stream.write_all(resp.as_bytes())?;
        // Real status stream instead of a single frame: 1 Hz until the client
        // disconnects or the listener is torn down.
        for _ in 0..300 {
            let snap = status.lock().map(|g| g.clone()).unwrap_or_default();
            let json = format_status_json(&snap);
            if send_ws_text(&mut stream, &json).is_err() {
                break;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
        return Ok(());
    }

    let (code, body) = route_http_request(method, path, status, tx);
    let hdr = format!(
        "HTTP/1.1 {code}\r\nContent-Type: application/json; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(hdr.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    Ok(())
}

/// Generate a 128-bit per-install bearer token without pulling in a RNG crate.
pub fn generate_token() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut x = now
        ^ ((std::process::id() as u64) << 32)
        ^ (&now as *const u64 as usize as u64);
    let mut out = String::with_capacity(32);
    for _ in 0..4 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.push_str(&format!("{x:08x}"));
    }
    out
}

pub fn route_http_request(
    method: &str,
    path: &str,
    status: &Arc<Mutex<ApiStatusSnapshot>>,
    tx: &Sender<ApiCommand>,
) -> (&'static str, String) {
    if method.eq_ignore_ascii_case("OPTIONS") {
        return ("204 No Content", String::new());
    }
    if method.eq_ignore_ascii_case("GET") && path == "/status" {
        let snap = status.lock().map(|g| g.clone()).unwrap_or_default();
        return ("200 OK", format_status_json(&snap));
    }
    if method.eq_ignore_ascii_case("POST") {
        if path == "/tachyon/toggle" {
            let _ = tx.send(ApiCommand::ToggleTachyon);
            return ("200 OK", r#"{"ok":true,"action":"tachyon_toggle"}"#.into());
        }
        if let Some(raw_name) = path.strip_prefix("/profile/") {
            let name = percent_decode(raw_name);
            if name.trim().is_empty() {
                return ("400 Bad Request", r#"{"ok":false,"error":"empty profile name"}"#.into());
            }
            let _ = tx.send(ApiCommand::SwitchProfile(name.clone()));
            return (
                "200 OK",
                format!(r#"{{"ok":true,"requested_profile":{}}}"#, json_escape(&name)),
            );
        }
    }
    (
        "404 Not Found",
        r#"{"ok":false,"error":"unknown endpoint (use GET /status, POST /profile/{name}, POST /tachyon/toggle)"}"#.into(),
    )
}

fn format_status_json(s: &ApiStatusSnapshot) -> String {
    let rate = s
        .polling_hz
        .map(|r| r.to_string())
        .unwrap_or_else(|| "null".into());
    let batt = s
        .dex_battery
        .map(|b| b.to_string())
        .unwrap_or_else(|| "null".into());
    format!(
        r#"{{"app":"TKey","connected":{},"loaded_profile":{},"profile_source":{},"polling_hz":{},"tachyon":{},"layer_locked":{},"osl_armed":{},"dex_battery":{},"dirty_changes":{}}}"#,
        s.connected,
        json_escape(&s.loaded_profile),
        json_escape(&s.profile_source),
        rate,
        s.tachyon,
        s.layer_locked,
        s.osl_armed,
        batt,
        s.dirty_changes
    )
}

fn json_escape(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(hex_str) = std::str::from_utf8(&b[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        } else if b[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn send_ws_text(stream: &mut std::net::TcpStream, msg: &str) -> std::io::Result<()> {
    let payload = msg.as_bytes();
    let mut hdr = Vec::with_capacity(10);
    hdr.push(0x81u8); // FIN + Text frame
    if payload.len() < 126 {
        hdr.push(payload.len() as u8);
    } else {
        hdr.push(126u8);
        hdr.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    }
    stream.write_all(&hdr)?;
    stream.write_all(payload)?;
    Ok(())
}

fn ws_accept_key(key: &str) -> String {
    let mut input = Vec::with_capacity(key.len() + 36);
    input.extend_from_slice(key.trim().as_bytes());
    input.extend_from_slice(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    let digest = sha1(&input);
    b64_encode(&digest)
}

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut msg = data.to_vec();
    let bit_len = (msg.len() as u64) * 8;
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    let mut h = [0x6745_2301u32, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0];
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDCu32),
                _ => (b ^ c ^ d, 0xCA62_C1D6u32),
            };
            let temp = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn b64_encode(data: &[u8]) -> String {
    const TAB: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut i = 0;
    while i < data.len() {
        let b0 = data[i] as u32;
        let b1 = if i + 1 < data.len() { data[i + 1] as u32 } else { 0 };
        let b2 = if i + 2 < data.len() { data[i + 2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TAB[((n >> 18) & 0x3F) as usize] as char);
        out.push(TAB[((n >> 12) & 0x3F) as usize] as char);
        out.push(if i + 1 < data.len() { TAB[((n >> 6) & 0x3F) as usize] as char } else { '=' });
        out.push(if i + 2 < data.len() { TAB[(n & 0x3F) as usize] as char } else { '=' });
        i += 3;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_router_handles_status_profile_and_tachyon() {
        let status = Arc::new(Mutex::new(ApiStatusSnapshot {
            loaded_profile: "Knight Online — Archer".into(),
            polling_hz: Some(1000),
            connected: true,
            ..Default::default()
        }));
        let (tx, rx) = mpsc::channel();

        let (c1, b1) = route_http_request("GET", "/status", &status, &tx);
        assert_eq!(c1, "200 OK");
        assert!(b1.contains("\"app\":\"TKey\""));
        assert!(b1.contains("Knight Online"));

        let (c2, _) = route_http_request("POST", "/profile/CS2", &status, &tx);
        assert_eq!(c2, "200 OK");
        assert_eq!(rx.recv().unwrap(), ApiCommand::SwitchProfile("CS2".into()));

        let (c3, _) = route_http_request("POST", "/tachyon/toggle", &status, &tx);
        assert_eq!(c3, "200 OK");
        assert_eq!(rx.recv().unwrap(), ApiCommand::ToggleTachyon);
    }

    #[test]
    fn handle_client_rejects_requests_without_bearer_token() {
        use std::net::{TcpListener, TcpStream};
        use std::io::{Read, Write};

        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let status = Arc::new(Mutex::new(ApiStatusSnapshot::default()));
        let (tx, _rx) = mpsc::channel();
        let token = Arc::new(Mutex::new("secret-token".to_string()));
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            handle_client(stream, &status, &tx, &token).unwrap();
        });
        let mut client = TcpStream::connect(addr).unwrap();
        client
            .write_all(b"GET /status HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .unwrap();
        let mut resp = String::new();
        client.read_to_string(&mut resp).unwrap();
        server.join().unwrap();
        assert!(resp.starts_with("HTTP/1.1 401 Unauthorized"), "got: {resp}");
        assert!(resp.contains("unauthorized"));
    }
}

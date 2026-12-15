//! Private, opt-in LAN playback updates. No credentials, URLs or media cross the link.

use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::{aead, hmac, rand::{SecureRandom, SystemRandom}};

const MAGIC: &[u8; 4] = b"YMF2";
const CONTEXT: &[u8] = b"YMusic Phone Follow v2";
const TIMEOUT: Duration = Duration::from_secs(3);
const PAIR_WINDOW: Duration = Duration::from_secs(180);
const RECONNECT_WINDOW: Duration = Duration::from_secs(30);
const INVALID_LIMIT: u8 = 8;
const INVALID_DELAY: Duration = Duration::from_millis(500);
pub const MAX_POSITION_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Playback {
    pub video: Option<String>,
    pub position_ms: i64,
    pub playing: bool,
}

impl Playback {
    /// Estimate the source timeline between packets without advancing a paused playhead.
    pub fn target_at(&self, packet_age: Duration) -> i64 {
        self.position_ms.saturating_add(if self.playing { packet_age.as_millis().min(1000) as i64 } else { 0 })
    }

    /// Don't seek for a tiny clock/network jitter. A paused scrub gets a narrower tolerance.
    pub fn should_seek(&self, target_ms: i64, local_ms: i64, stable_for: Duration) -> bool {
        stable_for >= Duration::from_millis(1500)
            && target_ms.abs_diff(local_ms) > if self.playing { 850 } else { 200 }
    }
}

#[derive(Clone)]
pub enum Link {
    Pairing,
    Linked(Option<(Playback, Instant)>),
    Reconnecting,
    TooManyAttempts,
    Closed,
}

pub struct Listener {
    pub code: String,
    state: Arc<Mutex<Link>>,
    stop: Arc<AtomicBool>,
    _worker: JoinHandle<()>,
}

fn random<const N: usize>() -> io::Result<[u8; N]> {
    let mut value = [0; N];
    SystemRandom::new().fill(&mut value).map_err(|_| invalid("Secure random unavailable"))?;
    Ok(value)
}

fn invalid(reason: &'static str) -> io::Error { io::Error::new(io::ErrorKind::InvalidData, reason) }

impl Listener {
    pub fn start(ip: Ipv4Addr) -> io::Result<Self> {
        if !ip.is_private() && !ip.is_link_local() {
            return Err(invalid("Choose a private, local Wi-Fi address"));
        }
        Self::bind(ip)
    }

    fn bind(ip: Ipv4Addr) -> io::Result<Self> {
        let listener = TcpListener::bind((ip, 0))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        // 72 bits of fresh, random secret in 12 Base64url characters. Not a PIN.
        let secret = random::<9>()?;
        let key = URL_SAFE_NO_PAD.encode(secret);
        let code = format!("{ip}:{port}/{key}");
        let state = Arc::new(Mutex::new(Link::Pairing));
        let stop = Arc::new(AtomicBool::new(false));
        let (status, cancel) = (state.clone(), stop.clone());
        let worker = thread::Builder::new().name("ym-phone-follow".into()).spawn(move || {
            let mut deadline = Instant::now() + PAIR_WINDOW;
            let mut failures = 0;
            let mut phone_address = None;
            while !cancel.load(Ordering::Relaxed) && Instant::now() < deadline {
                match listener.accept() {
                    Ok((mut socket, peer)) if local_peer(peer) && phone_address.is_none_or(|address| peer.ip() == address) => {
                        let authenticated = std::cell::Cell::new(false);
                        let result = stream(&mut socket, &secret, deadline, &cancel, &authenticated, |playback| {
                            *status.lock().unwrap() = Link::Linked(playback.map(|playback| (playback, Instant::now())));
                        });
                        if authenticated.get() {
                            phone_address = Some(peer.ip());
                            failures = 0;
                            deadline = Instant::now() + RECONNECT_WINDOW;
                            *status.lock().unwrap() = if result.is_ok() { Link::Closed } else { Link::Reconnecting };
                            if result.is_ok() { break; }
                        } else {
                            failures += 1;
                            if failures >= INVALID_LIMIT {
                                *status.lock().unwrap() = Link::TooManyAttempts;
                                return;
                            }
                            thread::sleep(INVALID_DELAY);
                        }
                    }
                    Ok(_) => {}
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(80)),
                    Err(_) => break,
                }
            }
            *status.lock().unwrap() = Link::Closed;
        })?;
        Ok(Self { code, state, stop, _worker: worker })
    }

    pub fn state(&self) -> Link { self.state.lock().unwrap().clone() }
}

impl Drop for Listener {
    fn drop(&mut self) { self.stop.store(true, Ordering::Relaxed); }
}

fn local_peer(peer: SocketAddr) -> bool {
    peer.ip().is_loopback() || matches!(peer, SocketAddr::V4(v4) if v4.ip().is_private() || v4.ip().is_link_local())
}

fn session_key(secret: &[u8], server: &[u8; 16], phone: &[u8; 16]) -> aead::LessSafeKey {
    let master = hmac::Key::new(hmac::HMAC_SHA256, secret);
    let mut hash = hmac::Context::with_key(&master);
    hash.update(CONTEXT);
    hash.update(server);
    hash.update(phone);
    aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_128_GCM, &hash.sign().as_ref()[..16]).unwrap())
}

fn nonce(direction: u8, seq: u64) -> aead::Nonce {
    let mut bytes = [0; 12];
    bytes[0] = direction;
    bytes[4..].copy_from_slice(&seq.to_be_bytes());
    aead::Nonce::assume_unique_for_key(bytes)
}

/// Bound total frame time, not just a gap between bytes from an untrusted LAN peer.
fn read_bounded(socket: &mut TcpStream, mut into: &mut [u8]) -> io::Result<()> {
    let deadline = Instant::now() + TIMEOUT;
    while !into.is_empty() {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() { return Err(io::Error::new(io::ErrorKind::TimedOut, "Link message timed out")); }
        socket.set_read_timeout(Some(left))?;
        match socket.read(into) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => into = &mut into[n..],
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn read_frame(socket: &mut TcpStream, key: &aead::LessSafeKey, seq: u64) -> io::Result<Option<Playback>> {
    let mut frame = [0; 37];
    read_bounded(socket, &mut frame)?;
    let decoded = key.open_in_place(nonce(0, seq), aead::Aad::from(CONTEXT), &mut frame)
        .map_err(|_| invalid("Bad playback message authentication"))?;
    let kind = decoded[0];
    let playing = decoded[1];
    let position_ms = i64::from_be_bytes(decoded[2..10].try_into().unwrap());
    let video = &decoded[10..];
    match (kind, playing, position_ms) {
        (2, 0, 0) if video.iter().all(|&b| b == 0) => Ok(None),
        (1, 0..=1, 0..=MAX_POSITION_MS) if video.iter().all(|&b| b == 0) => {
            Ok(Some(Playback { video: None, playing: false, position_ms: 0 }))
        }
        (1, 0..=1, 0..=MAX_POSITION_MS) if video.iter().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')) => {
            Ok(Some(Playback { video: Some(String::from_utf8(video.to_vec()).unwrap()), playing: playing == 1, position_ms }))
        }
        _ => Err(invalid("Invalid playback message")),
    }
}

fn stream(
    socket: &mut TcpStream,
    secret: &[u8; 9],
    pairing_deadline: Instant,
    cancel: &AtomicBool,
    authenticated: &std::cell::Cell<bool>,
    mut update: impl FnMut(Option<Playback>),
) -> io::Result<()> {
    // Winsock can inherit nonblocking mode from the listening socket; Linux accept does not.
    socket.set_nonblocking(false)?;
    socket.set_write_timeout(Some(TIMEOUT))?;
    socket.set_nodelay(true)?;
    let server = random::<16>()?;
    let mut greeting = [0; 20];
    greeting[..4].copy_from_slice(MAGIC);
    greeting[4..].copy_from_slice(&server);
    socket.write_all(&greeting)?;
    let mut phone = [0; 16];
    read_bounded(socket, &mut phone)?;
    let key = session_key(secret, &server, &phone);
    let first = read_frame(socket, &key, 0)?.ok_or_else(|| invalid("Missing first playback update"))?;
    if cancel.load(Ordering::Relaxed) || Instant::now() >= pairing_deadline {
        return Err(invalid("Pairing has ended"));
    }
    let mut ack = Vec::new();
    key.seal_in_place_append_tag(nonce(1, 0), aead::Aad::from(CONTEXT), &mut ack)
        .map_err(|_| invalid("Pairing acknowledgment unavailable"))?;
    socket.write_all(&ack)?;
    authenticated.set(true);
    update(Some(first));
    for seq in 1..u64::MAX {
        if cancel.load(Ordering::Relaxed) { break; }
        let frame = read_frame(socket, &key, seq)?;
        if frame.is_none() { break; }
        update(frame);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seek_thresholds() {
        let mut p = Playback { video: Some("M7lc1UVf-VE".into()), playing: true, position_ms: 4000 };
        assert_eq!(p.target_at(Duration::from_millis(250)), 4250);
        assert_eq!(p.target_at(Duration::from_secs(2)), 5000);
        assert!(!p.should_seek(4250, 3500, Duration::from_secs(3)));
        assert!(!p.should_seek(4250, 1200, Duration::from_millis(900)));
        assert!(p.should_seek(4250, 3300, Duration::from_secs(3)));
        p.playing = false;
        assert_eq!(p.target_at(Duration::from_secs(2)), 4000);
        assert!(!p.should_seek(4000, 3850, Duration::from_secs(3)));
        assert!(p.should_seek(4000, 3600, Duration::from_secs(3)));
    }

    #[test]
    fn wrong_codes_close_pairing() {
        let server = Listener::bind(Ipv4Addr::LOCALHOST).unwrap();
        let (addr, _) = server.code.split_once('/').unwrap();
        for _ in 0..INVALID_LIMIT {
            let mut socket = TcpStream::connect(addr).unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
            let mut greeting = [0; 20];
            socket.read_exact(&mut greeting).unwrap();
            socket.write_all(&[0; 16 + 37]).unwrap();
            assert!(!matches!(socket.read(&mut [0; 1]), Ok(1)), "invalid code was acknowledged");
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while !matches!(server.state(), Link::TooManyAttempts) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(matches!(server.state(), Link::TooManyAttempts));
    }

    #[test]
    fn playback_and_replay_rejection() {
        let ip = Ipv4Addr::LOCALHOST;
        let server = Listener::bind(ip).unwrap();
        let (addr, text) = server.code.split_once('/').unwrap();
        assert_eq!(text.len(), 12);
        let secret = URL_SAFE_NO_PAD.decode(text).unwrap();
        assert_eq!(secret.len(), 9);
        let mut sock = TcpStream::connect(addr).unwrap();
        sock.set_read_timeout(Some(TIMEOUT)).unwrap();
        let mut greeting = [0; 20];
        sock.read_exact(&mut greeting).unwrap();
        assert_eq!(&greeting[..4], MAGIC);
        let phone = [42; 16];
        sock.write_all(&phone).unwrap();
        let key = session_key(&secret, greeting[4..].try_into().unwrap(), &phone);
        let mut frame = vec![1, 1];
        frame.extend_from_slice(&42_000i64.to_be_bytes());
        frame.extend_from_slice(b"M7lc1UVf-VE");
        key.seal_in_place_append_tag(nonce(0, 0), aead::Aad::from(CONTEXT), &mut frame).unwrap();
        sock.write_all(&frame).unwrap();
        let mut ack = [0; 16];
        sock.read_exact(&mut ack).unwrap();
        assert!(key.open_in_place(nonce(1, 0), aead::Aad::from(CONTEXT), &mut ack).unwrap().is_empty());
        for _ in 0..200 {
            if matches!(server.state(), Link::Linked(Some(_))) { break; }
            thread::sleep(Duration::from_millis(10));
        }
        let Link::Linked(Some((state, _))) = server.state() else { panic!("missing state"); };
        assert_eq!(state, Playback { video: Some("M7lc1UVf-VE".into()), playing: true, position_ms: 42_000 });
        sock.write_all(&frame).unwrap();
        for _ in 0..200 {
            if matches!(server.state(), Link::Reconnecting) { break; }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(matches!(server.state(), Link::Reconnecting));
    }
}

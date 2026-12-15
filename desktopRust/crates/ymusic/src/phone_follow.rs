//! One-way control of the desktop player by the explicitly paired phone. Windows only.

use std::{net::{IpAddr, UdpSocket}, time::{Duration, Instant}};
use gpui_kit::*;
use ym_phone_follow::{Link, Listener, Playback as PhoneState};
use crate::playback::{Playback, QueueItem};

pub const QUEUE_ID: &str = "phone-follow";
const CHECK: Duration = Duration::from_millis(250);

pub struct PhoneFollow {
    playback: Entity<Playback>,
    listener: Option<Listener>,
    poll: Option<Task<()>>,
    label: String,
    owned: bool,
    was_video: bool,
    was_rate_locked: bool,
    last_seek: Instant,
}

impl PhoneFollow {
    pub fn new(playback: Entity<Playback>) -> Self {
        Self { playback, listener: None, poll: None, label: "Pair a phone on the same Wi-Fi".into(),
            owned: false, was_video: false, was_rate_locked: false, last_seek: Instant::now() }
    }

    pub fn active(&self) -> bool { self.listener.is_some() }

    pub fn label(&self) -> &str { &self.label }

    pub fn pairing_code(&self) -> Option<&str> {
        let listener = self.listener.as_ref()?;
        matches!(listener.state(), Link::Pairing).then_some(listener.code.as_str())
    }


    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        if self.active() {
            self.finish("Disconnected", cx);
            return;
        }
        // UDP connect only selects the OS's local IPv4 interface; nothing is sent.
        let local = (|| {
            let route = UdpSocket::bind("0.0.0.0:0")?;
            route.connect("192.0.2.1:9")?;
            match route.local_addr()?.ip() {
                IpAddr::V4(ip) => Listener::start(ip),
                _ => Err(std::io::Error::other("No private IPv4 address")),
            }
        })();
        let listener = match local {
            Ok(listener) => listener,
            Err(_) => { self.set_label("No private LAN address. Check Wi-Fi or your VPN.", cx); return; }
        };
        self.set_label("Waiting to pair. The code expires in three minutes.", cx);
        self.listener = Some(listener);
        self.poll = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(CHECK).await;
                if !this.update(cx, |follow, cx| follow.tick(cx)).unwrap_or(false) { break; }
            }
        }));
    }

    fn set_label(&mut self, label: &str, cx: &mut Context<Self>) {
        if self.label != label {
            self.label = label.to_owned();
            cx.notify();
        }
    }

    fn finish(&mut self, label: &str, cx: &mut Context<Self>) {
        self.listener = None;
        if self.owned {
            self.playback.update(cx, |player, cx| {
                if player.queue_id == QUEUE_ID { player.pause(cx); }
                player.set_rate_locked(self.was_rate_locked, cx);
                if player.queue_id == QUEUE_ID { player.set_video(self.was_video, cx); }
            });
            self.owned = false;
        }
        self.set_label(label, cx);
    }

    fn tick(&mut self, cx: &mut Context<Self>) -> bool {
        let player = self.playback.read(cx);
        if self.owned && player.queue_id != QUEUE_ID {
            self.finish("Disconnected: PC playback changed", cx);
            return false;
        }
        let Some(link) = self.listener.as_ref().map(Listener::state) else { return false; };
        match link {
            Link::TooManyAttempts => {
                self.finish("Too many attempts. Start pairing for a fresh code.", cx);
                return false;
            }
            Link::Closed => {
                self.finish("Link ended. Start pairing for a new code.", cx);
                return false;
            }
            Link::Pairing => {}
            Link::Reconnecting | Link::Linked(None) => {
                self.pause(cx);
                self.set_label("Waiting for the phone…", cx);
            }
            Link::Linked(Some((_, received))) if received.elapsed() > Duration::from_millis(1600) => {
                self.pause(cx);
                self.set_label("Waiting for the phone…", cx);
            }
            Link::Linked(Some((state, received))) => self.apply(state, received, cx),
        }
        true
    }

    fn pause(&self, cx: &mut Context<Self>) {
        if self.owned && self.playback.read(cx).play_when_ready() {
            self.playback.update(cx, |player, cx| player.pause(cx));
        }
    }

    fn apply(&mut self, remote: PhoneState, received: Instant, cx: &mut Context<Self>) {
        let Some(video) = remote.video.as_ref() else {
            self.pause(cx);
            self.set_label("Linked. Play a YouTube track on your phone.", cx);
            return;
        };
        let pc = self.playback.read(cx);
        let new_track = !self.owned || pc.current().and_then(QueueItem::video_id) != Some(video.as_str());
        let target = remote.target_at(received.elapsed());
        if new_track {
            if !self.owned {
                self.owned = true;
                self.was_video = pc.video;
                self.was_rate_locked = pc.rate_locked;
            }
            self.last_seek = Instant::now();
            self.playback.update(cx, |player, cx| {
                player.set_rate_locked(true, cx);
                player.set_video(false, cx);
                player.set_phone_follow_track(video.clone(), target, remote.playing, cx);
            });
        } else {
            let playing = pc.play_when_ready();
            let seek = pc.seekable && !pc.is_buffering_or_loading()
                && remote.should_seek(target, pc.position_ms, self.last_seek.elapsed());
            let disable_video = pc.video;
            if seek { self.last_seek = Instant::now(); }
            if seek || disable_video || playing != remote.playing {
                self.playback.update(cx, |player, cx| {
                    if disable_video { player.set_video(false, cx); }
                    if !remote.playing && playing { player.pause(cx); }
                    if seek {
                        let target = if player.duration_ms > 0 { target.min(player.duration_ms) } else { target };
                        player.seek(target, cx);
                    }
                    if remote.playing && !playing { player.play(cx); }
                });
            }
        }
        self.set_label(if remote.playing { "Linked · Playing from phone" } else { "Linked · Phone paused or buffering" }, cx);
    }
}

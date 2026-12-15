use std::{env, fs, io::Write, net::Ipv4Addr, thread, time::{Duration, Instant}};
use ym_phone_follow::{Link, Listener, Playback};

fn main() {
    let mut args = env::args().skip(1);
    let listener = Listener::start(args.next().unwrap().parse::<Ipv4Addr>().unwrap()).unwrap();
    let path = args.next().unwrap();
    fs::File::create(path).unwrap().write_all(listener.code.as_bytes()).unwrap();
    let mut states: Vec<Playback> = Vec::new();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(8) {
        match listener.state() {
            Link::Linked(Some((state, _))) if states.last() != Some(&state) => states.push(state),
            Link::Closed => break,
            _ => {},
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert!(matches!(listener.state(), Link::Closed), "missing disconnect");
    assert_eq!(states, [
        Playback { video: Some("M7lc1UVf-VE".into()), position_ms: 42000, playing: true },
        Playback { video: Some("M7lc1UVf-VE".into()), position_ms: 42500, playing: false },
        Playback { video: Some("kJQP7kiw5Fk".into()), position_ms: 13000, playing: true },
        Playback { video: None, position_ms: 0, playing: false },
    ]);
    println!("Rust: authenticated and verified all four playback states and disconnect");
}

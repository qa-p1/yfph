//! A party with made-up browsers.

use std::net::TcpStream;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tungstenite::{Message, WebSocket};

use yfph_engine::gamepad::{buttons, Pad, PadState};
use yfph_engine::media::host::OpenPad;
use yfph_engine::party::{Event, Mode, Party, Wish, MOST};

struct Friend(WebSocket<TcpStream>);

impl Friend {
    fn come(p: &Party, key: &str, me: &str) -> Self {
        let s = TcpStream::connect(("127.0.0.1", p.port)).unwrap();
        s.set_read_timeout(Some(Duration::from_millis(1_500)))
            .unwrap();
        let url = format!("ws://127.0.0.1:{}/play?k={key}&me={me}-{me}-{me}", p.port);
        Self(tungstenite::client(url, s).unwrap().0)
    }

    fn say(&mut self, v: Value) {
        self.0.send(Message::text(v.to_string())).unwrap();
    }

    /// The next message, or the number of a goodbye.
    fn hear(&mut self) -> Result<Value, u16> {
        loop {
            match self.0.read().expect("something is said") {
                Message::Text(t) => return Ok(serde_json::from_str(&t).unwrap()),
                Message::Close(c) => return Err(c.map_or(0, |c| c.code.into())),
                _ => {}
            }
        }
    }

    fn hear_kind(&mut self, t: &str) -> Value {
        loop {
            let v = self.hear().unwrap();
            if v["t"] == t {
                return v;
            }
        }
    }
}

#[derive(Default)]
struct Seen {
    pads: Vec<Arc<Mutex<Vec<PadState>>>>,
    board: Vec<Value>,
}

struct Rec(
    Arc<Mutex<Vec<PadState>>>,
    tokio::sync::watch::Receiver<(u8, u8)>,
);
impl Pad for Rec {
    fn set(&mut self, s: &PadState) {
        self.0.lock().unwrap().push(*s);
    }
    fn rumble(&self) -> tokio::sync::watch::Receiver<(u8, u8)> {
        self.1.clone()
    }
}

async fn party(
    wish: Wish,
) -> (
    Party,
    Arc<Mutex<Seen>>,
    tokio::sync::watch::Sender<(u8, u8)>,
) {
    let seen = Arc::new(Mutex::new(Seen::default()));
    let (shake, rumble) = tokio::sync::watch::channel((0, 0));
    let to = Arc::clone(&seen);
    let pads: OpenPad = Arc::new(move || {
        let got = Arc::new(Mutex::new(Vec::new()));
        to.lock().unwrap().pads.push(Arc::clone(&got));
        Ok(Box::new(Rec(got, rumble.clone())))
    });
    let to = Arc::clone(&seen);
    let p = Party::open(wish, pads, move |e| {
        if let Event::Board(v) = e {
            to.lock().unwrap().board.push(v);
        }
    });
    (p.await.unwrap(), seen, shake)
}

fn until(what: &str, f: impl Fn() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(8), "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn wish(mode: Mode) -> Wish {
    Wish {
        mode,
        started: true,
        ..Wish::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_gets_in_without_the_key_and_a_reload_keeps_the_seat() {
    let (p, ..) = party(Wish::default()).await;
    assert_eq!(Friend::come(&p, "wrong", "ann").hear(), Err(4001));
    let key = p.key().to_owned();
    let mut ann = Friend::come(&p, &key, "ann");
    let you = ann.hear().unwrap();
    assert_eq!(
        (you["n"].as_u64(), you["started"].as_bool()),
        (Some(2), Some(false))
    );
    let mut ben = Friend::come(&p, &key, "ben");
    assert_eq!(ben.hear().unwrap()["n"], 3);
    drop(ann);
    until("ann is gone", || !p.players()[0].here);
    let mut ann = Friend::come(&p, &key, "ann");
    assert_eq!(ann.hear().unwrap()["n"], 2);
    // The same phone in a second tab: the older one ends, and the seat stays taken.
    let mut again = Friend::come(&p, &key, "ann");
    assert_eq!(again.hear().unwrap()["n"], 2);
    assert_eq!(ann.hear(), Err(4004));
    assert!(p.players()[0].here);
    // Eight with the host.
    let mut rest: Vec<Friend> = (4..=MOST)
        .map(|n| Friend::come(&p, &key, &format!("p{n}")))
        .collect();
    for r in &mut rest {
        r.hear().unwrap();
    }
    assert_eq!(Friend::come(&p, &key, "late").hear(), Err(4002));
    // Whoever was taken out does not come back, and somebody else can.
    p.remove(3);
    assert_eq!(ben.hear(), Err(4003));
    assert_eq!(Friend::come(&p, &key, "ben").hear(), Err(4003));
    assert_eq!(Friend::come(&p, &key, "late").hear().unwrap()["n"], 3);
    let port = p.port;
    drop(p);
    assert_eq!(again.hear(), Err(4005));
    until("closed", || {
        TcpStream::connect(("127.0.0.1", port)).is_err()
    });
}

#[tokio::test(flavor = "multi_thread")]
async fn every_friend_is_a_controller_and_lets_go_when_gone() {
    let (p, seen, shake) = party(Wish::default()).await;
    let key = p.key().to_owned();
    let mut ann = Friend::come(&p, &key, "ann");
    ann.hear().unwrap();
    let a = json!({ "t": "pad", "buttons": buttons::A, "lx": 32767, "ly": 0, "rx": 0, "ry": 0, "lt": 0, "rt": 255 });
    // Nothing counts before the start.
    ann.say(a.clone());
    std::thread::sleep(Duration::from_millis(100));
    assert!(seen.lock().unwrap().pads.is_empty());
    p.set(wish(Mode::Gamepad));
    assert_eq!(ann.hear_kind("you")["started"], true);
    ann.say(a.clone());
    let pad = |i: usize| seen.lock().unwrap().pads.get(i).cloned();
    let last = |i: usize| pad(i).and_then(|p| p.lock().unwrap().last().copied());
    until("pressed", || {
        last(0).is_some_and(|s| s.buttons == buttons::A && s.lx > 32_000)
    });
    shake.send((0, 200)).unwrap();
    assert_eq!(ann.hear_kind("rumble")["v"], 200);
    let mut ben = Friend::come(&p, &key, "ben");
    ben.say(json!({ "t": "pick", "mode": "two" }));
    until("ben has two buttons", || p.players()[1].mode == Mode::Two);
    ben.say(json!({ "t": "pad", "buttons": buttons::B, "lx": 0, "ly": 0, "rx": 0, "ry": 0, "lt": 0, "rt": 0 }));
    until("a second one", || {
        last(1).is_some_and(|s| s.buttons == buttons::B)
    });
    // Broken messages are only ignored.
    ben.say(json!({ "t": "pad", "buttons": "all" }));
    ben.say(json!({ "t": "nothing like this" }));
    drop(ben);
    until("let go", || last(1) == Some(PadState::neutral()));
    ann.say(a);
    until("ann plays on", || {
        last(0).is_some_and(|s| s.buttons == buttons::A)
    });
    // The host says that nobody chooses any more.
    p.set(Wish {
        pick: false,
        ..wish(Mode::Buzzer)
    });
    until("let go", || last(0) == Some(PadState::neutral()));
    ann.say(json!({ "t": "pick", "mode": "wheel" }));
    std::thread::sleep(Duration::from_millis(100));
    assert!(p.players().iter().all(|p| p.mode == Mode::Buzzer));
}

#[tokio::test(flavor = "multi_thread")]
async fn two_presses_five_milliseconds_apart_give_one_winner() {
    let (p, ..) = party(wish(Mode::Buzzer)).await;
    let key = p.key().to_owned();
    let mut all: Vec<Friend> = ["ann", "ben"]
        .iter()
        .map(|n| Friend::come(&p, &key, n))
        .collect();
    for f in &mut all {
        f.hear().unwrap();
    }
    all[1].say(json!({ "t": "buzz" }));
    std::thread::sleep(Duration::from_millis(5));
    all[0].say(json!({ "t": "buzz" }));
    // On a busy computer the later one may arrive first. But there is one, and all see the same.
    let first = all[0].hear_kind("buzz")["n"].clone();
    assert_eq!(all[1].hear_kind("buzz")["n"], first);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(p.winner().map(|n| json!(n)), Some(first));
    p.again();
    assert_eq!(p.winner(), None);
    all[0].hear_kind("again");
    all[0].say(json!({ "t": "buzz" }));
    until("the next round", || p.winner() == Some(2));
    // Without the lock the last press shows.
    p.set(Wish {
        lock: false,
        ..wish(Mode::Buzzer)
    });
    all[0].say(json!({ "t": "buzz" }));
    until("ann", || p.winner() == Some(2));
    all[1].say(json!({ "t": "buzz" }));
    until("ben", || p.winner() == Some(3));
}

#[tokio::test(flavor = "multi_thread")]
async fn drawings_come_on_one_board() {
    let (p, seen, _) = party(Wish::default()).await;
    let key = p.key().to_owned();
    p.set(wish(Mode::Draw));
    let mut ann = Friend::come(&p, &key, "ann");
    ann.hear().unwrap();
    ann.say(json!({ "t": "line", "id": 1, "w": 9.0, "p": [0.5, 0.5, 7.0, -3.0] }));
    ann.say(json!({ "t": "more", "id": 1, "p": [0.25, 0.25, 0.3] }));
    until("three", || seen.lock().unwrap().board.len() == 3);
    let b = seen.lock().unwrap().board.clone();
    assert_eq!(b[0]["do"], "open");
    assert_eq!(b[1]["s"]["ink"], "sun");
    assert_eq!(
        b[1]["s"]["pts"][3], 1.0,
        "nobody draws outside of the board"
    );
    assert_eq!(b[1]["s"]["pts"][4], 0.0);
    assert_eq!(b[1]["s"]["w"], 0.03);
    assert_eq!(b[2]["id"], b[1]["s"]["id"]);
    assert_eq!(b[2]["pts"].as_array().unwrap().len(), 3);
}

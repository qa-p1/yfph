//! Sharing to a class, and one keyboard for two computers.

use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

use yfph_engine::edge::{ControlTarget, EdgeHandoff, ScreenEdge};
use yfph_engine::input::RecordingInput;
use yfph_engine::media::frame::Frame;
use yfph_engine::wall::class::{pace, Class, MOST_VIEWERS};

/// The first line of the answer to a page or a socket.
async fn ask(port: u16, path: &str) -> TcpStream {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let head = format!(
        "GET {path} HTTP/1.1\r\nHost: x\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\
         Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
    );
    s.write_all(head.as_bytes()).await.unwrap();
    s
}

/// Reads the head of the answer and then one message: its kind and its bytes.
async fn message(s: &mut BufReader<TcpStream>) -> (u8, Vec<u8>) {
    let head = [s.read_u8().await.unwrap(), s.read_u8().await.unwrap()];
    let len = match head[1] {
        126 => u64::from(s.read_u16().await.unwrap()),
        127 => s.read_u64().await.unwrap(),
        n => u64::from(n),
    };
    let mut body = vec![0; len as usize];
    s.read_exact(&mut body).await.unwrap();
    (head[0] & 15, body)
}

async fn look(port: u16, key: &str) -> BufReader<TcpStream> {
    let mut s = BufReader::new(ask(port, &format!("/look?k={key}")).await);
    let mut line = String::new();
    s.read_line(&mut line).await.unwrap();
    assert!(line.contains("101"), "{line}");
    while line != "\r\n" {
        line.clear();
        s.read_line(&mut line).await.unwrap();
    }
    s
}

fn grey(shade: u8) -> Arc<Frame> {
    let mut f = Frame::new_blank(320, 180, 0);
    f.y.fill(shade);
    Arc::new(f)
}

#[tokio::test]
async fn thirty_browsers_look_and_the_next_one_hears_that_it_is_full() {
    let class = Class::open(|_| {}).await.unwrap();
    // Nothing moves, and still the first one sees something.
    class.push(grey(200));

    let mut first = look(class.port, &class.key).await;
    let (kind, jpg) = message(&mut first).await;
    assert_eq!(kind, 2);
    let img = image::load_from_memory(&jpg).unwrap().into_rgb8();
    assert_eq!((img.width(), img.height()), (320, 180));
    // 200 in the video range is this grey on a screen.
    assert!(img.get_pixel(9, 9).0.iter().all(|c| c.abs_diff(214) < 4));

    // A wrong key is told so.
    let (kind, why) = message(&mut look(class.port, "no").await).await;
    assert_eq!((kind, u16::from_be_bytes([why[0], why[1]])), (8, 4001));

    let mut all = vec![first];
    for _ in 1..MOST_VIEWERS {
        let mut s = look(class.port, &class.key).await;
        assert_eq!(message(&mut s).await.0, 2);
        all.push(s);
    }
    assert_eq!(class.viewers(), MOST_VIEWERS);
    let (kind, why) = message(&mut look(class.port, &class.key).await).await;
    assert_eq!((kind, u16::from_be_bytes([why[0], why[1]])), (8, 4002));

    // One leaves, so there is a seat again.
    drop(all.pop());
    for _ in 0..100 {
        if class.viewers() < MOST_VIEWERS {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(message(&mut look(class.port, &class.key).await).await.0, 2);

    // When the class ends, nobody can look any more.
    let port = class.port;
    drop(class);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(TcpStream::connect(("127.0.0.1", port)).await.is_err());
}

#[test]
fn large_classes_get_fewer_pictures() {
    assert!(pace(6) > pace(7));
}

#[test]
fn p3_edge_handoff_200ms_push_and_return_releases_all_keys_on_ctrl_alt_home_and_sleep() {
    let t0 = Instant::now();
    let mut edge = EdgeHandoff::new(
        ScreenEdge::Right,
        "laptop-2",
        RecordingInput::default(),
        RecordingInput::default(),
    );

    // Brief 100 ms brush against edge does NOT switch yet
    assert!(!edge.feed_edge_push(true, t0));
    assert!(!edge.feed_edge_push(true, t0 + Duration::from_millis(100)));
    assert_eq!(edge.target(), &ControlTarget::Local);

    // Sustained 200 ms push switches to peer and releases local keys
    assert!(edge.feed_edge_push(true, t0 + Duration::from_millis(200)));
    assert_eq!(
        edge.target(),
        &ControlTarget::Remote {
            computer_id: "laptop-2".to_string()
        }
    );

    // Hold a key on remote, then peer sleeps -> instant return + remote released!
    edge.send_key(0x04, true, false, false);
    edge.on_peer_slept();
    assert_eq!(edge.target(), &ControlTarget::Local);
    assert!(edge.remote().held_keys.is_empty());
    assert!(edge.local().held_keys.is_empty());

    // Push again and press Ctrl+Alt+Home -> instant return to local!
    assert!(
        edge.feed_edge_push(true, t0 + Duration::from_millis(500))
            || edge.feed_edge_push(true, t0 + Duration::from_millis(750))
    );
    assert!(matches!(edge.target(), ControlTarget::Remote { .. }));
    edge.send_key(0x05, true, false, false);
    edge.send_key(0x4A, true, true, true); // Ctrl+Alt+Home
    assert_eq!(edge.target(), &ControlTarget::Local);
    assert!(edge.remote().held_keys.is_empty());
}

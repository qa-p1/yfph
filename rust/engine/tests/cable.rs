//! An Android phone on a cable with USB debugging (K1). Alone in its file, because the door on the phone has one number.

mod support;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::json;
use support::desk::*;
use tokio::net::{TcpListener, TcpStream};
use yfph_core::model::{RoleId, RoleRun};
use yfph_core::offer::TUNNEL;

#[tokio::test(flavor = "multi_thread")]
async fn the_cable_goes_first_and_pulling_it_keeps_the_camera() {
    let d = desk("cable").await;
    // What `adb` does: everything that comes to the door of the phone goes to the computer.
    let port = d.session.local_port();
    let door = TcpListener::bind(TUNNEL).await.expect("the door");
    let used = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&used);
    let cable = tokio::spawn(async move {
        let mut on = tokio::task::JoinSet::new();
        while let Ok((mut from, _)) = door.accept().await {
            count.fetch_add(1, Ordering::Relaxed);
            on.spawn(async move {
                if let Ok(mut to) = TcpStream::connect(("127.0.0.1", port)).await {
                    let _ = tokio::io::copy_bidirectional(&mut from, &mut to).await;
                }
            });
        }
    });
    let p = d.phone("pixel").await;
    // Once to look whether it is open, and once for the link.
    assert!(used.load(Ordering::Relaxed) >= 2, "it came another way");
    let via = || d.session.state().devices[0].via.clone();
    until("it says so", || via().as_deref() == Some("USB")).await;
    p.role("role.start", "camera", json!({"res": 720})).await;
    until("pictures", || d.got.lock().unwrap().pictures.len() > 5).await;

    let pulled = Instant::now();
    cable.abort();
    until("the phone comes another way", || {
        p.local().iter().filter(|l| *l == "start camera").count() == 2
            && d.run("pixel", RoleId::Camera) == RoleRun::On
    })
    .await;
    let n = d.got.lock().unwrap().pictures.len();
    until("new pictures", || {
        d.got.lock().unwrap().pictures.len() > n + 5
    })
    .await;
    let took = pulled.elapsed();
    println!("back after {took:?}");
    assert!(took < Duration::from_secs(3), "{took:?}");
    assert!(d.got.lock().unwrap().cam_open, "the call kept its camera");
}

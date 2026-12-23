use std::cell::RefCell;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use ashpd::desktop::screencast::{
    CursorMode, Screencast, SelectSourcesOptions, SourceType, StartCastOptions,
};
use ashpd::desktop::PersistMode;
use pipewire as pw;
use pw::spa;
use pw::spa::param::video::VideoFormat;

const NO: i32 = 3;

pub fn run(args: impl Iterator<Item = String>) -> i32 {
    let (mut extra, mut token) = (false, None);
    let mut args = args;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--virtual" => extra = true,
            "--token" => token = args.next(),
            _ => {}
        }
    }
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => return fail(&e),
    };
    // The session must live as long as the pictures.
    let (fd, node, _session) = match rt.block_on(ask(extra, token.as_deref())) {
        Ok(v) => v,
        Err(ashpd::Error::Response(_)) => return NO,
        Err(e) => return fail(&e),
    };
    match pictures(fd, node) {
        Ok(()) => 0,
        Err(e) => fail(&e),
    }
}

fn fail(e: &dyn std::fmt::Display) -> i32 {
    eprintln!("{e}");
    1
}

async fn ask(
    extra: bool,
    token: Option<&str>,
) -> ashpd::Result<(OwnedFd, u32, ashpd::desktop::Session<Screencast>)> {
    let cast = Screencast::new().await?;
    let session = cast.create_session(Default::default()).await?;
    let kind = if extra {
        SourceType::VIRTUAL
    } else {
        SourceType::MONITOR
    };
    cast.select_sources(
        &session,
        SelectSourcesOptions::default()
            .set_cursor_mode(CursorMode::EMBEDDED)
            .set_sources(kind)
            .set_multiple(false)
            .set_restore_token(token)
            .set_persist_mode(PersistMode::ExplicitlyRevoked),
    )
    .await?;
    let got = cast
        .start(&session, None, StartCastOptions::default())
        .await?
        .response()?;
    if let Some(t) = got.restore_token() {
        println!("token {t}");
    }
    if let Some(s) = got.streams().first() {
        if let (Some((x, y)), Some((w, h))) = (s.position(), s.size()) {
            println!("at {x} {y} {w} {h}");
        }
    }
    let node = got
        .streams()
        .first()
        .map(|s| s.pipe_wire_node_id())
        .ok_or(ashpd::Error::NoResponse)?;
    let fd = cast
        .open_pipe_wire_remote(&session, Default::default())
        .await?;
    Ok((fd, node, session))
}

/// Memory that the engine reads the pictures from.
struct Shared {
    fd: OwnedFd,
    at: *mut u8,
    len: usize,
    path: String,
}

impl Shared {
    fn new(len: usize, turn: u32) -> std::io::Result<Self> {
        let path = format!("/yfph-screen-{}-{turn}\0", std::process::id());
        // SAFETY: `path` ends with a zero; the result is checked.
        let raw = unsafe {
            libc::shm_open(
                path.as_ptr().cast(),
                libc::O_CREAT | libc::O_EXCL | libc::O_RDWR,
                0o600 as libc::mode_t,
            )
        };
        if raw < 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: `raw` is a new file that nobody else owns.
        let fd = unsafe { OwnedFd::from_raw_fd(raw) };
        // SAFETY: plain calls on our own file; the results are checked.
        let at = unsafe {
            if libc::ftruncate(fd.as_raw_fd(), len as libc::off_t) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            libc::mmap(
                std::ptr::null_mut(),
                len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd.as_raw_fd(),
                0,
            )
        };
        if at == libc::MAP_FAILED {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Self {
            fd,
            at: at.cast(),
            len,
            path,
        })
    }

    fn put(&mut self, data: &[u8]) {
        let n = data.len().min(self.len);
        // SAFETY: both are at least `n` bytes and do not overlap. The engine reads only after the
        // line is written and before it answers.
        unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), self.at, n) };
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        let _ = &self.fd;
        // SAFETY: `at` and `len` are from `mmap`; `path` ends with a zero.
        unsafe {
            libc::munmap(self.at.cast(), self.len);
            libc::shm_unlink(self.path.as_ptr().cast());
        }
    }
}

#[derive(Default)]
struct State {
    format: spa::param::video::VideoInfoRaw,
    shared: Option<Shared>,
    turn: u32,
}

fn pictures(fd: OwnedFd, node: u32) -> Result<(), pw::Error> {
    pw::init();
    let main = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&main, None)?;
    let core = context.connect_fd_rc(fd, None)?;
    let stream = pw::stream::StreamBox::new(
        &core,
        "yfph",
        pw::properties::properties! {
            *pw::keys::MEDIA_TYPE => "Video",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => "Screen",
        },
    )?;

    // The engine took the last picture.
    let ready = Arc::new(AtomicBool::new(true));
    let (gone_tx, gone_rx) = pw::channel::channel::<()>();
    {
        let ready = Arc::clone(&ready);
        std::thread::spawn(move || {
            let mut input = std::io::stdin().lock();
            let mut one = [0u8; 1];
            while matches!(input.read(&mut one), Ok(1)) {
                ready.store(true, Ordering::Release);
            }
            let _ = gone_tx.send(());
        });
    }
    let _gone = gone_rx.attach(main.loop_(), {
        let main = main.clone();
        move |()| main.quit()
    });

    let state = Rc::new(RefCell::new(State::default()));
    let ended = main.clone();
    let _listener = stream
        .add_local_listener_with_user_data(state)
        .state_changed(move |_, _, _, new| {
            if matches!(
                new,
                pw::stream::StreamState::Error(_) | pw::stream::StreamState::Unconnected
            ) {
                ended.quit();
            }
        })
        .param_changed(|_, state, id, param| {
            let Some(param) = param else { return };
            if id == spa::param::ParamType::Format.as_raw() {
                let _ = state.borrow_mut().format.parse(param);
            }
        })
        .process(move |stream, state| {
            let Some(mut buffer) = stream.dequeue_buffer() else {
                return;
            };
            let Some(d) = buffer.datas_mut().first_mut() else {
                return;
            };
            let (stride, size, from) = {
                let c = d.chunk();
                (
                    c.stride().max(0) as usize,
                    c.size() as usize,
                    c.offset() as usize,
                )
            };
            // An empty one only moves the pointer.
            if size == 0 || !ready.load(Ordering::Acquire) {
                return;
            }
            let mut st = state.borrow_mut();
            let wh = st.format.size();
            let swap = matches!(
                st.format.format(),
                VideoFormat::RGBx | VideoFormat::RGBA | VideoFormat::xBGR | VideoFormat::ABGR
            );
            let Some(data) = d.data().and_then(|d| d.get(from..from + size)) else {
                return;
            };
            if st.shared.as_ref().is_none_or(|s| s.len < size) {
                st.turn += 1;
                let turn = st.turn;
                st.shared = Shared::new(size, turn).map_err(|e| fail(&e)).ok();
            }
            let Some(shared) = st.shared.as_mut() else {
                return;
            };
            if swap {
                let mut own = data.to_vec();
                for px in own.chunks_exact_mut(4) {
                    px.swap(0, 2);
                }
                shared.put(&own);
            } else {
                shared.put(data);
            }
            ready.store(false, Ordering::Release);
            let mut out = std::io::stdout().lock();
            let _ = writeln!(
                out,
                "pic {} {} {} {stride}",
                shared.path.trim_end_matches('\0'),
                wh.width,
                wh.height
            );
            let _ = out.flush();
        })
        .register()?;

    let offer = spa::pod::object!(
        spa::utils::SpaTypes::ObjectParamFormat,
        spa::param::ParamType::EnumFormat,
        spa::pod::property!(
            spa::param::format::FormatProperties::MediaType,
            Id,
            spa::param::format::MediaType::Video
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::MediaSubtype,
            Id,
            spa::param::format::MediaSubtype::Raw
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoFormat,
            Choice,
            Enum,
            Id,
            VideoFormat::BGRx,
            VideoFormat::BGRx,
            VideoFormat::BGRA,
            VideoFormat::RGBx,
            VideoFormat::RGBA
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoSize,
            Choice,
            Range,
            Rectangle,
            spa::utils::Rectangle {
                width: 1920,
                height: 1080
            },
            spa::utils::Rectangle {
                width: 1,
                height: 1
            },
            spa::utils::Rectangle {
                width: 8192,
                height: 8192
            }
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoFramerate,
            Choice,
            Range,
            Fraction,
            spa::utils::Fraction { num: 60, denom: 1 },
            spa::utils::Fraction { num: 0, denom: 1 },
            spa::utils::Fraction { num: 240, denom: 1 }
        ),
    );
    let raw = spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &spa::pod::Value::Object(offer),
    )
    .map_err(|_| pw::Error::CreationFailed)?
    .0
    .into_inner();
    let pod = spa::pod::Pod::from_bytes(&raw).ok_or(pw::Error::CreationFailed)?;
    stream.connect(
        spa::utils::Direction::Input,
        Some(node),
        pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS,
        &mut [pod],
    )?;
    main.run();
    Ok(())
}

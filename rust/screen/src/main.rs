//! Asks the desktop portal for a screen and hands its pictures to the engine.
//!
//! `yfph-screen [--virtual] [--token T]`. It writes lines: `token T` once, `pic PATH W H STRIDE`
//! for each picture, which is in shared memory. The engine answers each picture with one byte
//! before the next one comes. Exit code 3: the person said no.

#[cfg(target_os = "linux")]
mod take;

#[cfg(target_os = "linux")]
fn main() {
    std::process::exit(take::run(std::env::args().skip(1)));
}

#[cfg(not(target_os = "linux"))]
fn main() {
    std::process::exit(2);
}

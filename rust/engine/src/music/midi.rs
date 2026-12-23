//! Notes for other music programs: a MIDI port of our own on macOS and Linux. Windows has none for
//! apps, so there a loopback port that the person has is used.

/// Somewhere that MIDI goes. It closes when it is dropped.
pub trait Port: Send {
    fn send(&mut self, msg: &[u8]);
}

pub trait Ports: Send + Sync {
    /// Whether this system lets us make a port that other programs see as `yfph`.
    fn own(&self) -> bool;
    /// The ports of others: synthesizers on a cable, loopback ports.
    fn names(&self) -> Vec<String>;
    /// `None` opens our own.
    fn open(&self, name: Option<&str>) -> Result<Box<dyn Port>, String>;
}

pub struct System;

struct Real(midir::MidiOutputConnection);

impl Port for Real {
    fn send(&mut self, msg: &[u8]) {
        if let Err(e) = self.0.send(msg) {
            log::debug!("midi: {e}");
        }
    }
}

fn out() -> Result<midir::MidiOutput, String> {
    midir::MidiOutput::new("yfph").map_err(|e| {
        log::info!("midi: {e}");
        "This computer has no MIDI.".to_owned()
    })
}

/// Windows adds a number to each name.
fn real(name: &str) -> &str {
    name.trim()
}

impl Ports for System {
    fn own(&self) -> bool {
        cfg!(unix)
    }

    fn names(&self) -> Vec<String> {
        let Ok(o) = out() else { return Vec::new() };
        let mut all: Vec<String> = o
            .ports()
            .iter()
            .filter_map(|p| o.port_name(p).ok())
            .map(|n| real(&n).to_owned())
            // The first one only plays into nothing, the second is the poor piano of Windows.
            .filter(|n| !n.starts_with("Midi Through") && !n.starts_with("yfph"))
            .collect();
        all.dedup();
        all
    }

    fn open(&self, name: Option<&str>) -> Result<Box<dyn Port>, String> {
        let o = out()?;
        let Some(name) = name else {
            #[cfg(unix)]
            {
                use midir::os::unix::VirtualOutput;
                return match o.create_virtual("yfph") {
                    Ok(c) => Ok(Box::new(Real(c))),
                    Err(e) => {
                        log::info!("midi: {e}");
                        Err("This computer has no MIDI.".to_owned())
                    }
                };
            }
            #[cfg(not(unix))]
            return Err("Choose a MIDI port first.".to_owned());
        };
        let port = o
            .ports()
            .into_iter()
            .find(|p| o.port_name(p).is_ok_and(|n| real(&n) == name))
            .ok_or_else(|| format!("{name} is not there."))?;
        match o.connect(&port, "yfph") {
            Ok(c) => Ok(Box::new(Real(c))),
            Err(e) => {
                log::info!("midi: {e}");
                Err(format!("Another program uses {name}."))
            }
        }
    }
}

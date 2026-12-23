//! What is said to use the computer: "click Send", "scroll down", "open Chrome", "type hello".

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Order {
    Click,
    Double,
    Right,
    /// Presses the button and keeps it, and lets it go.
    Hold,
    Drop,
    /// The button, link or field with this name.
    Press(String),
    Scroll(bool),
    Page(bool),
    Top,
    Bottom,
    Keys(Vec<u16>),
    Open(String),
    Type(String),
    Stop,
}

const CTRL: u16 = 0xE0;
const SHIFT: u16 = 0xE1;
const ALT: u16 = 0xE2;
const GUI: u16 = 0xE3;

/// On a Mac the same things have other keys.
fn with_main(mac: bool, key: u16) -> Order {
    Order::Keys(vec![if mac { GUI } else { CTRL }, key])
}

fn whole(s: &str, mac: bool) -> Option<Order> {
    let keys = |k: &[u16]| Some(Order::Keys(k.to_vec()));
    match s {
        "click" | "klick" | "klicken" | "clic" | "haz clic" | "clicca" | "clique" | "tap" => {
            Some(Order::Click)
        }
        "double click" | "doubleclick" | "doppelklick" | "doble clic" | "double clic"
        | "doppio clic" | "clique duplo" => Some(Order::Double),
        "right click" | "rightclick" | "rechtsklick" | "clic derecho" | "clic droit"
        | "clic destro" | "clique direito" => Some(Order::Right),
        "hold" | "drag" | "hold it" | "grab" | "festhalten" | "arrastra" | "maintiens" => {
            Some(Order::Hold)
        }
        "drop" | "let go" | "release" | "loslassen" | "suelta" | "lâche" => Some(Order::Drop),
        "scroll down" | "down" | "nach unten" | "runter" | "baja" | "descends" | "scorri giù"
        | "desce" => Some(Order::Scroll(true)),
        "scroll up" | "up" | "nach oben" | "hoch" | "sube" | "monte" | "scorri su" | "sobe" => {
            Some(Order::Scroll(false))
        }
        "page down" | "next page" | "nächste seite" | "página siguiente" | "page suivante" => {
            Some(Order::Page(true))
        }
        "page up" | "previous page" | "vorige seite" | "página anterior" | "page précédente" => {
            Some(Order::Page(false))
        }
        "go to the top" | "top" | "ganz nach oben" => Some(Order::Top),
        "go to the bottom" | "bottom" | "ganz nach unten" => Some(Order::Bottom),
        "go back" | "back" | "zurück" | "atrás" | "retour" | "indietro" | "voltar" => {
            keys(if mac { &[GUI, 0x2F] } else { &[ALT, 0x50] })
        }
        "go forward" | "forward" | "vorwärts" | "adelante" | "avance" | "avanti" => {
            keys(if mac { &[GUI, 0x30] } else { &[ALT, 0x4F] })
        }
        "press enter" | "enter" | "eingabe" | "intro" | "entrée" | "invio" => keys(&[0x28]),
        "press escape" | "escape" | "cancel" | "abbrechen" | "cancelar" | "annuler" => {
            keys(&[0x29])
        }
        "press tab" | "tab" | "next field" | "nächstes feld" => keys(&[0x2B]),
        "previous field" | "voriges feld" => keys(&[SHIFT, 0x2B]),
        "press space" | "space" | "leertaste" | "espacio" | "espace" => keys(&[0x2C]),
        "press left" | "left" | "links" => keys(&[0x50]),
        "press right" | "right" | "rechts" => keys(&[0x4F]),
        "backspace" | "delete" | "löschen" => keys(&[0x2A]),
        "copy" | "copy that" | "kopieren" | "copia" | "copie" | "copier" => {
            Some(with_main(mac, 0x06))
        }
        "paste" | "paste that" | "einfügen" | "pega" | "colle" | "incolla" => {
            Some(with_main(mac, 0x19))
        }
        "undo" | "undo that" | "rückgängig" | "deshacer" | "annule" | "annulla" => {
            Some(with_main(mac, 0x1D))
        }
        "select all" | "select everything" | "alles auswählen" | "selecciona todo" => {
            Some(with_main(mac, 0x04))
        }
        "save" | "save that" | "speichern" | "guardar" | "enregistre" | "salva" => {
            Some(with_main(mac, 0x16))
        }
        "new tab" | "neuer tab" => Some(with_main(mac, 0x17)),
        "close tab" | "close the tab" | "tab schließen" => Some(with_main(mac, 0x1A)),
        "close window" | "close the window" | "fenster schließen" => {
            keys(if mac { &[GUI, 0x1A] } else { &[ALT, 0x3D] })
        }
        "switch window" | "next window" | "fenster wechseln" => {
            keys(if mac { &[GUI, 0x2B] } else { &[ALT, 0x2B] })
        }
        "stop listening" | "stop voice control" | "hör auf zu hören" => Some(Order::Stop),
        _ => None,
    }
}

/// Everything in one sentence, like "click Save, then scroll down".
pub fn read(text: &str, mac: bool) -> Vec<Order> {
    let mut out = Vec::new();
    // Text to write is taken as it is, with every sign.
    for start in [
        "type ",
        "write ",
        "schreib ",
        "schreibe ",
        "escribe ",
        "écris ",
        "scrivi ",
    ] {
        let t = text.trim();
        if t.to_lowercase().starts_with(start) && t.is_char_boundary(start.len()) {
            let rest = t[start.len()..].trim().trim_end_matches('.').to_owned();
            return if rest.is_empty() {
                out
            } else {
                vec![Order::Type(rest)]
            };
        }
    }
    let low = text.to_lowercase().replace('’', "'");
    for part in low
        .replace(", then ", ".")
        .replace(" and then ", ".")
        .split(['.', ',', '!', '?', ';'])
    {
        let s = part
            .trim()
            .trim_start_matches("then ")
            .trim_start_matches("please ");
        let s = s.trim_end_matches(" please").trim();
        if s.is_empty() {
            continue;
        }
        if let Some(o) = whole(s, mac) {
            out.push(o);
            continue;
        }
        let after = |all: &[&str]| {
            all.iter()
                .find_map(|a| s.strip_prefix(a))
                .map(|r| {
                    r.trim()
                        .trim_start_matches("the ")
                        .trim_matches('"')
                        .to_owned()
                })
                .filter(|r| !r.is_empty())
        };
        if let Some(n) = after(&[
            "click on ",
            "click ",
            "press ",
            "tap ",
            "choose ",
            "klick auf ",
            "klicke auf ",
            "klick ",
            "drück ",
            "haz clic en ",
            "pulsa ",
            "clique sur ",
            "clique em ",
            "clicca su ",
        ]) {
            out.push(Order::Press(n));
        } else if let Some(n) = after(&["open ", "start ", "öffne ", "abre ", "ouvre ", "apri "]) {
            out.push(Order::Open(n));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sentences_become_orders() {
        let r = |s: &str| read(s, false);
        assert_eq!(r("Click."), [Order::Click]);
        assert_eq!(r("Click Send."), [Order::Press("send".into())]);
        assert_eq!(
            r("Click on the \"Sign in\"."),
            [Order::Press("sign in".into())]
        );
        assert_eq!(r("Scroll down, please."), [Order::Scroll(true)]);
        assert_eq!(
            r("Click Save, then scroll down."),
            [Order::Press("save".into()), Order::Scroll(true)]
        );
        assert_eq!(
            r("Type Hello, Ann. How are you?"),
            [Order::Type("Hello, Ann. How are you?".into())]
        );
        assert_eq!(r("Open Chrome."), [Order::Open("chrome".into())]);
        assert_eq!(r("Go back."), [Order::Keys(vec![ALT, 0x50])]);
        assert_eq!(read("Go back.", true), [Order::Keys(vec![GUI, 0x2F])]);
        assert_eq!(r("Klicke auf Senden."), [Order::Press("senden".into())]);
        assert!(
            r("I think that is a good idea.").is_empty(),
            "talk is not an order"
        );
        assert!(r("Thank you.").is_empty());
    }
}

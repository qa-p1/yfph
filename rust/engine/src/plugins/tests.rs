use std::io::Write;
use std::time::{Duration, Instant};

use super::*;

#[derive(Default)]
struct Notes(Mutex<Vec<String>>);

impl Notes {
    fn add(&self, s: String) {
        self.0.lock().unwrap().push(s);
    }
    fn all(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

impl Outside for Notes {
    fn http(
        &self,
        method: &str,
        url: &str,
        host: Option<&str>,
        body: &str,
        _: &str,
    ) -> Result<String, String> {
        self.add(format!("{method} {url} {} {body}", host.unwrap_or("-")));
        Ok(r#"{"on": true}"#.to_owned())
    }
    fn program(&self, name: &str, args: &[String]) -> Result<(), String> {
        self.add(format!("run {name} {}", args.join(" ")));
        Ok(())
    }
    fn own(&self, what: &str) -> Result<(), String> {
        self.add(format!("own {what}"));
        Ok(())
    }
    fn keys(&self, codes: &[u16]) {
        self.add(format!("keys {codes:?}"));
    }
    fn sound(&self, id: &str) -> Result<(), String> {
        self.add(format!("sound {id}"));
        Ok(())
    }
    fn happened(&self, plugin: &str, event: &str) {
        self.add(format!("{plugin} {event}"));
    }
}

struct Place(PathBuf);

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn place(name: &str) -> Place {
    let dir = std::env::temp_dir().join(format!("yfph-plug-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("from")).unwrap();
    Place(dir)
}

/// Adds a plugin with one step `go` and allows everything it asks for.
fn with(name: &str, permissions: &[&str], code: &str) -> (Place, Arc<Plugins>, Arc<Notes>) {
    let at = place(name);
    let from = at.0.join("from");
    let m = json!({
        "id": "try", "name": "Try", "main": "main.lua", "permissions": permissions,
        "steps": [{ "id": "go", "name": "Go" }],
        "triggers": [{ "id": "bell", "name": "The bell rings" }],
        "settings": [{ "id": "host", "name": "Address" }],
    });
    std::fs::write(from.join("plugin.json"), m.to_string()).unwrap();
    std::fs::write(from.join("main.lua"), code).unwrap();
    let notes = Arc::new(Notes::default());
    let all = Plugins::open(&at.0, Arc::clone(&notes) as _);
    all.add(&from).unwrap();
    all.allow("try").unwrap();
    (at, all, notes)
}

fn go(all: &Plugins) -> Result<(), String> {
    all.step("try", "go", &JsonMap::new())
}

#[test]
fn an_endless_loop_is_stopped() {
    let code =
        "yfph.on('go', function() while true do pcall(function() while true do end end) end end)";
    let (_at, all, _) = with("loop", &[], code);
    let t = Instant::now();
    assert!(go(&all).unwrap_err().contains("50 milliseconds"));
    assert!(t.elapsed() < Duration::from_secs(2));
    // It stays stopped, and says why.
    assert!(go(&all).unwrap_err().contains("50 milliseconds"));
    all.set_on("try", true).unwrap();
    assert!(go(&all).is_err());
}

#[test]
fn too_much_memory_is_stopped() {
    let code = "yfph.on('go', function() local s = 'x' for i = 1, 40 do s = s .. s end end)";
    let (_at, all, _) = with("memory", &[], code);
    let e = go(&all).unwrap_err();
    assert!(e.contains("64 MB") || e.contains("50 milli"), "{e}");
}

#[test]
fn nothing_is_there_without_permission() {
    let code = r#"
        assert(io == nil and os == nil and require == nil and load == nil and debug == nil)
        assert(coroutine == nil and package == nil)
        yfph.on('go', function()
            for name, try in pairs({
                read = function() yfph.read('DIR/a.txt') end,
                write = function() yfph.write('DIR/never', 'x') end,
                get = function() yfph.get('http://192.168.1.4/') end,
                run = function() yfph.run('sh', '-c', 'true') end,
                keys = function() yfph.keys('ctrl+c') end,
                sound = function() yfph.sound('applause') end,
                mic = function() yfph.mic('unmute') end,
                camera = function() yfph.camera('on') end,
            }) do
                local ok, why = pcall(try)
                assert(not ok, name .. ' was possible')
                assert(string.find(tostring(why), 'may not'), name .. ': ' .. tostring(why))
            end
        end)
    "#;
    let other = place("none-files");
    std::fs::write(other.0.join("a.txt"), "secret").unwrap();
    let dir = other.0.to_string_lossy().replace('\\', "/");
    let code = code.replace("DIR", &dir);
    let (_at, all, notes) = with("none", &[], &code);
    go(&all).unwrap();
    assert!(notes.all().is_empty());
    assert!(!other.0.join("never").exists());
}

#[test]
fn it_does_what_it_may() {
    let at = place("may-files");
    // Lua reads `\\` as the start of something else, and Windows takes `/` as well.
    let dir = at.0.to_string_lossy().replace('\\', "/");
    std::fs::write(at.0.join("a.txt"), "hello").unwrap();
    std::fs::write(at.0.with_extension("txt"), "secret").unwrap();
    let code = format!(
        r#"
        yfph.on('go', function(a)
            local got = yfph.json(yfph.send('PUT', 'http://' .. yfph.setting('host') .. '/light',
                yfph.text({{ on = true }})))
            assert(got.on == true)
            yfph.keys('ctrl+c')
            yfph.sound('applause')
            yfph.mic('mute')
            yfph.camera('on')
            yfph.run('say', 'hi', a.who or '')
            yfph.trigger('bell')
            yfph.write('{dir}/b.txt', yfph.read('{dir}/a.txt') .. ' there')
            assert(not pcall(yfph.read, '{dir}/../{}'))
        end)
        "#,
        at.0.with_extension("txt")
            .file_name()
            .unwrap()
            .to_string_lossy()
    );
    let folder = format!("folder:{dir}");
    let may = [
        "home",
        "keys",
        "sounds",
        "mic",
        "camera",
        "program:say",
        &folder,
    ];
    let (_p, all, notes) = with("may", &may, &code);
    all.set("try", "host", " 192.168.1.40 ").unwrap();
    let args = JsonMap::from_iter([("who".to_owned(), json!("you"))]);
    all.step("try", "go", &args).unwrap();
    assert_eq!(
        notes.all(),
        [
            r#"PUT http://192.168.1.40:80/light 192.168.1.40 {"on":true}"#,
            "keys [224, 6]",
            "sound applause",
            "own mute_on",
            "own camera_on",
            "run say hi you",
            "try bell",
        ]
    );
    let b = std::fs::read_to_string(at.0.join("b.txt")).unwrap();
    assert_eq!(b, "hello there");
    let _ = std::fs::remove_file(at.0.with_extension("txt"));
}

#[test]
fn a_new_permission_is_asked_for_again_and_removing_leaves_nothing() {
    let code = "yfph.on('go', function() yfph.keys('a') end)";
    let (at, all, notes) = with("again", &["keys"], code);
    go(&all).unwrap();
    let file = at.0.join("from/plugin.json");
    let raw = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, raw.replace(r#"["keys"]"#, r#"["keys","mic"]"#)).unwrap();
    all.add(&at.0.join("from")).unwrap();
    assert!(go(&all).unwrap_err().contains("Allow Try"));
    assert_eq!(all.show()[0]["asks"], json!(["Mute and unmute the mic"]));
    all.allow("try").unwrap();
    go(&all).unwrap();
    assert_eq!(notes.all().len(), 2);
    // The same after a new start.
    drop(all);
    let all = Plugins::open(&at.0, Arc::new(Notes::default()));
    go(&all).unwrap();
    all.set("try", "host", "x").unwrap();
    all.remove("try").unwrap();
    assert!(!at.0.join("plugins/try").exists());
    let kept = std::fs::read_to_string(at.0.join(LIST_FILE)).unwrap();
    assert_eq!(kept.trim(), "{}");
    assert!(go(&all).is_err());
}

#[test]
fn a_zip_works_and_one_that_reaches_out_does_not() {
    let at = place("zip");
    let make = |names: &[(&str, &str)]| {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (n, t) in names {
            z.start_file(*n, zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(t.as_bytes()).unwrap();
        }
        let p = at.0.join("p.zip");
        std::fs::write(&p, z.finish().unwrap().into_inner()).unwrap();
        p
    };
    let all = Plugins::open(&at.0, Arc::new(Notes::default()));
    let m = r#"{"id": "z", "name": "Z"}"#;
    assert_eq!(
        all.add(&make(&[("z-1.0/plugin.json", m), ("z-1.0/a/b.txt", "x")])),
        Ok("z".to_owned())
    );
    assert!(at.0.join("plugins/z/a/b.txt").exists());
    assert!(all
        .add(&make(&[("plugin.json", m), ("../out.txt", "x")]))
        .is_err());
    assert!(!at.0.join("out.txt").exists());
    assert!(all.add(&make(&[("readme.md", m)])).is_err());
}

#[test]
fn mistakes_are_told_plainly() {
    let e = |raw: &str| Manifest::parse(raw).unwrap_err();
    assert!(e("{").contains("line 1"));
    assert!(e(r#"{"id": "../x", "name": "X"}"#).contains("small letters"));
    assert!(e(r#"{"id": "x", "name": "X", "permissions": ["root"]}"#).contains("root"));
    assert!(e(r#"{"id": "x", "name": "X", "main": "../y.lua"}"#).contains("not in the folder"));
    let (_at, all, _) = with(
        "mistake",
        &[],
        "yfph.on('go', function() nothing.here() end)",
    );
    let why = go(&all).unwrap_err();
    assert!(
        why.contains("main.lua:1") && why.contains("nothing"),
        "{why}"
    );
    let (_at, all, _) = with("syntax", &[], "yfph.on('go'");
    let why = all.show()[0]["problem"].as_str().unwrap().to_owned();
    assert!(why.contains("main.lua:1"), "{why}");
}

#[test]
fn a_timer_runs_and_the_bundled_ones_work() {
    let code = "yfph.every(1, function() yfph.trigger('bell') end)";
    let (_at, _all, notes) = with("timer", &[], code);
    std::thread::sleep(Duration::from_millis(1_400));
    assert_eq!(notes.all(), ["try bell"]);

    let at = place("bundled");
    let notes = Arc::new(Notes::default());
    let all = Plugins::open(&at.0, Arc::clone(&notes) as _);
    assert_eq!(all.show().len(), BUNDLED.len());
    for id in ["smart-lights", "space-voices", "farming-layout"] {
        all.get(id).unwrap();
        all.allow(id).unwrap();
    }
    let shown = all.show();
    assert!(shown.iter().all(|p| p["runs"] == json!(true)), "{shown:?}");
    assert_eq!(all.voices().len(), 6);
    assert_eq!(all.layouts().len(), 1);
    let e = all.step("smart-lights", "on", &JsonMap::new()).unwrap_err();
    assert!(e.contains("address"), "{e}");
    all.set("smart-lights", "host", "192.168.1.40").unwrap();
    all.step("smart-lights", "on", &JsonMap::new()).unwrap();
    assert!(notes.all()[0].contains("192.168.1.40"));
    let dir = all.template().unwrap();
    assert!(dir.join("main.lua").exists());
    assert!(all
        .show()
        .iter()
        .any(|p| p["id"] == "my-plugin" && p["problem"].is_null()));
}

# Make a plugin

A plugin is a folder with `plugin.json`. With that alone it can bring voices, gamepad layouts and sounds.
With one Lua file it can also bring steps for deck buttons and automations, and things that start
an automation.

In yfph on your computer, open **Automations**, then **Make one**. That makes a folder that already
works. Change it, then press **Look again**. To give it to others, zip the folder. They add the zip
with **Add one**. There is no store and no server.

## plugin.json

| Name | What it is |
| --- | --- |
| `id` | Small letters, digits, `-` and `_`. The folder has the same name |
| `name`, `about`, `version` | What people see |
| `icon` | The name of a [Phosphor](https://phosphoricons.com) icon, like `lightbulb` or `shootingStar` |
| `permissions` | What it may do, see below |
| `main` | The Lua file |
| `settings` | What the person fills in: `id`, `name`, `hint` |
| `steps` | What a button or an automation can do: `id`, `name`, `icon` |
| `triggers` | What can start an automation: `id`, `name` |
| `voices` | A file with a list of voices, made like [`assets/voices.json`](../assets/voices.json) |
| `layouts` | A file with a list of gamepad layouts, made like those in [`assets/layouts`](../assets/layouts) |
| `sounds` | Sounds for the soundboard: `file`, `label`, `icon` (wav, mp3, ogg or flac) |

## Permissions

The person sees them in words and says yes on the computer. When a new version wants more, they are asked again.

| Permission | What it allows |
| --- | --- |
| `home` | Devices in the person's own network, with `http://` |
| `network:api.example.com` | Exactly this host |
| `folder:~/Documents/Streams` | Reading and writing files in this folder |
| `program:ffmpeg` | Starting this program |
| `keys` | Pressing keys |
| `sounds` | Playing sounds of the soundboard |
| `mic`, `camera` | Muting the mic, turning the camera on and off |

Without a permission, the function fails with a sentence that says so.

## Lua

Lua 5.4 with `string`, `table`, `math` and `utf8`. There is no `io`, `os`, `require` or `load`.

| Function | What it does |
| --- | --- |
| `yfph.on("step", function(args) … end)` | Runs when the step runs |
| `yfph.trigger("id")` | Tells yfph that one of its triggers happened |
| `yfph.every(seconds, function() … end)` | Runs again and again, at most once a second |
| `yfph.setting("id")` | What the person typed, or `nil` |
| `yfph.get(url)` | The answer as text |
| `yfph.send(method, url, body, type)` | The same with `POST` or `PUT`. The type is JSON if you leave it out |
| `yfph.json(text)`, `yfph.text(table)` | From JSON, and to JSON |
| `yfph.keys("ctrl+shift+m")` | Presses keys together |
| `yfph.sound(id)` | Plays a sound of the soundboard |
| `yfph.mic("mute")` | Also `unmute` and `toggle` |
| `yfph.camera("on")` | Also `off` and `toggle` |
| `yfph.run("program", "argument", …)` | Starts a program |
| `yfph.read(path)`, `yfph.write(path, text)` | Files up to 4 MB |
| `print(…)` | Writes to the log of yfph |

`error("A sentence.", 0)` shows that sentence to the person.

One call may work for 50 milliseconds (waiting for a device does not count) and a plugin may use 64 MB. One that takes more is stopped, and yfph says why.

## Examples

- [`smart-lights`](../examples/plugins/smart-lights): lights with WLED, Tasmota or Shelly, over your own network
- [`space-voices`](../examples/plugins/space-voices): six voices, without code
- [`farming-layout`](../examples/plugins/farming-layout): a gamepad layout, without code

#!/usr/bin/env python3
"""Starts a built yfph and uses it once: its window opens and is not empty, its engine answers, and both end together.

    tool/smoke.py <the app> <the yfph-engine beside it> [--picture shot.png] [--seconds 120] [--installed]

It has a folder of its own, and ends the yfph it started. With `--installed` yfph uses the folder it would use for a person, which shows that
the app and the command line look in the same place. That is for machines that are thrown away.
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time


class Failed(Exception):
    pass


def picture(path):
    """The screen as a PNG, where the system has a program for it. Gives whether there is one."""
    if sys.platform == "win32":
        script = (
            "Add-Type -AssemblyName System.Windows.Forms,System.Drawing;"
            "$b=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds;"
            "$i=New-Object System.Drawing.Bitmap $b.Width,$b.Height;"
            "[System.Drawing.Graphics]::FromImage($i).CopyFromScreen($b.Location,[System.Drawing.Point]::Empty,$b.Size);"
            "$i.Save($env:YFPH_PICTURE)"
        )
        command = ["powershell", "-NoProfile", "-Command", script]
    elif sys.platform == "darwin":
        command = ["screencapture", "-x", path]
    else:
        command = ["import", "-window", "root", path]
    if not shutil.which(command[0]):
        return False
    env = dict(os.environ, YFPH_PICTURE=os.path.abspath(path))
    done = subprocess.run(command, env=env, capture_output=True, timeout=60)
    return done.returncode == 0 and os.path.exists(path)


def colours(path):
    """How many colours a picture has, or None when nothing here can count them."""
    if not shutil.which("identify"):
        return None
    done = subprocess.run(["identify", "-format", "%k", path], capture_output=True, text=True, timeout=60)
    return int(done.stdout) if done.returncode == 0 else None


def smoke(app, engine, seconds, shot, own):
    folder = tempfile.mkdtemp(prefix="yfph-smoke-")
    env = dict(os.environ, YFPH_SMOKE_ASK=os.path.join(folder, "ask"))
    if not own:
        env["YFPH_DIR"] = folder
    log = open(os.path.join(folder, "smoke.log"), "w+b")
    running = None

    def ask(*words):
        return subprocess.run(
            [engine, *words], env=env, capture_output=True, text=True, encoding="utf-8", timeout=90
        )

    def alive():
        if running.poll() is not None:
            raise Failed(f"yfph ended by itself with {running.returncode}")

    asking = os.path.join(folder, "ask")

    def inside(word, windows=("main",)):
        """Every window draws itself for us. Only a Mac needs it: there nobody else may look at the screen."""
        if sys.platform != "darwin" and not os.environ.get("SMOKE_INSIDE"):
            return
        with open(asking, "w") as f:
            f.write(word)
        for window in windows:
            said, end = f"{asking}.{word}.{window}", time.monotonic() + 40
            while not os.path.exists(said + ".txt"):
                alive()
                if time.monotonic() > end:
                    raise Failed(f"{window} does not answer to {word}")
                time.sleep(0.2)
            alive()
            with open(said + ".txt", encoding="utf-8") as f:
                n = f.read()
            print(f"{word}: {window} has {n} colours.")
            if shot and os.path.exists(said + ".png"):
                root, end_ = os.path.splitext(shot)
                shutil.copy(said + ".png", f"{root}-{word}-{window}{end_}")
            if not n.isdigit() or int(n) < 20:
                raise Failed(f"{window} stayed empty at {word}: {n}")

    try:
        r = ask("check")
        print(r.stdout.strip())
        if r.returncode != 0 or len(r.stdout.splitlines()) < 3:
            raise Failed(f"The engine cannot look at this computer: {r.stderr.strip()}")
        if "models: ok" not in r.stdout:
            raise Failed("The models are not in the package")
        if (r := ask("status")).returncode != 3:
            raise Failed(f"Nothing runs yet, but it says {r.returncode}: {r.stdout.strip()}")

        running = subprocess.Popen([app], env=env, stdout=log, stderr=subprocess.STDOUT)
        end = time.monotonic() + seconds
        while (r := ask("status", "--json")).returncode != 0:
            alive()
            if time.monotonic() > end:
                raise Failed(f"The engine did not start in {seconds} seconds: {r.stderr.strip()}")
            time.sleep(1)
        json.loads(r.stdout)
        print("It starts, and its engine answers.")

        # A page needs a moment to be drawn. The picture is for a person to look at; one colour only means that nothing was drawn.
        time.sleep(8)
        alive()
        if shot and picture(shot):
            n = colours(shot)
            print(f"The screen is in {shot}" + (f", with {n} colours." if n is not None else "."))
            if n is not None and n < 50:
                raise Failed("The window stayed empty")

        inside("home")
        inside("shake")

        # There is no phone here, and that has to be said.
        if (r := ask("start", "webcam")).returncode != 1:
            raise Failed(f"Without a phone it says {r.returncode}: {r.stdout.strip()} {r.stderr.strip()}")
        if (r := ask("start", "teapot")).returncode == 0:
            raise Failed("It started a teapot")
        alive()

        running.terminate()
        try:
            running.wait(20)
        except subprocess.TimeoutExpired:
            running.kill()
            running.wait(20)
        running = None
        # The engine has to see by itself that nobody needs it any more.
        end = time.monotonic() + 60
        while ask("status").returncode != 3:
            if time.monotonic() > end:
                raise Failed("The engine goes on after the app is gone")
            time.sleep(1)
        print("Both end.")
    except (Failed, subprocess.TimeoutExpired, OSError, ValueError) as e:
        log.seek(0)
        print(log.read().decode("utf-8", "replace")[-8000:], file=sys.stderr)
        for name in os.listdir(folder):
            if name.endswith(".log") and name != "smoke.log":
                with open(os.path.join(folder, name), encoding="utf-8", errors="replace") as f:
                    print(f"{name}: {f.read()[-4000:]}", file=sys.stderr)
        print(f"Smoke test: {e}", file=sys.stderr)
        return 1
    finally:
        if running and running.poll() is None:
            running.kill()
            running.wait(20)
        log.close()
        shutil.rmtree(folder, ignore_errors=True)
    return 0


if __name__ == "__main__":
    a = argparse.ArgumentParser()
    a.add_argument("app")
    a.add_argument("engine")
    a.add_argument("--picture")
    a.add_argument("--seconds", type=int, default=120)
    a.add_argument("--installed", action="store_true")
    o = a.parse_args()
    sys.exit(smoke(os.path.abspath(o.app), os.path.abspath(o.engine), o.seconds, o.picture, o.installed))

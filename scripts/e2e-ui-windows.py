"""Drives keynook's full-screen view in a Windows pseudo-terminal (ConPTY), as tmux does
on macOS and Linux, for scripts/e2e-test.sh. Needs pywinpty.

    python scripts/e2e-ui-windows.py <keynook.exe> <name that must show> <value that mustn't>

Prints one "ok: ..." line per check and exits non-zero at the first failure.
"""

import re
import sys
import threading
import time

from winpty import PtyProcess

program, name, value = sys.argv[1:4]
# The screen holds box-drawing characters the runner's console code page can't print.
sys.stdout.reconfigure(encoding="utf-8", errors="replace")
screen = []
lock = threading.Lock()
# Escape sequences, so the text between them can be searched.
ANSI = re.compile(r"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[()][0-9A-Za-z]|\x1b[=>78]")

process = PtyProcess.spawn([program, "ui"], dimensions=(32, 110))


def read():
    while True:
        try:
            text = process.read(4096)
        except EOFError:
            return
        with lock:
            screen.append(text)


threading.Thread(target=read, daemon=True).start()


def shown(since):
    with lock:
        return ANSI.sub("", "".join(screen[since:]))


def mark():
    with lock:
        return len(screen)


def wait_for(text, since, seconds=10):
    deadline = time.time() + seconds
    while time.time() < deadline:
        if text in shown(since):
            return True
        time.sleep(0.2)
    return False


def fail(message):
    print(f"FAIL: {message}")
    print("screen: " + shown(0)[-2000:].replace("\r", " "))
    process.terminate(force=True)
    sys.exit(1)


start = mark()
if not wait_for("Welcome to Keynook", start):
    fail("the first open didn't greet")
print("ok: the first open greets in a panel")
start = mark()
process.write("\x1b")
if not wait_for("Settings", start):
    fail("the full-screen view didn't draw")
if not wait_for(name, start):
    fail(f"the full-screen view doesn't list {name}")
print("ok: the full-screen view lists the keys")
if value in shown(start):
    fail("a value showed before tab")
print("ok: it opens with values hidden")
before = mark()
process.write("?")
if not wait_for("rename", before):
    fail("? didn't show every key it takes")
print("ok: ? shows every key it takes")
process.write("q")
deadline = time.time() + 10
while process.isalive() and time.time() < deadline:
    time.sleep(0.2)
if process.isalive():
    fail("q didn't quit the full-screen view")
print("ok: q quits the full-screen view")

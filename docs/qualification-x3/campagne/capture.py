"""X3 campaign capture: hold board_1 in console, record UART and /api/state 'reading' transitions until a stop file.

Usage: capture.py LABEL [--reset]
  --reset sends exactly one console.reset after the capture cursor is established.
Never changes mode, never flashes. The board token is read from a 0600 file. Stops on X/stop-LABEL or after 40 min."""
import json, os, sys, time, urllib.request
from idlab_client import IDLabClient

X = os.path.dirname(os.path.abspath(__file__))
label, do_reset = sys.argv[1], "--reset" in sys.argv[2:]
out = os.path.join(X, "campaign", label)
os.makedirs(out, exist_ok=True)
stopfile = os.path.join(X, "stop-" + label)
DEVICE = "http://192.168.100.109"
ev = open(os.path.join(out, "events.log"), "a")
uart = open(os.path.join(out, "uart.log"), "a")
utc = lambda: time.strftime("%H:%M:%S", time.gmtime()) + f".{int(time.time() * 1000) % 1000:03d}"


def event(*a):
    line = utc() + " " + " ".join(str(x) for x in a)
    ev.write(line + "\n")
    ev.flush()
    print(line, flush=True)


def api_state():
    try:
        with urllib.request.urlopen(DEVICE + "/api/state", timeout=3) as r:
            return json.loads(r.read())
    except Exception as e:
        return {"error": repr(e)}


token = open(os.path.join(X, "board.token")).read().strip()
with IDLabClient(token="").control("board_1", token) as b:
    event("control acquired", "mode", b.mode, "generation", b.generation)
    if b.mode != "console":
        event("STOP: board not in console mode; no mode change attempted")
        raise SystemExit(2)
    hist, cursor, dropped = b.read_uart()
    open(os.path.join(out, "history-before.log"), "wb").write(hist)
    event("retained history saved", len(hist), "bytes, dropped", dropped)
    if do_reset:
        b.reset()
        event("console.reset sent (single)")
    partial, last_reading, last_poll, deadline = b"", None, 0.0, time.time() + 40 * 60
    while not os.path.exists(stopfile) and time.time() < deadline:
        d, cursor, dropped = b.read_uart(cursor)
        if dropped:
            event("UART DROPPED", dropped)
        partial += d
        *lines, partial = partial.split(b"\n")
        for line in lines:
            uart.write(utc() + " " + line.decode("utf-8", "replace").rstrip("\r") + "\n")
        uart.flush()
        if time.time() - last_poll >= 2:
            last_poll = time.time()
            s = api_state()
            reading = s.get("reading") if "error" not in s else s["error"]
            if reading != last_reading:
                event("api reading =", reading, "health", s.get("health"), "selected",
                      (s.get("catalog") or {}).get("selected"))
                last_reading = reading
        time.sleep(0.3)
    if partial:
        uart.write(utc() + " " + partial.decode("utf-8", "replace") + "\n")
    event("capture stopped", "stop file" if os.path.exists(stopfile) else "deadline")
event("control released")

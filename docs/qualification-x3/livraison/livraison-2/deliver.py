"""X3 delivery on board_1: candidate 7ec47f4, application f0c52667..., application only at 0x50000.

Authorized scope (operator, 2026-12-02): control + console, live identification, read of the installed
application (backup) and of the configuration, application-only write, verification, one reset, boot read,
release. Stops at the first deviation. The board token is read from a 0600 file, never from argv or env."""
import hashlib, json, os, struct, sys, time
from idlab_client import IDLabClient

X = os.path.dirname(os.path.abspath(__file__))
BOARD, MAC = "board_1", "9c:13:9e:ac:4e:8c"
APP, END = 0x50000, 0x180000  # write start, sector-rounded erase end (exclusive)
NEW, NEW_N = "f0c52667833c013b021ec2021a1f03104d841ee7df35ad2de933a38fa0ca77ec", 1241632
OLD, OLD_N = "b1b5d20f1386eeb7ff8bbdddb92e08b2ade440b99a1aac6fbfe9ff8f456f55ec", 1369424  # aba6ba39 (opening-bytes qual image)
MIB = 1024 * 1024
sha = lambda d: hashlib.sha256(d).hexdigest()
logf = open(os.path.join(X, "delivery.log"), "a")


def log(*a):
    line = time.strftime("%H:%M:%S ") + " ".join(str(x) for x in a)
    print(line, flush=True)
    logf.write(line + "\n")
    logf.flush()


def stop(msg):
    log("STOP:", msg)
    raise SystemExit(2)


def table(raw):
    out = []
    for i in range(0, len(raw), 32):
        e = raw[i:i + 32]
        if e[:2] != b"\xaa\x50":
            break
        ty, st, off, sz = struct.unpack("<BBII", e[2:12])
        out.append({"type": ty, "subtype": st, "offset": off, "size": sz,
                    "label": e[12:28].rstrip(b"\0").decode(errors="replace")})
    return out


def guard(o):
    """The server plan must name exactly one image: 0x50000, NEW_N bytes, NEW, and no chip erase."""
    if isinstance(o, dict):
        for k, v in o.items():
            if k.lower() in ("erase_all", "chip_erase", "full_erase") and v:
                stop("plan erases the chip")
            guard(v)
    elif isinstance(o, list):
        for v in o:
            guard(v)


app = open("/workspace/qual-x0x3/firmware/nominal-7ec47f4/app-0x50000.bin", "rb").read()
img = open(os.path.join(X, "candidate-full-image.bin"), "rb").read()
if len(app) != NEW_N or sha(app) != NEW:
    stop("candidate application file differs")
if img[APP:APP + NEW_N] != app:
    stop("candidate full image does not contain the application")
if (APP + NEW_N + 0xFFF) // 0x1000 * 0x1000 != END:
    stop("erase end computation")
token = open(os.path.join(X, "board.token")).read().strip()

ok = False
client = IDLabClient(token="")
log("SDK idlab_client", getattr(sys.modules["idlab_client"], "__version__", "?"), "board", BOARD)
with client.control(BOARD, token) as b:
    log("control acquired, mode", b.mode, "generation", b.generation)
    try:
        if b.mode != "loader":
            b = b.enter_loader()
        b = b.identify_live()
        log("live identity: chip", b.chip, "mac", b.mac, "flash", b.flash_size, "mode", b.mode)
        if str(b.mac).lower() != MAC:
            stop(f"MAC {b.mac} differs")
        if str(b.chip).lower().replace("-", "") != "esp32s3":
            stop(f"chip {b.chip} differs")

        def rd(addr, n):
            data = b"".join(b.read_flash(addr + o, min(MIB, n - o)) for o in range(0, n, MIB))
            if len(data) != n:
                stop(f"short flash read at {addr:#x}")
            return data

        head0 = rd(0, 0x9000)
        log("0x0..0x9000 sha", sha(head0), "equal to candidate image:", head0 == img[:0x9000])
        parts = table(head0[0x8000:0x8C00])
        log("partition table", json.dumps(parts))
        if parts != table(img[0x8000:0x8C00]):
            stop("partition table differs from the candidate's")
        if head0 != img[:0x9000]:
            stop("bootloader or partition table bytes differ from the candidate image")
        hosts = [p for p in parts if p["offset"] <= APP and END <= p["offset"] + p["size"]]
        if len(hosts) != 1 or hosts[0]["type"] != 0:
            stop("erase range is not inside exactly one application partition")
        others = [p for p in parts if p is not hosts[0] and p["offset"] < END and APP < p["offset"] + p["size"]]
        if others:
            stop(f"erase range overlaps {others}")
        log("erase range", hex(APP), "..", hex(END), "inside", hosts[0]["label"],
            hex(hosts[0]["offset"]), "+", hex(hosts[0]["size"]), "only")
        data_parts = [p for p in parts if p["type"] == 1]
        cfg0 = {p["label"]: rd(p["offset"], p["size"]) for p in data_parts}
        for k, v in cfg0.items():
            log("data partition BEFORE", k, len(v), sha(v))
            if k == "config":
                log("config compared with the 2026-12-02 10:56 read (ec7edc56...):",
                    "same" if sha(v) == "ec7edc565d2634b744997bdb918fe9e1b34aaaf9f68bedbc49864d4c5abc950e" else "different")

        old = rd(APP, OLD_N)
        open(os.path.join(X, "backup-app-0x50000-aba6ba39.bin"), "wb").write(old)
        log("installed application", sha(old), "saved", len(old), "bytes")
        if sha(old) != OLD:
            stop("installed application is not the expected aba6ba39 image (b1b5d20f...)")

        plan = b.prepare_flash([(APP, app)])
        shown = {k: v for k, v in plan.items() if k not in ("plan_id", "token")}
        log("plan", json.dumps(shown)[:1500])
        guard(plan)
        imgs = plan.get("images")
        if not (isinstance(imgs, list) and len(imgs) == 1 and imgs[0].get("address") == APP
                and imgs[0].get("size") == NEW_N and imgs[0].get("sha256") == NEW):
            stop("plan is not exactly the authorized image")

        t = time.time()
        res = b.program_flash(plan["plan_id"], [app])
        log(f"program_flash {time.time() - t:.0f} s, result",
            res.get("state") if isinstance(res, dict) else res)
        back = rd(APP, NEW_N)
        log("READBACK application", sha(back), "PASS" if sha(back) == NEW else "FAIL")
        head1 = rd(0, 0x9000)
        log("0x0..0x9000", "UNCHANGED" if head1 == head0 else "CHANGED")
        same = True
        for p in data_parts:
            v = rd(p["offset"], p["size"])
            log("data partition AFTER ", p["label"], sha(v), "UNCHANGED" if v == cfg0[p["label"]] else "CHANGED")
            same &= v == cfg0[p["label"]]
        ok = sha(back) == NEW and head1 == head0 and same
        log("WRITE VERIFICATION", "PASS" if ok else "FAIL")
    finally:
        # The only restart: returning from the loader to the console restarts the firmware (SDK transition).
        cur = None
        try:
            cur = b._client.identify(BOARD)
            log("mode now:", cur.mode)
            if cur.mode == "loader":
                cur = cur.return_console()
                log("back to console (single restart):", cur.mode, "generation", cur.generation)
        except Exception as e:
            log("return to console failed:", repr(e))
    if cur is not None and cur.mode == "console":
        data, cursor, end = b"", None, time.time() + 45
        while time.time() < end:
            d, cursor, dropped = cur.read_uart(cursor)
            if dropped:
                log("UART DROPPED", dropped)
            data += d
            time.sleep(0.3)
        open(os.path.join(X, "boot.uart"), "wb").write(data)
        log("boot capture bytes", len(data), "(retained history included)")
log("control released")

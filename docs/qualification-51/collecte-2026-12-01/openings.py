"""Compare every traced opening: MP3 frames, side information, MSC command sequence and timing, mapping, losses.
Usage: openings.py LOG_YESTERDAY HISTORY_TODAY LOG_TODAY   (raw or sanitized consoles, optional time prefixes)."""
import re, sys, hashlib, collections

# (source, epoch of the head reads, label, kind, outcome as stated by the operator / consumer position)
SPEC = [
    ("y", 4, "H-E", "PLAY essai après lecture établie (hier)", False),
    ("t", 7, "E1", "PLAY essai 1 après lecture établie", False),
    ("t", 13, "E2", "PLAY essai 2 après lecture établie", False),
    ("t", 19, "E3", "PLAY essai 3 après lecture établie", False),
    ("t", 9, "R1a", "récupération après une ouverture arrêtée", False),
    ("t", 15, "R2a", "récupération après une ouverture arrêtée", False),
    ("t", 5, "P0", "PLAY de préparation après arrêt au démarrage", True),
    ("t", 11, "R1b", "récupération après une ouverture arrêtée", True),
    ("t", 17, "R2b", "récupération après une ouverture arrêtée", True),
    ("h", 3, "D-ko", "démarrage (aujourd'hui, sans PLAY)", False),
    ("y", 1, "D-ok", "branchement (hier)", True),
]
BR = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0]
SR = [44100, 48000, 32000, 0]
logs = {k: open(p, "rb").read().decode("utf-8", "replace") for k, p in zip("yht", sys.argv[1:4])}


def parse(text):
    events, raw = [], collections.defaultdict(dict)
    for m in re.finditer(r"OPEN_DIAG epoch=(\d+) cmd=(\d+) ms=(\d+) (\w+)([^\r\n]*)", text):
        events.append((int(m[1]), int(m[2]), int(m[3]), m[4], m[5].strip()))
    for m in re.finditer(r"OPEN_DIAG_RAW epoch=(\d+) cmd=(\d+) index=(\d+) abs=Some\((\d+)\) part=(\d+) ([0-9a-f]{64})", text):
        raw[(int(m[1]), int(m[2]), int(m[3]), int(m[4]))][int(m[5])] = bytes.fromhex(m[6])
    return events, {k: b"".join(v[i] for i in range(16)) for k, v in raw.items() if len(v) == 16}


def snap(s):
    d = {}
    for k, v in re.findall(r"(\w+): (Some\(\d+\)|\w+)", s):
        n = re.match(r"Some\((\d+)\)", v)
        d[k] = int(n[1]) if n else int(v) if v.isdigit() else v
    return d


class Bits:
    def __init__(self, b):
        self.v, self.n, self.p = int.from_bytes(b, "big"), len(b) * 8, 0

    def get(self, k):
        self.p += k
        return (self.v >> (self.n - self.p)) & ((1 << k) - 1)


def frames(stream):
    out, i = [], 0
    while i + 4 <= len(stream):
        h = stream[i:i + 4]
        if not (h[0] == 0xFF and h[1] & 0xFE == 0xFA and BR[h[2] >> 4] and SR[(h[2] >> 2) & 3]):
            out.append({"off": i, "bad": h.hex()})
            break
        br, sr, pad, mode = BR[h[2] >> 4], SR[(h[2] >> 2) & 3], (h[2] >> 1) & 1, h[3] >> 6
        size, crc = 144000 * br // sr + pad, 0 if h[1] & 1 else 2
        mono = mode == 3
        sidelen = 17 if mono else 32
        f = {"off": i, "br": br, "sr": sr, "pad": pad, "mode": mode, "ext": (h[3] >> 4) & 3, "size": size, "crc": bool(crc),
             "complete": i + size <= len(stream)}
        side = stream[i + 4 + crc:i + 4 + crc + sidelen]
        if len(side) == sidelen:
            b = Bits(side)
            f["mdb"] = b.get(9)
            b.get(5 if mono else 3)
            f["scfsi"] = b.get(4 if mono else 8)
            gr = []
            for _ in range(2):
                for _ch in range(1 if mono else 2):
                    p23 = b.get(12)
                    bv = b.get(9)
                    gain = b.get(8)
                    b.get(4)
                    ws = b.get(1)
                    bt = 0
                    if ws:
                        bt = b.get(2)
                        b.get(1 + 10 + 9)
                    else:
                        b.get(15 + 4 + 3)
                    b.get(3)
                    gr.append((p23, bv, gain, bt))
            f["gr"] = gr
            f["p23_bytes"] = (sum(g[0] for g in gr) + 7) // 8
            # Bytes of this frame's main data that lie before / inside this frame.
            f["main_in_frame"] = max(0, f["p23_bytes"] - f["mdb"])
        out.append(f)
        i += size
    return out


parsed = {k: parse(v) for k, v in logs.items()}
res = []
for src, ep, label, kind, ok in SPEC:
    events, raw = parsed[src]
    mine = [e for e in events if e[0] == ep]
    first_cmd = mine[0][1] if src != "y" or ep != 1 else 1
    if ep == 1:
        seq = mine
    else:
        # explicit_retry: the metadata READs and the READ of the first head sector were recorded one epoch earlier.
        seq = [e for e in events if e[0] in (ep - 1, ep) or (src == "h" and e[0] in (1, 2, 3))] if src == "h" else \
              [e for e in events if e[0] in (ep - 1, ep)]
    reads = {}
    for e in seq:
        if e[3] == "READ":
            m = re.match(r"lba=(\d+) blocks=(\d+)", e[4])
            reads[e[1]] = {"lba": int(m[1]), "blocks": int(m[2]), "ms": e[2]}
        elif e[3] == "FINISH" and e[1] in reads:
            reads[e[1]].update(end=e[2], outcome=e[4])
        elif e[3] == "SECTOR" and e[1] in reads:
            m = re.match(r"index=(\d+) status=(\w+) (.*)", e[4])
            reads[e[1]].update(index=int(m[1]), status=m[2], snap=snap(m[3]))
    rs = {k: v for k, v in sorted(raw.items()) if k[0] == ep}
    byidx, identical = {}, []
    for (_, cmd, idx, pos), data in rs.items():
        if idx in byidx:
            identical.append(byidx[idx][1] == data)
        byidx[idx] = (pos, data)
    stream = b"".join(byidx[i][1] for i in sorted(byidx))
    res.append((label, kind, ok, reads, byidx, identical, stream, frames(stream), seq, src, ep))

print("## 1. Trames MP3 des 1536 premiers octets")
print("ouv.  issue | trame 1: kbit/s taille pad mdb part2_3(o) dans la trame | trame 2: kbit/s taille mdb | fin T1 | secteurs contigus, relecture identique")
for label, kind, ok, reads, byidx, identical, stream, fr, *_ in res:
    a, b = fr[0], fr[1]
    pos = [byidx[i][0] for i in sorted(byidx)]
    print(f"{label:5} {'OK ' if ok else 'KO '} | {a['br']:3} {a['size']:4} {a['pad']} {a['mdb']:3} {a['p23_bytes']:5} {a['main_in_frame']:5} "
          f"| {b['br']:3} {b['size']:4} {b.get('mdb', '?'):>3} | {a['size']:4} | {all(y - x == 512 for x, y in zip(pos, pos[1:]))} {identical}"
          + ("" if len(fr) == 2 else f" | en-têtes visibles: {len(fr)}"))
print("\n## 1b. Information latérale (mode, extension, CRC, scfsi, block_type et global_gain par granule/canal)")
for label, kind, ok, reads, byidx, identical, stream, fr, *_ in res:
    for n, f in enumerate(fr[:2], 1):
        if "gr" in f:
            print(f"{label:5} {'OK' if ok else 'KO'} T{n} sr={f['sr']} mode={f['mode']} ext={f['ext']} crc={f['crc']} scfsi={f['scfsi']:02x} "
                  f"bt={[g[3] for g in f['gr']]} gain={[g[2] for g in f['gr']]} big={[g[1] for g in f['gr']]} p23bits={[g[0] for g in f['gr']]}")

print("\n## 2. Commandes MSC (LBA@ms depuis la première lecture du début du fichier; durée)")
timing = {}
for label, kind, ok, reads, *_ in res:
    heads = [c for c, r in reads.items() if r["lba"] >= 261]
    t0 = reads[heads[0]]["ms"]
    txt = " ".join(f"{r['lba']}@{r['ms'] - t0}+" + (str(r['end'] - r['ms']) if 'end' in r else "?") for r in reads.values())
    print(f"{label:5} {'OK' if ok else 'KO'} {txt}")
    h = [reads[c] for c in heads][:5]
    gap = lambda x, y: y["ms"] - x["end"] if "end" in x else "?"
    timing[label] = (ok, [x["lba"] for x in h], [gap(h[i], h[i + 1]) for i in range(len(h) - 1)],
                     [x["end"] - x["ms"] if "end" in x else "?" for x in h],
                     h[-1]["end"] - h[0]["ms"] if "end" in h[-1] else "?")
print("\n## 3. Délais des cinq premières lectures du début")
print("ouv.  issue LBA | fin->commande suivante (ms) | durées des commandes (ms) | total (ms)")
for k, (ok, lbas, gaps, dur, total) in timing.items():
    print(f"{k:5} {'OK' if ok else 'KO'} {lbas} | {gaps} | {dur} | {total}")

print("\n## 4. Cohérence du mapping")
for label, kind, ok, reads, byidx, identical, stream, fr, seq, src, ep in res:
    s = [r for r in reads.values() if "snap" in r]
    origins = {r["snap"]["origin"] for r in s}
    consistent = all(r["snap"]["mapped"] == r["snap"]["origin"] + r["index"] * 512 for r in s)
    before = next((snap(e[4]) for e in seq if e[3] == "SNAP" and ("before_retry" in e[4] or "before_read_rebase" in e[4])), None)
    first = s[0]["snap"]
    print(f"{label:5} {'OK' if ok else 'KO'} secteurs {len(s)} statuts {sorted({r['status'] for r in s})} fins {sorted({r.get('outcome') or 'fin non tracée' for r in reads.values()})} "
          f"origines {len(origins)} mapped=origin+index*512 {consistent} modes {sorted({r['snap']['mode'] for r in s})} "
          f"retard au direct {first['written'] - first['origin']} marge avant écrasement {min(r['snap']['mapped'] - r['snap']['oldest'] for r in s)} "
          f"trame confirmée {all(r['snap']['confirmed'] == 'true' for r in s)}")
    if before:
        consumed = before["read_end"] - before["origin"] + before["shift"]
        print(f"      état avant : mode {before['mode']} shift {before['shift']} committed {before['committed']} "
              f"position atteinte dans le fichier {consumed} o (secteur {consumed // 512})")

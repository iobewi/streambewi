"""Compare the captured opening sectors: rebuild each 512-byte sector from OPEN_DIAG_RAW and parse MPEG frames."""
import re, sys, hashlib, collections

raw = open(sys.argv[1], "rb").read().decode("utf-8", "replace")
parts = collections.defaultdict(dict)
for m in re.finditer(r"OPEN_DIAG_RAW epoch=(\d+) cmd=(\d+) index=(\d+) abs=Some\((\d+)\) part=(\d+) ([0-9a-f]{64})", raw):
    parts[(int(m[1]), int(m[2]), int(m[3]), int(m[4]))][int(m[5])] = bytes.fromhex(m[6])
sectors = {k: b"".join(v[i] for i in range(16)) for k, v in parts.items() if len(v) == 16}
BR = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0]
SR = [44100, 48000, 32000, 0]
for epoch, label in ((1, "OUVERTURE REUSSIE (branchement)"), (4, "OUVERTURE INFRUCTUEUSE (F04 cycle 1)")):
    mine = {k: v for k, v in sectors.items() if k[0] == epoch}
    print("==", label)
    byidx = {}
    for (e, cmd, idx, pos), data in sorted(mine.items()):
        print(f"  cmd {cmd} secteur {idx} abs {pos} sha256 {hashlib.sha256(data).hexdigest()[:12]}")
        if idx in byidx:
            print("    relecture du secteur", idx, "identique :", byidx[idx][1] == data)
        byidx[idx] = (pos, data)
    stream = b"".join(byidx[i][1] for i in sorted(byidx))
    positions = [byidx[i][0] for i in sorted(byidx)]
    print("  secteurs", sorted(byidx), "positions contigues :", all(b - a == 512 for a, b in zip(positions, positions[1:])))
    i = 0
    while i + 6 <= len(stream):
        h = stream[i:i + 4]
        ok = h[0] == 0xFF and h[1] & 0xFE == 0xFA and BR[h[2] >> 4] and SR[(h[2] >> 2) & 3]
        if not ok:
            print(f"  offset {i}: PAS d'en-tete MPEG-1 couche III ({h.hex()})")
            break
        br, sr = BR[h[2] >> 4], SR[(h[2] >> 2) & 3]
        size = 144000 * br // sr + ((h[2] >> 1) & 1)
        side = 4 if h[1] & 1 else 6
        mdb = (stream[i + side] << 1) | (stream[i + side + 1] >> 7)
        print(f"  offset {i:4}: {br} kbit/s {sr} Hz mode {h[3] >> 6} trame {size} o main_data_begin {mdb}"
              + ("  (tronquee par la fin des secteurs captures)" if i + size > len(stream) else ""))
        i += size
    print(f"  octets captures {len(stream)} ; debut {stream[:8].hex()} ; ID3 en tete : {stream[:3] == b'ID3'}")

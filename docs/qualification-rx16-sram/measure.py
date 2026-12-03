import re, sys, datetime
L = open(f'campaign/{sys.argv[1]}/uart.log').read().rsplit('selection persisted', 1)[-1].splitlines()
hb = []
for l in L:
    m = re.match(r'(\S+) .*stream: live=(\d+) consumed=(\d+) lead=(\d+)', l)
    if m: hb.append((datetime.datetime.strptime(m[1], '%H:%M:%S.%f'), int(m[2]), int(m[3]), int(m[4])))
for h in hb: print(h[0].strftime('%T'), h[1:])
if len(hb) > 1:
    a, b = hb[0], hb[-1]; s = (b[0] - a[0]).total_seconds()
    print(f"over {s:.0f} s: live {(b[1]-a[1])/s:.0f} B/s, consumed {(b[2]-a[2])/s:.0f} B/s")
print("session start", sum('session start' in l for l in L), "session end", sum('session end' in l for l in L),
      "REBASE", sum('REBASE' in l for l in L), "inactive", sum('consumer inactive' in l for l in L),
      "WARN/ERROR", sum(bool(re.search(r' (WARN|ERROR) ', l)) for l in L),
      "panic/reset", sum(bool(re.search(r'panic|rst:0x|allocation', l)) for l in L))

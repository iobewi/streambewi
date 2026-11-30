# Read a public radio stream from this workstation and parse MPEG-1 Layer III frame headers.
import urllib.request,collections,sys,ssl,time,hashlib
BR=[0,32,40,48,56,64,80,96,112,128,160,192,224,256,320,0]; SR=[44100,48000,32000,0]
want=int(sys.argv[2])
r=urllib.request.urlopen(urllib.request.Request(sys.argv[1],headers={'User-Agent':'generic-client'}),timeout=20)
h={k.lower():v for k,v in r.headers.items()}
print('url',sys.argv[1]); print('final url',r.geturl()); print('status',r.status,{k:h[k] for k in h if k in ('content-type','icy-br','icy-name','icy-sr','server','content-length','transfer-encoding','ice-audio-info')})
d=b''; t0=time.time()
while len(d)<want and time.time()-t0<90:
    c=r.read1(65536)
    if not c: break
    d+=c
def hdr(i):
    b=d[i:i+4]
    if len(b)<4 or b[0]!=0xff or b[1]&0xfe!=0xfa: return None
    br,sr=BR[b[2]>>4],SR[(b[2]>>2)&3]
    if not br or not sr: return None
    return br,sr,['stereo','joint','dual','mono'][b[3]>>6],144000*br//sr+((b[2]>>1)&1)
start=None
for s in range(len(d)-4):
    i=s; ok=0
    while ok<8 and (x:=hdr(i)): ok+=1; i+=x[3]
    if ok==8: start=s; break
i=start; fr=[]; breaks=0; mdb=collections.Counter()
while i+4<len(d):
    x=hdr(i)
    if not x: breaks+=1; i+=1; continue
    if i+x[3]>len(d): break
    off=4 if d[i+1]&1 else 6
    m=(d[i+off]<<1)|(d[i+off+1]>>7); mdb['independent' if m==0 else 'dependent']+=1
    fr.append(x); i+=x[3]
c=collections.Counter(f[0] for f in fr)
print(f'bytes {len(d)} first chain at {start}; frames {len(fr)}; resync bytes {breaks}')
print('sample rates',dict(collections.Counter(f[1] for f in fr)),'modes',dict(collections.Counter(f[2] for f in fr)))
print('bitrates kbit/s -> frames',dict(sorted(c.items())))
print(f'frame length {min(f[3] for f in fr)}..{max(f[3] for f in fr)} bytes; duration {len(fr)*1152/48000:.1f}s; mean {sum(f[3] for f in fr)*8/(len(fr)*1152/48000)/1000:.1f} kbit/s; reservoir',dict(mdb))
print('sample sha256',hashlib.sha256(d).hexdigest())

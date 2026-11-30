# Every file opening seen in an instrumented capture: the metadata pattern root, FAT, root, head (LBA 259,1,259,261),
# or an enumeration. An opening is "walked" when the host goes on to file sector >= 8 (LBA >= 269), "abandoned"
# when it stops inside the first 8 file sectors (no later file read for more than 2 s).
import gzip,re,sys
for path in sys.argv[1:]:
    L=gzip.open(path,'rt',errors='replace').read().split('\n')
    R=[(int(m[1]),int(m[2]),int(m[3]),int(m[4]),int(m[5])) for l in L if (m:=re.search(r'msct R t=(\d+)-(\d+) n=\d+ lba=(\d+)\.\.(\d+).*?gap=(\d+)',l))]
    res=[]; i=0
    while i<len(R)-3:
        if [R[i+k][2] for k in range(4)]==[259,1,259,261]:
            t261=R[i+3][0]; j=i+3; top=261; walk=None; last=R[i+3][1]; seq=[]
            while j<len(R):
                t0,t1,a,b,gap=R[j]
                if j>i+3 and (gap>2000 or a==259): break
                if a>=261: top=max(top,b)
                seq.append(f'{a}' if a==b else f'{a}-{b}')
                if a>=261 and b>=269: walk=t0-t261; break
                last=t1; j+=1
            res.append((t261,top-260,walk,last-t261,seq))
            i+=4
        else: i+=1
    walked=[r for r in res if r[2] is not None]; ab=[r for r in res if r[2] is None]
    print(f'== {path.split("/")[-1]}: openings with metadata pattern: {len(res)}; walked {len(walked)}; abandoned in head {len(ab)}')
    if walked:
        d=sorted(r[2] for r in walked); print(f'   walked: ms from first head read to first read beyond 4 KiB: min {d[0]} median {d[len(d)//2]} max {d[-1]}')
    for r in ab: print(f'   abandoned t={r[0]} file sectors read={r[1]} last read +{r[3]} ms: {",".join(r[4])}')

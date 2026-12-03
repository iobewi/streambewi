import time, urllib.request, datetime
B="http://<ip-locale>"
def now(): return datetime.datetime.now(datetime.timezone.utc).strftime("%T")
def req(p, data=None):
    try:
        with urllib.request.urlopen(B+p, data=data, timeout=10) as r: r.read(); return r.status
    except Exception as e: return type(e).__name__
def select(i): print(now(), "select", i, req("/api/stations/select", b"id=%d" % i), flush=True)
def web(seconds):
    end=time.time()+seconds; res={}
    while time.time()<end:
        for p in ("/","/api/state","/api/logs?n=32"):
            k=(p,req(p)); res[k]=res.get(k,0)+1
        time.sleep(5)
    print(now(), "web", res, flush=True)
time.sleep(5)
select(5); time.sleep(20); web(180)
for i in (3,4,1,5): select(i); time.sleep(5); web(35)
web(40)

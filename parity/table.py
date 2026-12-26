import struct, sys, os
def read(p):
    b=open(p,'rb').read(); n=(len(b)-44)//8
    return [struct.unpack_from('<f',b,44+i*8)[0] for i in range(n)], [struct.unpack_from('<f',b,44+i*8+4)[0] for i in range(n)]
ok=[];bad=[]
for k in open(os.path.join(os.path.dirname(__file__),"kinds.txt")).read().split():
    n=k.replace(":","_")
    try: aL,aR=read(f"js-{n}.wav"); bL,bR=read(f"rs-{n}.wav")
    except FileNotFoundError: print(f"{k:16s} MISSING"); continue
    m=min(len(aL),len(bL)); md=max(max(abs(aL[i]-bL[i]),abs(aR[i]-bR[i])) for i in range(m)) if m else -1
    (ok if md<1e-6 else bad).append((k,md))
print(f"exact {len(ok)} of {len(ok)+len(bad)}; worst exact {max((m for _,m in ok), default=0):.2e}")
for k,md in sorted(bad,key=lambda x:-x[1]): print(f"  DIVERGENT {k:16s} {md:.3e}")

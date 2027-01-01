"""Pricing hypotheses for a 64-byte-line POSIX profile. Standard library only."""
import csv,sys,statistics,math
from pathlib import Path
from collections import defaultdict
median=statistics.median
root=Path(sys.argv[1]) if len(sys.argv)>1 else Path('data')
def read(path):
    groups=defaultdict(list)
    with path.open() as f:
        for r in csv.DictReader(f):
            k=(r['test'],int(r['bytes']),int(r['arg']))
            groups[k].append(tuple(int(r[c])/int(r['operations']) for c in ('cpu_ns','wall_ns')))
    assert sum(map(len,groups.values()))==1239
    for (name,_,_),xs in groups.items():
        assert len(xs)==(7 if name in ('stride','offset','random') else 11)
    return {k:[median(c) for c in zip(*v)] for k,v in groups.items()}
runs=[read(root/f'run-{i}.csv') for i in [1,2,3]]
assert all(r.keys()==runs[0].keys() for r in runs)
times={k:median(r[k][0] for r in runs) for k in sorted(runs[0])}
def estimate(name,n,k):
    # Hold a full parameter combination out across all repetitions.
    def at(j):return times[name,n,j]
    if name in ('pipeline','random') and k not in (1,8):
        return max(at(1)/k,at(8))
    if name in ('pipe','null') and k not in (1,64):
        return at(1)+(at(64)-at(1))*(k-1)/63
    if name=='stride' and k not in (8,64):
        return at(8)+(at(64)-at(8))*(min(k,64)-8)/56
    if name=='offset' and k!=0:
        return at(0)*(1+(k+7)//64)
    return None

errors=defaultdict(list)
with (root/'prices.csv').open('w',newline='') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['test','bytes','arg','cpu_ns','wall_ns','cpu_low','cpu_high','predicted_ns','abs_pct_error'])
    for k,t in times.items():
        pred=estimate(*k)
        cpu=[r[k][0] for r in runs]
        wall=median(r[k][1] for r in runs)
        err=None if pred is None else abs(pred/t-1)*100
        if err is not None:errors[k[0]].append((err,k))
        w.writerow([*k,t,wall,min(cpu),max(cpu),pred,err])
for kind,values in errors.items():
    err=sorted(e for e,k in values)
    print(f'{kind:9} n={len(err):2} median APE {median(err):6.2f}%  p90 {err[math.ceil(.9*len(err))-1]:6.2f}% max {max(err):6.2f}% at {max(values)[1]}')
for kind in ['pipeline','getpid','pipe','null','random','stride','offset']:
    for n in sorted(set(n for name,n,k in times if name==kind)):
        print(f'{kind:9} {n//1024:7} KiB', ' '.join(f'{k}={t:.3f}' for (name,size,k),t in times.items() if name==kind and size==n))
# Negative control. Remove a whole interior span at once. Log-linear
# interpolation between adjacent sampled spans, fixed pattern and argument.
with (root/'span-check.csv').open('w',newline='') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['test','arg','bytes','lower_bytes','upper_bytes','observed_ns','predicted_ns','abs_pct_error'])
    for test in ('stride','offset','random'):
        errors=[]
        spans=sorted({n for m,n,k in times if m==test})
        for lo,n,hi in zip(spans,spans[1:],spans[2:]):
            weight=math.log(n/lo)/math.log(hi/lo)
            for k in sorted(k for m,b,k in times if m==test and b==n):
                a,t,b=[times[test,size,k] for size in (lo,n,hi)]
                pred=a*(b/a)**weight
                err=abs(pred/t-1)*100
                errors.append((err,k,n))
                w.writerow([test,k,n,lo,hi,t,pred,err])
        errors.sort()
        print(f'span {test} n={len(errors)} median APE {median(e for e,k,n in errors):.2f}% p90 {errors[math.ceil(.9*len(errors))-1][0]:.2f}% max {errors[-1]}')

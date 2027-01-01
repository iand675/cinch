"""Retrospective fixed-worker comparison. Fits only on selector FIT, calibrates on CAL.
No release claim. Both prior pilot outcomes and the implementation were already known.
"""
import csv
from pathlib import Path
from statistics import median
import numpy as np
from model import table,FIT,CAL,PLAIN,PACKET,ARMS

data=Path(__file__).parent/'data'
def samples(name):
    runs=[table(p) for p in sorted((data/name).glob('run-*.csv'))]
    if not runs:
        runs=[{} for _ in range(5)]
        with (data/name/'medians.csv').open() as f:
            for row in csv.DictReader(f):
                key=tuple(int(row[field]) for field in ('n','m','alg'))
                for i,run in enumerate(runs,1):
                    run[key]=float(row[f'process_{i}'])
    assert len(runs)==5
    return {k:median(r[k] for r in runs) for k in runs[0]},runs

def shape(n,m):
    out=np.zeros(4,dtype=np.int64)
    for k in ([n] if m<0 else [n,m]):
        out+=[k//8,k%8,k if k<=16 else 8,0 if k<=16 else (k-1).bit_length()-3]
    return out

fit,_=samples('selector')
def observed(n,m):
    return fit[n,m,1]-fit[n,m,2]
x=np.array([shape(*p) for p in FIT])
y=np.array([observed(*p) for p in FIT])
coef=np.rint(np.linalg.lstsq(x,y,rcond=None)[0]*1000).astype(np.int64)
def delta(p):
    return int(shape(*p)@coef)
# Match the order statistic in the original calibration, now on absolute differences.
allowance=int(np.ceil(sorted(abs(delta(p)-1000*observed(*p)) for p in CAL)[10]))
print('wide minus repeat, ps',coef.tolist(),'allowance_ps',allowance)
for build in ['selector','pinned']:
    z,runs=samples(build)
    with (data/build/'replay.csv').open() as f:
        rows={(int(r['n']),int(r['m'])):r for r in csv.DictReader(f)}
    assert set(rows)==set(PLAIN+PACKET)
    def score(name,policy):
        for label,group in [('bounded',[p for p in PLAIN if p[0]<=1024]),('plain',PLAIN),('packet',PACKET),('all',PLAIN+PACKET)]:
            decisions=[policy(p) for p in group]
            def gain(times):
                total=sum(times[n,m,a] for (n,m),a in zip(group,decisions))
                return (1-total/sum(times[n,m,2] for n,m in group))*100
            perf=[z[n,m,a] for (n,m),a in zip(group,decisions)]
            versus=[100*(v/z[n,m,2]-1) for (n,m),v in zip(group,perf)]
            regret=[100*(v/min(z[n,m,i] for i in range(3))-1) for (n,m),v in zip(group,perf)]
            g=[gain(t) for t in runs]
            print(f'{build:8} {name:11} {label:7} changes {sum(a!=2 for a in decisions):2} gain {gain(z):6.2f}% worst_loss {max(versus):6.2f}% worst_regret {max(regret):6.2f}% process_gain [{min(g):.2f},{max(g):.2f}]')
    for key in ['threshold','guarded','predicted']:
        score(key,lambda p:ARMS.index(rows[p][key]))
    score('delta',lambda p:1 if delta(p)<0 else 2)
    score('delta_guard',lambda p:1 if delta(p)+allowance<0 else 2)

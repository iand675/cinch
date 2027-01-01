"""Independent replay on the checked-in native byte-search benchmark.
Fit only small and medium standalone calls. Never pool machine prices."""
import hashlib, json, statistics, csv
from pathlib import Path
import numpy as np
from scipy.optimize import nnls
here=Path(__file__).resolve().parent
archive=here/'byte-search-native-O2-2026-11-16.json'
if not archive.exists():
    archive=here.parents[2]/'benchmarks/stdlib'/archive.name
source=json.loads(archive.read_text())
assert len(source['results'])==24
arms=['scalar','initial','packed']
def visited(kind,pattern,n):
    if kind=='count':return n
    if pattern=='dense':return 1.5
    return n//2 + (1.5 if kind=='index' else .5)
def time(row,a):
    return statistics.median(row['samples'][a])/row['iterations']
fits={}
for k in ('index','last','count'):
    rows=[r for r in source['results'] if r['kind']==k and r['bytes']<65537]
    assert len(rows)==4
    for a in arms:
        x=[[1,visited(k,r['pattern'],r['bytes'])] for r in rows]
        fits[k,a]=nnls(np.array(x),np.array([time(r,a) for r in rows]))[0]
def predict(k,p,n,a):
    if k=='pipeline':
        # The pipeline does index, last, count and contains (another forward
        # scan). One approximate setup is charged once. This can underprice
        # call overhead and overprice contains.
        return np.mean([fits[t,a][0] for t in ('index','last','count')])+sum(
            fits[t,a][1]*visited(t,p,n) for t in ('index','last','count','index'))
    return fits[k,a] @ [1,visited(k,p,n)]
res=[]
for r in source['results']:
    k,p,n=r['kind'],r['pattern'],r['bytes']
    if k!='pipeline' and n<65537:continue
    pred=[predict(k,p,n,a) for a in arms]
    obs=[time(r,a) for a in arms]
    choice=int(np.argmin(pred))
    res.append([k,p,n,arms[choice],arms[int(np.argmin(obs))],obs[choice]/min(obs)-1,obs[2]/min(obs)-1,*pred,*obs])
assert len(res)==12
with (here/'archive-predictions.csv').open('w',newline='') as f:
    w=csv.writer(f,lineterminator="\n")
    w.writerow(['query','pattern','size','plan','fastest','regret','packed_regret',*['pred_'+a for a in arms],*['obs_'+a for a in arms]])
    w.writerows(res)
print('archive SHA256',hashlib.sha256(archive.read_bytes()).hexdigest())
for name,rows in [('large standalone',[r for r in res if r[0]!='pipeline']),('compositions',[r for r in res if r[0]=='pipeline']),('all',res)]:
    error=[abs(r[7+i]/r[10+i]-1) for r in rows for i in range(3)]
    print(name,len(rows),'exact',sum(r[3]==r[4] for r in rows),'within5',sum(r[5]<=.05 for r in rows),'mean regret model / packed',*[round(np.mean([r[i] for r in rows]),4) for i in (5,6)],'median APE',round(np.median(error),4))

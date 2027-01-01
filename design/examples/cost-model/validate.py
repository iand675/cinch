"""Replay frozen prices without looking at outcomes when choosing an arm."""
from pathlib import Path
import numpy as np
from model import table, features, predict, FIT, PLAIN, PACKET, ARMS
import csv, json, statistics, sys
training=Path(sys.argv[1])
def aggregate(d):
    rows=[table(f) for f in sorted(d.glob('run-*.csv'))]
    assert len(rows)==5
    return {k:statistics.median([r[k] for r in rows]) for k in rows[0]}, rows
fit,_=aggregate(training)
artifact=json.loads((training/'fit.json').read_text())
coef=np.array(list(artifact['terms_ns'].values()))
prices=np.array(list(artifact['prices_ps'].values()),dtype=np.int64)
guard=artifact['margin_log']
ratio=int(np.ceil(np.exp(guard)*1_000_000))
def threshold(t,n,m):
    return 1 if n+max(m,0)<=t else 2
def loss(t):
    return sum(fit[n,m,threshold(t,n,m)]/min(fit[n,m,i] for i in range(3))-1 for n,m in FIT)
cut=min([0]+[n for n,_ in FIT],key=loss)
print('Calibration-only cutoff, wide at or below',cut)
for folder in sys.argv[2:]:
    root=Path(folder)
    y,rows=aggregate(root)
    with (root/'replay.csv').open('w',newline='') as f:
        out=csv.writer(f,lineterminator="\n")
        out.writerow(['group','n','m','predicted','guarded','fastest','threshold','regret','guard_regret','repeat_regret','threshold_regret','agreements',*['pred_'+a for a in ARMS],*['obs_'+a for a in ARMS]])
        print(folder)
        for group,cases in [('plain',PLAIN),('packet',PACKET),('all',PLAIN+PACKET)]:
            er=[];reg=[];flips=0;switched=0;worse=0;dec=[];stable=0
            for n,m in cases:
                p,r,s=predict(coef,guard,n,m)
                cents=[int(features(n,m,i).astype(np.int64)@prices) for i in range(3)]
                ir=int(np.argmin(cents))
                selected=ir if cents[2]*1_000_000>cents[ir]*ratio else 2
                flips+=int((ir,selected)!=(r,s))
                switched+=int(selected!=2)
                z=np.array([y[n,m,a] for a in range(3)])
                best=int(np.argmin(z))
                agree=sum(np.argmin([d[n,m,a] for a in range(3)])==best for d in rows)
                stable+=int(agree==5)
                er.extend(abs(p/z-1))
                th=threshold(cut,n,m)
                times=z[[ir,selected,2,th]]
                regret=times/min(z)-1
                worse+=int(times[1]>times[2]*1.05)
                reg.append(regret);dec.append(times)
                if group!='all':out.writerow([group,n,m,ARMS[ir],ARMS[selected],ARMS[best],ARMS[th],*regret,agree,*p,*z])
            print(group,'test',len(cases),'median/p90 APE',np.round(np.percentile(er,[50,90])*100,3),'flips',flips,'stable',stable,'switched',switched,'guard worse by >5%',worse)
            print('  policy    exact near5   mean%    p90%    max%   gain% vs repeat (one call/case)')
            for alg,ls,ts in zip(['raw','guard','repeat','cutoff'],np.array(reg).T,np.array(dec).T):
                print('  %-8s %3d %4d   %6.2f  %6.2f  %6.2f   %6.2f'%(alg,sum(ls==0),sum(ls<=.05),np.mean(ls)*100,np.percentile(ls,90)*100,max(ls)*100,(1-sum(ts)/sum(x[2] for x in dec))*100))

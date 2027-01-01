"""Model A. No parameters or policy choices may depend on the two test sets."""
from pathlib import Path
import csv, json, statistics, hashlib, sys
import numpy as np
from scipy.optimize import nnls
from cases import FIT,CAL,PLAIN,PACKET,all_cases

ARMS=['scalar','wide','repeat']
BASE=2
NAMES=['call','trim','bytes','scalar_u8','word_u64','wide_setup','repeat_setup','fill_u8','double_copy']
def features(n,m,a):
    runs=[n] if m<0 else [n,m]
    total=n if m<0 else n+m+7
    # A packet adds one direct separator push and two fixed-width fields.
    # Approximate each field as one word push. No extra cost is fitted for
    # a packet. Prices describe this bounded no-growth workload only.
    v=[1,int(total<16),total,int(m>=0),2*int(m>=0),0,0,0,0]
    for size in runs:
        if a==0: v[3]+=size
        elif a==1:
            v[5]+=1
            v[4]+=size//8
            v[3]+=size%8
        elif a==2:
            v[6]+=1
            v[7]+=size if size<=16 else 8
            v[8]+=(size-1).bit_length()-3 if size>16 else 0
        else: raise ValueError(a)
    return np.array(v,dtype=float)
def table(file):
    values={}
    with file.open() as f:
        for r in csv.DictReader(f):
            k=tuple(int(r[t]) for t in ('n','m','alg'))
            point=int(r['round'])
            assert point not in values.setdefault(k,{})
            values[k][point]=int(r['cpu_ns'])/int(r['reps'])
    assert len(values)==3*len(all_cases)
    for n,m in all_cases:
        for a in range(3):assert set(values[n,m,a])==set(range(11))
    return {k:statistics.median(v.values()) for k,v in values.items()}
def fit(y):
    keys=[(n,m,a) for n,m in FIT for a in range(3)]
    x=np.array([features(*k) for k in keys])
    t=np.array([y[k] for k in keys])
    # Relative error loss, with a robust reweighting around the initial fit.
    w=1/t
    coef=nnls(x*w[:,None],t*w)[0]
    err=np.abs(x@coef/t-1)
    w*=np.sqrt(np.minimum(1,.10/np.maximum(err,1e-9)))
    coef=nnls(x*w[:,None],t*w)[0]
    def margin(n,m):
        p=np.array([features(n,m,a)@coef for a in range(3)])
        z=np.array([y[n,m,a] for a in range(3)])
        # one simultaneous residual per shape, comparator is public repeat
        return float(max(abs(np.log((p/p[BASE])/(z/z[BASE])))))
    held=sorted(margin(n,m) for n,m in CAL)
    return coef,max(float(np.log(1.05)),held[10])
def predict(coef,guard,n,m):
    p=[float(features(n,m,a)@coef) for a in range(3)]
    ranked=int(np.argmin(p))
    selected=ranked if np.log(p[BASE]/p[ranked])>guard else BASE
    return p,ranked,selected

def main():
    root=Path(sys.argv[1]) if len(sys.argv)>1 else Path(__file__).parent
    files=sorted(root.glob('run-*.csv'))
    assert files
    raw=[table(f) for f in files]
    y={k:statistics.median([d[k] for d in raw]) for k in raw[0]}
    coef,g=fit(y)
    export={'terms_ns':dict(zip(NAMES,coef.tolist())),'margin_log':g,'min_ratio':float(np.exp(g)),
            'prices_ps':dict(zip(NAMES,np.rint(coef*1000).astype(int).tolist())),
            'files':{f.name:hashlib.sha256(f.read_bytes()).hexdigest() for f in files}}
    (root/'fit.json').write_text(json.dumps(export,indent=2)+'\n')
    print(export['terms_ns'],'min ratio',export['min_ratio'])
    with (root/'predictions.csv').open('w',newline='') as f:
        out=csv.writer(f,lineterminator="\n")
        out.writerow(['set','n','m','ranked','guarded','winner','ranked_regret','guarded_regret','baseline_regret','agreement_processes',*['pred_'+a for a in ARMS],*['obs_'+a for a in ARMS]])
        for label,group in [('plain',PLAIN),('packet',PACKET)]:
            er=[];reg=[];stable=[]
            for n,m in group:
                p,r,s=predict(coef,g,n,m)
                z=np.array([y[n,m,a] for a in range(3)])
                best=int(np.argmin(z))
                agreers=sum(np.argmin([d[n,m,a] for a in range(3)])==best for d in raw)
                er.extend(abs(p/z-1))
                regret=z[[r,s,BASE]]/min(z)-1
                reg.append(regret)
                stable.append(agreers==len(files))
                out.writerow([label,n,m,ARMS[r],ARMS[s],ARMS[best],*regret,agreers,*p,*z])
            print(label,len(group),'unanimous winners',sum(stable),'median/p90 APE',np.percentile(er,[50,90]))
            for alg,loss in zip(['ranked','guarded','repeat'],np.array(reg).T):
                print(alg,'exact',sum(loss==0),'within 5%',sum(loss<=.05),'mean/p90/max regret',np.mean(loss),np.percentile(loss,90),max(loss))
if __name__=='__main__':main()

"""Generate controls with a constant implementation per exported Cinch entry."""
from pathlib import Path
import sys
src=Path(__file__).parent
out=Path(sys.argv[1])
out.mkdir(parents=True,exist_ok=True)
text=(src/'Main.cinch').read_text().split('sample:')[0]
# Clone only the source definitions above the worker call, specializing
# algorithm selection at source. The three functions make direct calls.
prefix=text.split('put:')[0]
for i,expr in enumerate(['scalar {b} {v} {n}','wide {b} {v} (wrapping-mul-u64 (u8-to-u64 {v}) 72340172838076673) {n}','bb/push-repeat {b} {v} {n}']):
    worker=(src/'Main.cinch').read_text().split('\nencode:')[1]
    worker='encode:'+worker
    for b,v,n in [('buf','v','n'),('header','v','n'),('sep','32','m')]:
        worker=worker.replace(f'put {b} alg {v} {n}',expr.format(b=b,v=v,n=n))
    worker=worker.replace('encode: I64 -> ','encode: ').replace('encode alg','encode').replace('sample: I64 -> ','sample: ').replace('sample alg','sample')
    worker=worker.replace('sample',f'sample{i}').replace('encode',f'encode{i}')
    assert 'alg' not in worker
    prefix+=worker+'\n'
(out/'Main.cinch').write_text(prefix)
c=(src/'run.c').read_text()
decl='extern int64_t cost_sample(int64_t, int64_t, int64_t, int64_t, int64_t, int64_t);'
decls='\n'.join(f'extern int64_t cost_sample{i}(int64_t,int64_t,int64_t,int64_t,int64_t);' for i in range(3))
decls+='\nstatic int64_t (*const table[])(int64_t,int64_t,int64_t,int64_t,int64_t)={cost_sample0,cost_sample1,cost_sample2};'
c=c.replace(decl,decls).replace('cost_sample(alg, size(r),','table[alg](size(r),')
(out/'driver.c').write_text(c)

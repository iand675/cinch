"""Diagnostic only, for the captured x86-64 lowering. Refuse unknown loop shapes."""
from pathlib import Path
import csv,re,subprocess,sys
root=Path(sys.argv[1]) if len(sys.argv)>1 else Path('data')
src=(root/'workers.s').read_text()
with (root/'prices.csv').open() as f:
    times={int(r['arg']):float(r['cpu_ns']) for r in csv.DictReader(f) if r['test']=='pipeline'}
def loop(k):
    def function(name):
        return src.split('\n'+name+':',1)[1].split('.Lfunc_end',1)[0]
    name=f'pipeline_{k}'
    code=function(name)
    if 'Inner Loop Header' not in code:
        name=f'Main.bench{k}'
        assert name+'@PLT' in code
        code=function(name)
    # The last loop in each captured function is the unrolled main loop.
    labels=re.findall(r'^(\.LBB\d+_\d+):.*\n\s*# =>This Inner Loop Header',code,re.M)
    label=labels[-1]
    loop=code.split(label+':',1)[1].split(label,1)[0]+label+'\n'
    assert re.search(r'\bj\w+\s+'+re.escape(label)+r'\s*$',loop)
    n=loop.count('imulq')
    assert n>=k and n%k==0 and '(%rsp)' not in loop
    return name,n,loop
with (root/'schedule.csv').open('w',newline='') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['tune','chains','function','steps_per_block','block_rt_per_step','model_cycles_per_step','scaled_ns','observed_ns','abs_pct_error'])
    for cpu in ['znver4','skylake','alderlake']:
        for k,t in sorted(times.items()):
            name,n,asm=loop(k)
            report=subprocess.check_output(['llvm-mca','-mtriple=x86_64','-mcpu='+cpu,'-iterations=1000'],input=asm,text=True)
            cycles=int(re.search(r'Total Cycles:\s+(\d+)',report)[1])/(1000*n)
            rt=float(re.search(r'Block RThroughput:\s+([.\d]+)',report)[1])/n
            if k==1:scale=t/cycles
            pred=cycles*scale
            w.writerow([cpu,k,name,n,rt,cycles,pred,t,abs(pred/t-1)*100])

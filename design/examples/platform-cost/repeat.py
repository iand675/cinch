"""Apply the first session's predictions unchanged to a fresh same-guest run."""
from pathlib import Path
import math,csv,statistics,sys
def read(directory):
    with (directory/'prices.csv').open() as f:
        return {(r['test'],r['bytes'],r['arg']):r for r in csv.DictReader(f)}
original,repeat=map(Path,sys.argv[1:3])
first,second=map(read,[original,repeat])
assert first.keys()==second.keys()
for name in sorted(set(k[0] for k in first)):
    keys=[k for k in first if k[0]==name]
    def report(col):
        errors=sorted(100*abs(float(first[k][col])/float(second[k]['cpu_ns'])-1) for k in keys if first[k][col])
        if not errors:return 'n/a'
        return f'n={len(errors)} median {statistics.median(errors):.2f}% p90 {errors[math.ceil(.9*len(errors))-1]:.2f}%'
    print(f'{name:9} previous observations {report("cpu_ns")} | frozen predictions {report("predicted_ns")}')

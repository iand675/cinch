"""One call per case, independent medians inside each validation process."""
import csv, sys
from pathlib import Path
from model import table, ARMS
for d in sys.argv[1:]:
    root=Path(d)
    with (root/'replay.csv').open() as f:
        choices=list(csv.DictReader(f))
    print(d)
    for field in ['predicted','guarded','threshold']:
        changes=[]
        for f in sorted(root.glob('run-*.csv')):
            t=table(f)
            def value(r,a):return t[int(r['n']),int(r['m']),a]
            base=sum(value(r,2) for r in choices)
            actual=sum(value(r,ARMS.index(r[field])) for r in choices)
            changes.append(round(100*(1-actual/base),2))
        print(field,changes)

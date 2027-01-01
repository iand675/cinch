"""Reproduce the baseline and perturb only the dense append price in scratch."""
from pathlib import Path
from subprocess import check_call
from tempfile import TemporaryDirectory
root=Path(__file__).resolve().parent
src=(root/'planner.rs').read_text()
key="(b'A', 1 | 2) => Some([1, 1]),"
assert src.count(key)==1
with TemporaryDirectory() as tmp:
    path=Path(tmp)
    (path/'simplify.rs').write_bytes((root/'simplify.rs').read_bytes())
    for price in (1,2,4,8):
        alt=f"(b'A', 1) => Some([1, 1]), (b'A', 2) => Some([{price}, {price}]),"
        (path/'planner.rs').write_text(src if price==1 else src.replace(key,alt))
        check_call(['rustc','--edition','2021','-O','-D','warnings','simplify.rs','-o','test'],cwd=tmp)
        print(f'dense_append={price}',flush=True)
        check_call(['./test']+(['sensitivity'] if price!=1 else []),cwd=tmp)

"""Generate explicit independent recurrences at several parallelism levels."""
from pathlib import Path
lines=['-- Synthetic pipeline probes. Arithmetic wraps modulo 2^64.',
       'import prim/machine (le-i64, wrapping-sub-i64, wrapping-add-u64, wrapping-mul-u64, wrapping-i64-to-u64, wrapping-u64-to-i64)','']
for k in (1,2,3,4,6,8):
    xs=['x'+str(i) for i in range(k)]
    answer=xs[0]
    for x in xs[1:]:
        answer=f'(wrapping-add-u64 {answer} {x})'
    args=' '.join(xs)
    step=' '.join(f'(wrapping-add-u64 (wrapping-mul-u64 {x} {x}) {i+1})' for i,x in enumerate(xs))
    init=' '.join(f'(wrapping-add-u64 seed {i})' for i in range(k))
    lines += [f'loop{k}: I64 -> '+('U64 -> '*k)+'U64', f'loop{k} n {args} =',
              f'  if le-i64 n 0 then {answer}',
              f'  else loop{k} (wrapping-sub-i64 n 1) {step}', '',
              f'bench{k}: I64 -> I64 -> I64', f'bench{k} n start =',
              '  let seed = wrapping-i64-to-u64 start in',
              f'  wrapping-u64-to-i64 (loop{k} n {init})',
              f'foreign export ccall "pipeline_{k}" bench{k}: I64 -> I64 -> I64','']
Path('Main.cinch').write_text('\n'.join(lines))

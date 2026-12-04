pub const SAMPLE_OK: &str = r#"module Main where
  data Node where
    N0 :: Node
    N1 :: Node

  record Sys where
    owner :: Option Node
    left :: Nat
    right :: Nat

  acquire :: Node -> Sys -> Option Sys
  acquire n s = case s.owner of
    None -> Some (Sys { owner = Some n, left = s.left, right = s.right })
    Some _ -> None

  release :: Sys -> Option Sys
  release s = case s.owner of
    Some _ -> Some (Sys { owner = None, left = s.left, right = s.right })
    None -> None

  bumpLeft :: Sys -> Option Sys
  bumpLeft s = if s.left == 0 then Some (Sys { owner = s.owner, left = 1, right = s.right }) else None

  bumpRight :: Sys -> Option Sys
  bumpRight s = if s.right == 0 then Some (Sys { owner = s.owner, left = s.left, right = 1 }) else None

  machine LockSys where
    state = Sys
    init = Sys { owner = None, left = 0, right = 0 }
    actions = [acquire, release, bumpLeft, bumpRight]
    symmetry = [Node]

  contract safety bounds for LockSys where
    always = (\s -> s.left <= 1 && s.right <= 1)

  main :: Int
  main = 0
"#;

pub const SAMPLE_BUGGY: &str = r#"module Main where
  record Limiter where
    n :: Nat

  inc :: Limiter -> Option Limiter
  inc s = if s.n < 2 then Some (Limiter { n = s.n + 1 }) else None

  machine Stuck where
    state = Limiter
    init = Limiter { n = 0 }
    actions = [inc]

  contract safety capOne for Stuck where
    always = (\s -> s.n <= 1)

  contract safety noDeadlock for Stuck where
    deadlock_free = (True)

  main :: Int
  main = 0
"#;

pub const SAMPLE_CAPPED: &str = r#"module Main where
  record Counter where
    n :: Nat

  inc :: Counter -> Option Counter
  inc s = if s.n < 7 then Some (Counter { n = s.n + 1 }) else None

  machine SmallCap where
    state = Counter
    init = Counter { n = 0 }
    actions = [inc]
    max_states = 4

  contract safety withinBound for SmallCap where
    always = (\s -> s.n <= 7)

  main :: Int
  main = 0
"#;

pub const SAMPLE_REFINES: &str = r#"module Main where
  record AbsState where
    done :: Bool

  absStep :: AbsState -> Option AbsState
  absStep s = if not s.done then Some (AbsState { done = True }) else None

  machine AbsM where
    state = AbsState
    init = AbsState { done = False }
    actions = [absStep]

  record ConcState where
    phase :: Nat

  concStep :: ConcState -> Option ConcState
  concStep s = if s.phase < 2 then Some (ConcState { phase = s.phase + 1 }) else None

  machine ConcM where
    state = ConcState
    init = ConcState { phase = 0 }
    actions = [concStep]
    fair = [concStep]

  refines ConcM AbsM where
    view = (\s -> AbsState { done = s.phase == 2 })
    measure = (\s -> if s.phase == 0 then 2 else if s.phase == 1 then 1 else 0)

  contract liveness eventuallyDone for ConcM where
    eventually = (\s -> s.phase == 2)

  main :: Int
  main = 0
"#;

pub const SAMPLE_NO_MACHINES: &str = r#"module Main where
  main :: Int
  main = 42
"#;

pub const SAMPLE_SYNTAX_ERROR: &str = r#"module Main where
  machine Broken where
    state = !!!
"#;

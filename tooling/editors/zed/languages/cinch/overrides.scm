; Syntax scopes for editor settings that differ inside comments and literals.

(comment) @comment

[
  (string_literal)
  (char_literal)
  (attr_args)
] @string

; `prim` bodies and quoted templates hold foreign or literal text, so
; bracket auto-closing and `.`-triggered completion are wrong inside them.
[
  (prim_fragment)
  (token_tree)
] @raw

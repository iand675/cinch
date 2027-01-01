/*
 * Cinch external scanner: a port of seed/src/lexer.rs and
 * seed/src/layout.rs.
 *
 * Every terminal is produced here, because the lexical rules are context
 * sensitive in ways a regex lexer cannot express:
 *
 *   - dash identifiers versus minus: a `-` tight on both sides between
 *     identifier characters is identifier glue (`int-digits-into` is one
 *     name); digits never continue an identifier across a dash, so `x-1`
 *     and `1-2` subtract;
 *   - negative literals: a `-` tight only to following digits is the sign
 *     of a negative literal unless the previous character could end an
 *     expression (`)`, `]`, `}`, `"`, `'` or an identifier character), in
 *     which case it is the binary minus; a signed literal never joins a
 *     symbol run (`=-3` is `=` applied to `-3`);
 *   - tightness: a single `:` tight on the left is the typing colon
 *     (`x: T`) and otherwise the cons operator (`x : xs`); a single `/`
 *     tight on both sides with a path segment after it qualifies
 *     (`data/list`, `semigroup/(<>)`) and otherwise divides; a single `.`
 *     tight on the left projects (`p.x`) and a leading `.` starts an optic
 *     (`.user.name`);
 *   - tick syntax: tick, one character, tick is a `Char` literal and wins;
 *     `'foo` is a Symbol literal; `''T` is a type Name;
 *   - symbol runs: maximal munch; `$` continues a run (`<$>`) but never
 *     starts one; comments win over symbol runs at token boundaries;
 *     `%0`/`%1`/`%aff`/`%many` are reserved multiplicities;
 *   - layout (layout.rs): `of`, `do`, `let`/`letrec`, and `quote-*` open
 *     implicit blocks; equal indentation separates items; lower
 *     indentation closes blocks; `in` closes the nearest implicit `let`
 *     block without crossing an explicit delimiter; declaration and
 *     handler headers (`module name`, `signature`, `instance`, `effect`,
 *     `machine`, `prim`, `handler`, `handle ... with Eff`) open a block at
 *     the first indented line, or take an explicit `{ ... }` body;
 *     `where` is a local-block keyword only.
 *
 * Structure: `scan_token` is a port of `scan_token` and friends and runs in
 * two modes. Mark mode is the real scan: `mark_end` sits at every position
 * where the token could legally end, so tentative lookahead characters (a
 * dash that is not glue, a dot that does not start a float, a multiplicity
 * spelling that fails) never join the token. Mark-free mode is the layout
 * lookahead: it classifies the next real token and runs the layout machine
 * for it before that token is scanned, so the machine's virtual `{`, `;`,
 * `}` tokens are emitted first; everything it consumes is discarded past
 * the previous token's final mark.
 *
 * State is a fixed-size POD, serialized wholesale.
 */

#include "tree_sitter/parser.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

enum TokenType {
  COMMENT,
  LAYOUT_OPEN,
  LAYOUT_SEMI,
  LAYOUT_CLOSE,
  IDENTIFIER,
  CONSTRUCTOR,
  WILDCARD,
  KW_MODULE,
  KW_WHERE,
  KW_DATA,
  KW_CODATA,
  KW_EFFECT,
  KW_SIGNATURE,
  KW_INSTANCE,
  KW_IMPORT,
  KW_AS,
  KW_TYPE,
  KW_OPAQUE,
  KW_FORALL,
  KW_SIGMA,
  KW_IN,
  KW_LET,
  KW_LETREC,
  KW_IF,
  KW_THEN,
  KW_ELSE,
  KW_CASE,
  KW_OF,
  KW_DO,
  KW_HANDLE,
  KW_WITH,
  KW_TRY,
  KW_CATCH,
  KW_PRIM,
  KW_LAW,
  KW_JUSTIFY,
  KW_SPEC,
  KW_FOREIGN,
  KW_EXPORT,
  KW_CCALL,
  KW_COMPONENT,
  KW_PROOF,
  KW_COREC,
  KW_INFIX,
  KW_INFIXL,
  KW_INFIXR,
  KW_ERASED,
  KW_OWN,
  KW_RETURN,
  KW_RESUME,
  KW_HANDLER,
  KW_META,
  KW_FACT,
  KW_UNSAFE,
  KW_WHEN,
  KW_USES,
  KW_IMMARG,
  KW_MACHINE,
  KW_OPEN,
  KW_EXTEND,
  KW_NAMED,
  KW_RESOLVE,
  KW_EXTENDING,
  KW_SCOPED,
  KW_USE,
  KW_USING,
  KW_SYNTAX,
  KW_SNAPSHOT,
  KW_QUOTE_DECLS,
  KW_QUOTE_TYPE,
  KW_QUOTE_INSTANCE,
  KW_QUOTE_VALUE,
  KW_TABLE,
  KW_LATTICE,
  KW_ATTR,
  KW_RULE,
  KW_LINT,
  KW_TEST,
  KW_DERIVING,
  KW_HIDING,
  KW_VIA,
  KW_FAMILY,
  KW_SHAPE,
  KW_EFFECTS,
  KW_INTO,
  KW_ON,
  KW_LLVM,
  KW_WASM,
  KW_ASM,
  KW_CLR,
  KW_JVM,
  COLON,
  OP_CONS,
  QUAL_SLASH,
  PROJ_DOT,
  OPTIC_DOT,
  ARROW,
  LARROW,
  LARROW_OPT,
  DARROW,
  LQUOTE,
  RQUOTE,
  SPLICE_OPEN,
  MULT_ZERO,
  MULT_ONE,
  MULT_AFF,
  CLOSURE_ONE,
  CLOSURE_AFF,
  MULT_MANY,
  BANG,
  AT,
  DOT,
  DOTDOT,
  EQUALS,
  PIPE,
  DOLLAR,
  BACKSLASH,
  TILDE,
  LPAREN,
  RPAREN,
  LBRACKET,
  RBRACKET,
  LBRACE,
  RBRACE,
  COMMA,
  SEMICOLON,
  ATTR_OPEN,
  INNER_ATTR_OPEN,
  ATTR_NAME,
  ATTR_ARGS,
  INT_LITERAL,
  FLOAT_LITERAL,
  STRING_LITERAL,
  CHAR_LITERAL,
  SYMBOL_LITERAL,
  TYPE_NAME_LITERAL,
  OPERATOR,
  OP_STAR,
  OP_SLASH,
  OP_PERCENT,
  OP_PLUS,
  OP_MINUS,
  OP_LTLT,
  OP_GTGT,
  OP_AMP,
  OP_CARET,
  OP_LTGT,
  OP_LTSTAR,
  OP_STARGT,
  OP_LTBAR,
  OP_EQEQ,
  OP_SLASHEQ,
  OP_LT,
  OP_LE,
  OP_GT,
  OP_GE,
  OP_ANDAND,
  OP_BARBAR,
  OP_BIND,
  PRIM_FRAGMENT,
  TOKEN_TREE,
  SYMBOL_COUNT,
};

/* Layout-relevant token classes (independent of the terminal). */
enum TokenKind {
  KIND_EOF,
  KIND_WORD,
  KIND_COMMENT,
  KIND_LPAREN,
  KIND_RPAREN,
  KIND_LBRACKET,
  KIND_RBRACKET,
  KIND_LBRACE,
  KIND_RBRACE,
  KIND_SPLICE,
  KIND_LQUOTE,
  KIND_RQUOTE,
  KIND_ATTR_CLOSE,
  KIND_OTHER,
};

#define MAX_FRAMES 96
#define MAX_QUEUE 32
#define MAX_WORD 96
#define MAX_REPLAY 64
#define MAX_OPEN 32

enum FrameKind {
  FRAME_PAREN,
  FRAME_BRACKET,
  FRAME_BRACE,
  FRAME_BLOCK,
  FRAME_BLOCK_LET,
};

/* What the close of a delimiter leads to. */
enum DelimFlag {
  DELIM_PLAIN,
  DELIM_BEFORE_IN, /* `with (...) in`, `let {...} in`: the `in` is its own */
  DELIM_PROVIDER,  /* `do (Provider)`: the statement block follows */
};

typedef struct {
  uint8_t kind;
  uint16_t col; /* blocks: the block column; delims: an enum DelimFlag */
} Frame;

typedef struct {
  bool on;
  char prev_char;
  bool saw_newline;
  /* True when whitespace separates the cursor from `prev_char`. */
  bool spaced;
  uint32_t line;
  uint32_t col;
  bool leading;
} Marks;

typedef struct {
  Frame frames[MAX_FRAMES];
  uint32_t n_frames;

  uint8_t queue[MAX_QUEUE];
  uint32_t q_head;
  uint32_t q_len;

  bool pending_layout;
  bool pending_layout_is_let;

  bool header_pending;
  uint16_t header_depth;
  bool header_is_prim;
  uint16_t prefix_col; /* of the last `named`, `resolve` or `unsafe` */
  uint16_t header_col;

  bool supply_in_pending;
  bool with_paren_pending;
  bool do_provider_pending;
  bool root_open;
  bool in_inner_attr;

  /* The symbol of the previous token, and whether the current one starts a
     declaration: it follows `{`, `;` (virtual ones too) or an attribute. */
  int16_t prev_symbol;
  bool at_boundary;

  /* The frame depths of the `handle`s that still need their `with`. */
  uint8_t handles[MAX_OPEN];
  uint8_t n_handles;
  /* The same for the `try`s that still need their `catch`. */
  uint8_t tries[MAX_OPEN];
  uint8_t n_tries;

  bool prim_active;
  uint16_t prim_col;
  bool prim_seen_colon;
  bool prim_in_body;

  bool after_qual_slash;
  /* Set while scanning a word that ends immediately before `/`. */
  bool word_before_slash;

  char last_word[MAX_WORD];
  bool bang_pending;
  uint8_t attr_state;
  bool inner_attr;

  uint32_t cur_line;
  uint32_t cur_col;
  bool line_leading;
  /* The last non-whitespace character seen, and whether a newline came
     after it. The tightness rules (typing vs cons, qualification vs
     division, projection vs optics) read these, not the raw previous
     character, so skipped whitespace never makes a spaced operator look
     tight. */
  char prev_char;
  bool saw_newline;
  /* True when whitespace separates the cursor from `prev_char`. */
  bool spaced;

  uint32_t prev_tok_line;
  bool prev_tok_valid;

  bool machine_done;



  /* Per-scan scratch, omitted from the serialized layout state. */
  Marks marks;
  /* Replay buffer: the scanner cannot rewind to a token's final mark, but
     the layout lookahead (and the contextual word decisions) must read
     from there. Everything consumed past the last mark lands here and is
     replayed first; the buffer is reset at every mark (the last mark is
     the only position ever rewound to). */
  char replay[MAX_REPLAY];
  unsigned r_len, r_pos;
} Scanner;

/* ------------------------------------------------------- lex classes */

static bool is_symbol_char(char c) {
  return c == '!' || c == '#' || c == '%' || c == '&' || c == '*' ||
         c == '+' || c == '/' || c == '<' || c == '=' || c == '>' ||
         c == '?' || c == '@' || c == '^' || c == '|' || c == '~' ||
         c == ':' || c == '-';
}

static bool is_ident_char(char c) {
  return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') ||
         (c >= '0' && c <= '9') || c == '_' || c == '\'' || c == '!' ||
         c == '?';
}

/* Digits do not continue an identifier across a dash. A sigil is a
   continuation character, so it glues like a letter. */
static bool is_dash_glue_char(char c) {
  return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '_' ||
         c == '\'' || c == '!' || c == '?';
}

static bool is_expr_end_char(char c) {
  return c == ')' || c == ']' || c == '}' || c == '"' || c == '\'';
}

static bool is_digit(char c) { return c >= '0' && c <= '9'; }

static bool is_hex_digit(char c) {
  return is_digit(c) || (c >= 'a' && c <= 'f') || (c >= 'A' && c <= 'F');
}

static bool is_alpha(char c) {
  return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z');
}

static bool is_word_start(char c) { return is_alpha(c) || c == '_'; }

/* A `-` tight only to following digits is a literal sign unless the
   previous character could end an expression. */
static bool sign_minus_context(char prev, char next) {
  if (!is_digit(next)) return false;
  if (prev == 0) return true;
  if (is_ident_char(prev) || is_expr_end_char(prev)) return false;
  return true;
}

/* Tightness: the previous character is an expression end on the same line
   (so `x: T` types, `p.x` projects, `list/map` qualifies). */
static bool tight_left(const Scanner *s) {
  if (s->saw_newline || s->spaced) return false;
  return is_ident_char(s->prev_char) || is_expr_end_char(s->prev_char);
}

/* ---------------------------------------------------------- keywords */

struct WordSym {
  const char *word;
  int symbol;
};

static const struct WordSym RESERVED_WORDS[] = {
    {"module", KW_MODULE},       {"where", KW_WHERE},
    {"data", KW_DATA},           {"codata", KW_CODATA},
    {"effect", KW_EFFECT},       {"signature", KW_SIGNATURE},
    {"instance", KW_INSTANCE},   {"import", KW_IMPORT},
    {"as", KW_AS},               {"type", KW_TYPE},
    {"opaque", KW_OPAQUE},       {"forall", KW_FORALL},
    {"Sigma", KW_SIGMA},         {"in", KW_IN},
    {"let", KW_LET},             {"letrec", KW_LETREC},
    {"if", KW_IF},               {"then", KW_THEN},
    {"else", KW_ELSE},           {"case", KW_CASE},
    {"of", KW_OF},               {"do", KW_DO},
    {"handle", KW_HANDLE},       {"with", KW_WITH},
    {"try", KW_TRY},             {"catch", KW_CATCH},
    {"prim", KW_PRIM},           {"law", KW_LAW},
    {"justify", KW_JUSTIFY},     {"spec", KW_SPEC},
    {"foreign", KW_FOREIGN},     {"export", KW_EXPORT},
    {"ccall", KW_CCALL},         {"component", KW_COMPONENT},
    {"proof", KW_PROOF},         {"corec", KW_COREC},
    {"infix", KW_INFIX},         {"infixl", KW_INFIXL},
    {"infixr", KW_INFIXR},       {"erased", KW_ERASED},
    {"own", KW_OWN},             {"return", KW_RETURN},
    {"resume", KW_RESUME},       {"meta", KW_META},
    {"fact", KW_FACT},
    {NULL, 0},
};

/* Contextual words: ordinary identifiers elsewhere. */
static const struct WordSym CONTEXTUAL_WORDS[] = {
    {"handler", KW_HANDLER},     {"unsafe", KW_UNSAFE},
    {"when", KW_WHEN},           {"uses", KW_USES},
    {"immarg", KW_IMMARG},       {"machine", KW_MACHINE},
    {"open", KW_OPEN},           {"extend", KW_EXTEND},
    {"named", KW_NAMED},         {"scoped", KW_SCOPED},
    {"use", KW_USE},             {"snapshot", KW_SNAPSHOT},
    {"using", KW_USING},         {"resolve", KW_RESOLVE},
    {"syntax", KW_SYNTAX},
    {"extending", KW_EXTENDING},
    {"quote-decls", KW_QUOTE_DECLS},
    {"quote-type", KW_QUOTE_TYPE},
    {"quote-instance", KW_QUOTE_INSTANCE},
    {"quote-value", KW_QUOTE_VALUE},
    {"table", KW_TABLE},         {"lattice", KW_LATTICE},
    {"attr", KW_ATTR},           {"rule", KW_RULE},
    {"lint", KW_LINT},           {"test", KW_TEST},
    {"deriving", KW_DERIVING},   {"hiding", KW_HIDING},
    {"shape", KW_SHAPE},         {"effects", KW_EFFECTS},
    {"via", KW_VIA},             {"family", KW_FAMILY},
    {"into", KW_INTO},           {"on", KW_ON},
    {"llvm", KW_LLVM},           {"wasm", KW_WASM},
    {"asm", KW_ASM},             {"clr", KW_CLR},
    {"jvm", KW_JVM},
    {NULL, 0},
};

static int lookup_word(const struct WordSym *table, const char *w) {
  for (const struct WordSym *p = table; p->word; p++) {
    if (strcmp(p->word, w) == 0) return p->symbol;
  }
  return -1;
}

static bool is_family_word(const char *w) {
  return strcmp(w, "llvm") == 0 || strcmp(w, "wasm") == 0 ||
         strcmp(w, "asm") == 0 || strcmp(w, "clr") == 0 ||
         strcmp(w, "jvm") == 0;
}

/* Symbol runs: reserved punctuation, then the documented fixity table;
   anything else is a plain `operator`. */
static int operator_symbol(const char *run) {
  static const struct WordSym OPS[] = {
      {"->", ARROW},         {"<-", LARROW},       {"<-?", LARROW_OPT},
      {"=>", DARROW},        {"!", BANG},          {"@", AT},
      {"..", DOTDOT},        {"=", EQUALS},        {"|", PIPE},
      {"~", TILDE},          {"*", OP_STAR},       {"/", OP_SLASH},
      {"%", OP_PERCENT},     {"+", OP_PLUS},       {"-", OP_MINUS},
      {"<<", OP_LTLT},       {">>", OP_GTGT},      {"&", OP_AMP},
      {"^", OP_CARET},       {"<>", OP_LTGT},      {"<*>", OP_LTSTAR},
      {"<$>", OP_STARGT},    {"<|>", OP_LTBAR},    {"==", OP_EQEQ},
      {"/=", OP_SLASHEQ},    {"<", OP_LT},         {"<=", OP_LE},
      {">", OP_GT},          {">=", OP_GE},        {"&&", OP_ANDAND},
      {"||", OP_BARBAR},     {">>=", OP_BIND},     {NULL, 0},
  };
  return lookup_word(OPS, run);
}

/* ------------------------------------------------------------- state */

void *tree_sitter_cinch_external_scanner_create(void) {
  Scanner *s = (Scanner *)calloc(1, sizeof(Scanner));
  s->cur_line = 1;
  s->cur_col = 1;
  s->line_leading = true;
  return s;
}

void tree_sitter_cinch_external_scanner_destroy(void *payload) {
  free(payload);
}

unsigned tree_sitter_cinch_external_scanner_serialize(void *payload,
                                                      char *buffer) {
  Scanner *s = (Scanner *)payload;
  size_t state_size = offsetof(Scanner, marks);
  if (state_size > TREE_SITTER_SERIALIZATION_BUFFER_SIZE) return 0;
  memcpy(buffer, s, state_size);
  return (unsigned)state_size;
}

void tree_sitter_cinch_external_scanner_deserialize(void *payload,
                                                    const char *buffer,
                                                    unsigned length) {
  Scanner *s = (Scanner *)payload;
  memset(s, 0, sizeof(Scanner));
  s->cur_line = 1;
  s->cur_col = 1;
  s->line_leading = true;
  size_t state_size = offsetof(Scanner, marks);
  if (length == state_size) memcpy(s, buffer, state_size);
}

/* ---------------------------------------------------------- scanning */

typedef struct {
  int kind;   /* enum TokenKind */
  int symbol; /* enum TokenType; -1 for words (chosen after the scan) */
  char word[MAX_WORD];
} TokenClass;

/* The mathematical spellings that the lexer reads as ASCII tokens
   (`normalize_unicode_math` in seed/src/lexer.rs). A row's index plus
   MATH_BASE is the character's byte in the scanner. */
static const struct MathSym {
  int32_t codepoint;
  const char *word; /* NULL for a symbol */
  int symbol;       /* -1 for a word */
} MATH_SYMBOLS[] = {
    {0x2200, "forall", -1},     /* for all */
    {0x2203, "exists", -1},     /* there exists */
    {0x00AC, "Not", -1},        /* not sign */
    {0x2192, NULL, ARROW},      /* rightwards arrow */
    {0x2190, NULL, LARROW},     /* leftwards arrow */
    {0x21D2, NULL, OPERATOR},   /* rightwards double arrow, `==>` */
    {0x2194, NULL, OPERATOR},   /* left right arrow, `<->` */
    {0x2264, NULL, OP_LE},      /* less than or equal */
    {0x2265, NULL, OP_GE},      /* greater than or equal */
    {0x2260, NULL, OP_SLASHEQ}, /* not equal */
    {0x2227, NULL, OP_ANDAND},  /* logical and */
    {0x2228, NULL, OP_BARBAR},  /* logical or */
    {0x2223, NULL, OPERATOR},   /* divides, `%|` */
    {0x00D7, NULL, OP_STAR},    /* multiplication sign */
};

#define MATH_COUNT (sizeof(MATH_SYMBOLS) / sizeof(MATH_SYMBOLS[0]))
#define NON_ASCII 0x80
#define MATH_BASE 0x81

/* The scanner works in bytes. Every token is ASCII apart from the
   mathematical spellings, so any other character becomes NON_ASCII. A plain
   cast would drop the high bits, and a bullet (U+2022) would close a string
   as `"` (0x22). */
static char scanner_char(int32_t c) {
  if (c < 0x80) return (char)c;
  for (size_t i = 0; i < MATH_COUNT; i++) {
    if (MATH_SYMBOLS[i].codepoint == c) return (char)(MATH_BASE + i);
  }
  return (char)NON_ASCII;
}

static const struct MathSym *math_symbol(char c) {
  unsigned char byte = (unsigned char)c;
  if (byte < MATH_BASE || byte >= MATH_BASE + MATH_COUNT) return NULL;
  return &MATH_SYMBOLS[byte - MATH_BASE];
}

/* The character at the scan position: replay first, then the lexer. */
static char peekc(const Scanner *s, TSLexer *lexer) {
  if (s->r_pos < s->r_len) return s->replay[s->r_pos];
  return scanner_char(lexer->lookahead);
}

static bool at_eof(const Scanner *s, TSLexer *lexer) {
  return peekc(s, lexer) == 0;
}

/* Mark the current position as a legal token end (the last mark wins;
   marks never move backwards). Everything consumed since the mark is
   tentative lookahead and is replayed rather than lost, so the buffer
   restarts at every mark: only the overflow past the final mark is ever
   rewound over. */
static void mark(Scanner *s, TSLexer *lexer) {
  if (!s->marks.on) return;
  lexer->mark_end(lexer);
  /* Only when the replay is exhausted is the buffer discardable: a mark
     taken mid-replay leaves characters the lookahead consumed physically
     but that this token has not logically consumed yet. Dropping them
     would lose the next tokens. */
  if (s->r_pos >= s->r_len) {
    s->r_len = 0;
    s->r_pos = 0;
  }
  s->marks.prev_char = s->prev_char;
  s->marks.saw_newline = s->saw_newline;
  s->marks.spaced = s->spaced;
  s->marks.line = s->cur_line;
  s->marks.col = s->cur_col;
  s->marks.leading = s->line_leading;
}

static void take(Scanner *s, TSLexer *lexer, bool skip) {
  char c;
  if (s->r_pos < s->r_len) {
    /* Replaying overflow past the mark: already consumed physically, so
       the lexer is not advanced again. */
    c = s->replay[s->r_pos++];
  } else {
    c = scanner_char(lexer->lookahead);
    lexer->advance(lexer, skip);
    /* Recorded even in the mark-free lookahead: the lookahead advances the
       real lexer, and the next token's scan must replay every character it
       consumed. */
    if (s->r_len < MAX_REPLAY) s->replay[s->r_len++] = c;
    /* Normal scanning reads at the buffer end; only the layout lookahead
       rewinds `r_pos`. */
    s->r_pos = s->r_len;
  }
  if (c == '\n') {
    s->cur_line++;
    s->cur_col = 1;
    s->line_leading = true;
    s->saw_newline = true;
  } else {
    s->cur_col++;
    if (c != ' ' && c != '\t' && c != '\r') {
      s->line_leading = false;
      s->prev_char = c;
      s->saw_newline = false;
      s->spaced = false;
    } else {
      s->spaced = true;
    }
  }
}

static void queue_push(Scanner *s, uint8_t sym) {
  if (s->q_len < MAX_QUEUE) s->queue[s->q_len++] = sym;
}

/* Continue a symbol run from the current position; `run` holds the
   characters consumed so far. */
static void scan_run(Scanner *s, TSLexer *lexer, char *run, size_t *rlen) {
  for (;;) {
    char c = peekc(s, lexer);
    if (c == '$') {
      /* `$` continues a run but never starts one; `$(` is a splice. */
      take(s, lexer, false);
      if (peekc(s, lexer) == '(') break; /* cut before the `$` */
      if (*rlen + 1 < MAX_WORD) run[(*rlen)++] = '$';
      mark(s, lexer);
      continue;
    }
    if (!is_symbol_char(c)) break;
    if (c == '-') {
      /* A negative-literal sign never joins a run (`=-3`). */
      char prev = s->prev_char;
      take(s, lexer, false);
      if (sign_minus_context(prev, peekc(s, lexer))) break;
      if (*rlen + 1 < MAX_WORD) run[(*rlen)++] = '-';
      mark(s, lexer);
      continue;
    }
    if (*rlen + 1 < MAX_WORD) run[(*rlen)++] = c;
    take(s, lexer, false);
    mark(s, lexer);
  }
  run[*rlen] = 0;
}

/* A number; `.` starts a float only when a digit follows, and the number
   may end before it (`1.foo`). */
static int scan_number(Scanner *s, TSLexer *lexer) {
  bool is_float = false;
  if (peekc(s, lexer) == '0') {
    take(s, lexer, false);
    mark(s, lexer);
    char n1 = peekc(s, lexer);
    if (n1 == 'x' || n1 == 'X') {
      take(s, lexer, false);
      unsigned digits = 0;
      for (;;) {
        char d = peekc(s, lexer);
        if (is_hex_digit(d)) {
          digits++;
          take(s, lexer, false);
          mark(s, lexer);
        } else if (d == '_') {
          take(s, lexer, false);
        } else {
          break;
        }
      }
      if (digits == 0) return -1;
      return INT_LITERAL;
    }
    while (is_digit(peekc(s, lexer)) || peekc(s, lexer) == '_') {
      take(s, lexer, false);
      mark(s, lexer);
    }
  } else {
    while (is_digit(peekc(s, lexer)) || peekc(s, lexer) == '_') {
      take(s, lexer, false);
      mark(s, lexer);
    }
  }
  if (peekc(s, lexer) == '.') {
    take(s, lexer, false); /* cut before the dot stays marked */
    if (is_digit(peekc(s, lexer))) {
      is_float = true;
      while (is_digit(peekc(s, lexer)) || peekc(s, lexer) == '_') {
        take(s, lexer, false);
        mark(s, lexer);
      }
      if (peekc(s, lexer) == 'e' || peekc(s, lexer) == 'E') {
        take(s, lexer, false);
        if (peekc(s, lexer) == '+' || peekc(s, lexer) == '-') {
          take(s, lexer, false);
        }
        while (is_digit(peekc(s, lexer))) {
          take(s, lexer, false);
          mark(s, lexer);
        }
      }
    }
  }
  return is_float ? FLOAT_LITERAL : INT_LITERAL;
}

/* An escape after the backslash. */
static bool scan_escape(Scanner *s, TSLexer *lexer) {
  if (at_eof(s, lexer)) return false;
  char c = peekc(s, lexer);
  take(s, lexer, false);
  switch (c) {
  case '\\':
  case '"':
  case '\'':
  case 'n':
  case 'r':
  case 't':
    return true;
  case 'u':
    if (peekc(s, lexer) != '{') return false;
    take(s, lexer, false);
    for (;;) {
      if (at_eof(s, lexer)) return false;
      char h = peekc(s, lexer);
      if (h == '}') {
        take(s, lexer, false);
        return true;
      }
      if (!is_hex_digit(h)) return false;
      take(s, lexer, false);
    }
  default:
    return false;
  }
}

/* The rest of a triple-quoted string, which can span lines. */
static bool scan_triple_string(Scanner *s, TSLexer *lexer) {
  unsigned quotes = 0;
  while (!at_eof(s, lexer)) {
    char c = peekc(s, lexer);
    take(s, lexer, false);
    if (c == '\\') {
      if (!at_eof(s, lexer)) take(s, lexer, false);
      quotes = 0;
      continue;
    }
    quotes = c == '"' ? quotes + 1 : 0;
    if (quotes == 3) {
      mark(s, lexer);
      return true;
    }
  }
  return false;
}

static bool scan_string(Scanner *s, TSLexer *lexer) {
  take(s, lexer, false); /* the opening quote */
  if (peekc(s, lexer) == '"') {
    take(s, lexer, false);
    mark(s, lexer); /* the empty string, unless a third quote follows */
    if (peekc(s, lexer) != '"') return true;
    take(s, lexer, false);
    return scan_triple_string(s, lexer);
  }
  for (;;) {
    if (at_eof(s, lexer)) return false;
    char c = peekc(s, lexer);
    if (c == '\n' || c == '\r') return false;
    if (c == '"') {
      take(s, lexer, false);
      mark(s, lexer);
      return true;
    }
    if (c == '\\') {
      take(s, lexer, false);
      if (!scan_escape(s, lexer)) return false;
    } else {
      take(s, lexer, false);
    }
    mark(s, lexer);
  }
}

/* An identifier from the current position: identifier characters plus
   dash glue, including the sigils `!` and `?`. The first character is
   taken by the caller (a word never starts with a sigil), and a `!` tight
   before a token tree opener is the macro invocation's bang (`x!(...)`),
   so it ends the word there and `bang_pending` turns the opener into a
   TOKEN_TREE. */
static void scan_word_rest(Scanner *s, TSLexer *lexer, char *word,
                           size_t *len) {
  for (;;) {
    char c = peekc(s, lexer);
    if (c == '!') {
      take(s, lexer, false); /* cut before the bang stays marked */
      char next = peekc(s, lexer);
      if (next == '(' || next == '[' || next == '{') return;
      if (*len + 1 < MAX_WORD) word[(*len)++] = '!';
      mark(s, lexer);
    } else if (is_ident_char(c)) {
      if (*len + 1 < MAX_WORD) word[(*len)++] = c;
      take(s, lexer, false);
      mark(s, lexer);
    } else if (c == '-') {
      take(s, lexer, false); /* cut before the dash stays marked */
      if (is_dash_glue_char(peekc(s, lexer))) {
        if (*len + 1 < MAX_WORD) word[(*len)++] = '-';
      } else {
        return;
      }
    } else {
      return;
    }
  }
}

/* The rest of a path in a Symbol or type Name literal: `'relation/eq/Eq`. */
static void scan_literal_path(Scanner *s, TSLexer *lexer, char *word,
                              size_t *len) {
  while (peekc(s, lexer) == '/') {
    take(s, lexer, false); /* the literal stays marked before the slash */
    if (!is_word_start(peekc(s, lexer))) return;
    if (*len + 1 < MAX_WORD) word[(*len)++] = '/';
    scan_word_rest(s, lexer, word, len);
  }
}

/* The balanced raw capture of a `prim` fragment; the opening `{` is
   consumed. */
static bool scan_fragment(Scanner *s, TSLexer *lexer) {
  unsigned depth = 1;
  bool in_str = false;
  while (!at_eof(s, lexer)) {
    char c = peekc(s, lexer);
    if (in_str) {
      if (c == '\\') {
        take(s, lexer, false);
        if (!at_eof(s, lexer)) take(s, lexer, false);
      } else if (c == '"') {
        in_str = false;
        take(s, lexer, false);
      } else if (c == '\n') {
        return false;
      } else {
        take(s, lexer, false);
      }
      continue;
    }
    if (c == '"') {
      in_str = true;
      take(s, lexer, false);
    } else if (c == '{') {
      depth++;
      take(s, lexer, false);
    } else if (c == '}') {
      depth--;
      take(s, lexer, false);
      if (depth == 0) {
        mark(s, lexer);
        return true;
      }
    } else {
      take(s, lexer, false);
    }
  }
  return false;
}

/* Take the next character if it's this one. */
static bool take_if(Scanner *s, TSLexer *lexer, char wanted) {
  if (peekc(s, lexer) != wanted) return false;
  take(s, lexer, false);
  return true;
}

/* The balanced raw capture of a macro token tree (`name!(...)`) or a
   syntax island (`name!{...}`); the opening delimiter is consumed and
   `depth` starts at one. Comments are trivia inside. An island can hold
   any text, so only its braces count, as in seed/src/island.rs. */
static bool scan_token_tree(Scanner *s, TSLexer *lexer, unsigned depth,
                            char close) {
  bool in_str = false;
  while (!at_eof(s, lexer)) {
    char c = peekc(s, lexer);
    take(s, lexer, false);
    if (in_str) {
      if (c == '\\') {
        if (!at_eof(s, lexer)) take(s, lexer, false);
      } else if (c == '"') {
        in_str = false;
      }
      continue;
    }
    if (c == '\'') {
      /* Tick, one character, tick is a `Char`, so the brace in `'}'` closes
         nothing. After any other tick, as in `'name` or the text of a page,
         the character that follows counts as usual. */
      if (take_if(s, lexer, '\\')) {
        if (!at_eof(s, lexer)) take(s, lexer, false);
        while (peekc(s, lexer) != '\'' && peekc(s, lexer) != '\n' &&
               !at_eof(s, lexer))
          take(s, lexer, false);
        take_if(s, lexer, '\'');
        continue;
      }
      if (at_eof(s, lexer)) break;
      c = peekc(s, lexer);
      take(s, lexer, false);
      if (take_if(s, lexer, '\'')) continue;
    }
    if (c == '"') {
      in_str = true;
    } else if (c == '<' && take_if(s, lexer, '!') &&
               take_if(s, lexer, '-') && take_if(s, lexer, '-')) {
      /* A comment in markup ends at `-->`, not with the line. */
      unsigned dashes = 0;
      while (!at_eof(s, lexer)) {
        char e = peekc(s, lexer);
        take(s, lexer, false);
        if (e == '>' && dashes >= 2) break;
        dashes = e == '-' ? dashes + 1 : 0;
      }
    } else if (c == '-' && peekc(s, lexer) == '-') {
      while (peekc(s, lexer) != '\n' && !at_eof(s, lexer))
        take(s, lexer, false);
    } else if (c == '{' && take_if(s, lexer, '-')) {
      unsigned d2 = 1;
      while (d2 > 0 && !at_eof(s, lexer)) {
        char e = peekc(s, lexer);
        take(s, lexer, false);
        if (e == '{' && take_if(s, lexer, '-'))
          d2++;
        else if (e == '-' && take_if(s, lexer, '}'))
          d2--;
      }
    } else if (c == '{' || (close != '}' && (c == '(' || c == '['))) {
      depth++;
    } else if (c == '}' || (close != '}' && (c == ')' || c == ']'))) {
      depth--;
      if (depth == 0) {
        if (c != close) return false;
        mark(s, lexer);
        return true;
      }
    }
  }
  return false;
}

/* Raw attribute arguments: `( ... )` with opaque strings, or the
   `= literal` / space-separated-string tail up to `]`. */
static bool scan_attr_args(Scanner *s, TSLexer *lexer) {
  if (peekc(s, lexer) == '(') {
    take(s, lexer, false);
    unsigned depth = 1;
    bool in_str = false;
    while (!at_eof(s, lexer)) {
      char d = peekc(s, lexer);
      if (in_str) {
        if (d == '\\') {
          take(s, lexer, false);
          if (!at_eof(s, lexer)) take(s, lexer, false);
        } else if (d == '"') {
          in_str = false;
          take(s, lexer, false);
        } else {
          take(s, lexer, false);
        }
        continue;
      }
      if (d == '"') {
        in_str = true;
        take(s, lexer, false);
      } else if (d == '(') {
        depth++;
        take(s, lexer, false);
      } else if (d == ')') {
        depth--;
        take(s, lexer, false);
        if (depth == 0) {
          mark(s, lexer);
          return true;
        }
      } else {
        take(s, lexer, false);
      }
    }
    return false;
  }
  if (peekc(s, lexer) == '=') {
    /* At least the `=` is consumed and marked, so the token is never zero
       width. */
    if (at_eof(s, lexer)) return false;
    while (peekc(s, lexer) != ']' && !at_eof(s, lexer)) {
      take(s, lexer, false);
      mark(s, lexer);
    }
    return true;
  }
  if (peekc(s, lexer) == '"') {
    /* A space-separated quoted string argument (`#[trust "reason"]`,
       `#![profile "jpl"]`). */
    return scan_string(s, lexer);
  }
  return false;
}

static bool scan_attr_name(Scanner *s, TSLexer *lexer) {
  unsigned n = 0;
  for (;;) {
    char c = peekc(s, lexer);
    if (is_ident_char(c) || c == '.' || c == '-') {
      n++;
      take(s, lexer, false);
      mark(s, lexer);
    } else {
      break;
    }
  }
  return n > 0;
}

/* `%0`, `%1`, `%aff`, `%many` are reserved multiplicities; any other run
   starting with `%` is an ordinary operator. The multiplicity is encoded
   in the first byte of the run text for the caller. */
static void scan_percent(Scanner *s, TSLexer *lexer, char *run,
                         size_t *rlen) {
  run[(*rlen)++] = '%';
  take(s, lexer, false);
  mark(s, lexer);
  char n1 = peekc(s, lexer);
  int mult = -1;
  bool consumed = false;
  if (n1 == '0' || n1 == '1') {
    char save = n1;
    take(s, lexer, false);
    consumed = true;
    if (!is_ident_char(peekc(s, lexer))) {
      mult = save == '0' ? MULT_ZERO : MULT_ONE;
    }
  } else if (n1 == 'a') {
    take(s, lexer, false);
    consumed = true;
    if (peekc(s, lexer) == 'f') {
      take(s, lexer, false);
      if (peekc(s, lexer) == 'f') {
        take(s, lexer, false);
        if (!is_ident_char(peekc(s, lexer))) mult = MULT_AFF;
      }
    }
  } else if (n1 == 'm') {
    take(s, lexer, false);
    consumed = true;
    if (peekc(s, lexer) == 'a') {
      take(s, lexer, false);
      if (peekc(s, lexer) == 'n') {
        take(s, lexer, false);
        if (peekc(s, lexer) == 'y') {
          take(s, lexer, false);
          if (!is_ident_char(peekc(s, lexer))) mult = MULT_MANY;
        }
      }
    }
  }
  if (mult >= 0) {
    mark(s, lexer);
    run[*rlen] = 0;
    run[0] = (char)(mult == MULT_ZERO ? 1 : mult == MULT_ONE ? 2
                                            : mult == MULT_AFF ? 3
                                                               : 4);
    run[*rlen = 1] = 0;
    return;
  }
  if (consumed) {
    /* The failed spelling characters are not symbol characters: the token
       is the bare `%` and they are re-lexed as a word. */
    run[*rlen] = 0;
    return;
  }
  scan_run(s, lexer, run, rlen);
}

/* Keyword extraction is ours (every terminal is external). `next` is the
   classification of the following real token (or NULL at end of input);
   the contextual words are accepted only where the parser can use them. */
static int word_symbol(const bool *valid, const char *word,
                       const TokenClass *next, bool after_qual_slash,
                       bool followed_by_qual_slash, bool next_on_line) {
  /* A keyword spelling in path position is a path segment (`data/list`,
     `crypto/type`). */
  if (!after_qual_slash && !followed_by_qual_slash) {
    int r = lookup_word(RESERVED_WORDS, word);
    if (r >= 0 && valid[r]) return r;
    /* A reserved word that the parser cannot use here is still a word: the
       grammar accepts keyword spellings as field labels and names, so fall
       through to the identifier terminals. */
    if (r >= 0) return (word[0] >= 'A' && word[0] <= 'Z') ? CONSTRUCTOR : IDENTIFIER;
  }
  if (strcmp(word, "_") == 0) return WILDCARD;
  bool is_con = word[0] >= 'A' && word[0] <= 'Z';
  int ctx = lookup_word(CONTEXTUAL_WORDS, word);
  if (ctx >= 0) {
    switch (ctx) {
    case KW_SHAPE:
    case KW_EFFECTS:
      if (valid[ctx] && next && next->kind == KIND_WORD &&
          next->word[0] >= 'A' && next->word[0] <= 'Z') return ctx;
      break;
    case KW_HANDLER:
      /* `handler Eff` in atom position: only where a term can start and a
         constructor follows. */
      if (valid[KW_HANDLER] && next && next->kind == KIND_WORD &&
          next->word[0] >= 'A' && next->word[0] <= 'Z') {
        return KW_HANDLER;
      }
      break;
    case KW_MACHINE:
      /* `machine Name`: a function can be called `machine` too. */
      if (valid[KW_MACHINE] && next && next->kind == KIND_WORD &&
          next->word[0] >= 'A' && next->word[0] <= 'Z') {
        return KW_MACHINE;
      }
      break;
    case KW_UNSAFE:
      /* The prefix only appears before `prim` or a registered family. */
      if (valid[KW_UNSAFE] && next && next->kind == KIND_WORD &&
          (strcmp(next->word, "prim") == 0 || is_family_word(next->word))) {
        return KW_UNSAFE;
      }
      break;
    case KW_HIDING:
      /* `import X hiding (a, b)`: only before `(`. */
      if (valid[KW_HIDING] && next && next->kind == KIND_LPAREN) return KW_HIDING;
      break;
    case KW_NAMED:
      /* `named instance` and `named resolve instance` only. */
      if (valid[KW_NAMED] && next && next->kind == KIND_WORD &&
          (strcmp(next->word, "instance") == 0 ||
           strcmp(next->word, "resolve") == 0)) {
        return KW_NAMED;
      }
      break;
    case KW_SYNTAX:
      /* `import syntax web/html`: a module can be called `syntax` too. */
      if (valid[KW_SYNTAX] && next_on_line && next &&
          next->kind == KIND_WORD &&
          strcmp(next->word, "as") != 0 && strcmp(next->word, "hiding") != 0) {
        return KW_SYNTAX;
      }
      break;
    case KW_RESOLVE:
      /* `resolve instance` only. */
      if (valid[KW_RESOLVE] && next && next->kind == KIND_WORD &&
          strcmp(next->word, "instance") == 0) {
        return KW_RESOLVE;
      }
      break;
    case KW_SCOPED:
      if (valid[KW_SCOPED] && next && next->kind == KIND_WORD &&
          (strcmp(next->word, "meta") == 0 || strcmp(next->word, "fact") == 0)) {
        return KW_SCOPED;
      }
      break;
    case KW_USE:
      if (valid[KW_USE] && next && next->kind == KIND_WORD &&
          strcmp(next->word, "meta") == 0) {
        return KW_USE;
      }
      break;
    case KW_OPEN:
      if (valid[KW_OPEN] && next && next->kind == KIND_WORD &&
          strcmp(next->word, "data") == 0) {
        return KW_OPEN;
      }
      break;
    case KW_TABLE:
    case KW_LATTICE:
    case KW_ATTR:
    case KW_RULE:
    case KW_LINT:
    case KW_TEST:
      if (valid[ctx]) return ctx;
      break;
    default:
      if (valid[ctx]) return ctx;
      break;
    }
  }
  return is_con ? CONSTRUCTOR : IDENTIFIER;
}

/* ------------------------------------------------------- scan_token */

/* One pass over the token at the cursor. Marks on: the real scan; marks
   off: the layout lookahead, where everything consumed is discarded past
   the enclosing mark. */
static bool scan_token(Scanner *s, TSLexer *lexer, TokenClass *out) {
  out->kind = KIND_OTHER;
  out->symbol = -1;
  out->word[0] = 0;

  if (s->attr_state == 1) {
    if (!scan_attr_name(s, lexer)) return false;
    out->symbol = ATTR_NAME;
    return true;
  }
  if (s->attr_state == 2) {
    char c = peekc(s, lexer);
    if (c == ']') {
      take(s, lexer, false);
      mark(s, lexer);
      out->symbol = RBRACKET;
      out->kind = KIND_ATTR_CLOSE;
      return true;
    }
    /* `#[name(args)]`, `#[name = literal]`, or a space-separated quoted
       argument (`#![profile "jpl"]`; the whitespace before it is skipped
       by the scan loop, so the quote is the first character seen). */
    if (c == '(' || c == '=' || c == '"') {
      if (!scan_attr_args(s, lexer)) return false;
      out->symbol = ATTR_ARGS;
      return true;
    }
    return false;
  }

  char c0 = peekc(s, lexer);

  const struct MathSym *math = math_symbol(c0);
  if (math) {
    take(s, lexer, false);
    mark(s, lexer);
    out->symbol = math->symbol;
    if (math->word) {
      out->kind = KIND_WORD;
      strncpy(out->word, math->word, MAX_WORD - 1);
      s->word_before_slash = false;
    }
    return true;
  }

  if (c0 == ')') {
    take(s, lexer, false);
    mark(s, lexer);
    out->symbol = RPAREN;
    out->kind = KIND_RPAREN;
    return true;
  }
  if (c0 == '}') {
    take(s, lexer, false);
    mark(s, lexer);
    out->symbol = RBRACE;
    out->kind = KIND_RBRACE;
    return true;
  }
  if (c0 == ']') {
    take(s, lexer, false);
    mark(s, lexer);
    out->symbol = RBRACKET;
    out->kind = KIND_RBRACKET;
    return true;
  }
  if (c0 == ',') {
    take(s, lexer, false);
    mark(s, lexer);
    out->symbol = COMMA;
    return true;
  }
  if (c0 == ';') {
    take(s, lexer, false);
    mark(s, lexer);
    out->symbol = SEMICOLON;
    return true;
  }
  if (c0 == '.') {
    /* `.` is one of: `..` (spread / open row / range), a float's point
       (handled by the number scanner), a tight projection (`p.x`), a
       leading optic (`.user.name`), or a plain dot (`forall a. T`). */
    bool tight = tight_left(s);
    take(s, lexer, false);
    char next = peekc(s, lexer);
    if (next == '.') {
      take(s, lexer, false);
      mark(s, lexer);
      out->symbol = DOTDOT;
      return true;
    }
    /* A tight `.` followed by a name, `[`, or a splice `$(` projects
       (`.field`, `.[i]`, `.$(expr)`). The splice case takes the `$` and
       looks past it. */
    bool optic_next = is_alpha(next) || next == '_' || next == '[' ||
                      next == '$';
    if (tight && optic_next) {
      mark(s, lexer);
      out->symbol = PROJ_DOT;
      return true;
    }
    if (!tight && optic_next) {
      mark(s, lexer);
      out->symbol = OPTIC_DOT;
      return true;
    }
    mark(s, lexer);
    out->symbol = DOT;
    return true;
  }
  if (c0 == '\\') {
    take(s, lexer, false);
    mark(s, lexer);
    out->symbol = BACKSLASH;
    return true;
  }
  if (c0 == '"') {
    if (!scan_string(s, lexer)) return false;
    out->symbol = STRING_LITERAL;
    return true;
  }
  if (c0 == '(') {
    if (s->bang_pending) {
      take(s, lexer, false);
      if (!scan_token_tree(s, lexer, 1, ')')) return false;
      out->symbol = TOKEN_TREE;
      return true;
    }
    take(s, lexer, false);
    mark(s, lexer);
    out->symbol = LPAREN;
    out->kind = KIND_LPAREN;
    return true;
  }
  if (c0 == '[') {
    take(s, lexer, false);
    if (peekc(s, lexer) == '|') {
      take(s, lexer, false);
      mark(s, lexer);
      out->symbol = LQUOTE;
      out->kind = KIND_LQUOTE;
      return true;
    }
    if (s->bang_pending) {
      if (!scan_token_tree(s, lexer, 1, ']')) return false;
      out->symbol = TOKEN_TREE;
      return true;
    }
    mark(s, lexer);
    out->symbol = LBRACKET;
    out->kind = KIND_LBRACKET;
    return true;
  }
  if (c0 == '{') {
    take(s, lexer, false);
    if (peekc(s, lexer) == '-') {
      /* Block comment (nested): trivia. */
      take(s, lexer, false);
      unsigned depth = 1;
      while (depth > 0 && !at_eof(s, lexer)) {
        char e = peekc(s, lexer);
        if (e == '{') {
          take(s, lexer, false);
          if (peekc(s, lexer) == '-') {
            take(s, lexer, false);
            depth++;
          }
        } else if (e == '-') {
          take(s, lexer, false);
          if (peekc(s, lexer) == '}') {
            take(s, lexer, false);
            depth--;
          }
        } else {
          take(s, lexer, false);
        }
      }
      if (depth != 0) return false;
      mark(s, lexer);
      out->symbol = COMMENT;
      out->kind = KIND_COMMENT;
      return true;
    }
    if (s->bang_pending) {
      if (!scan_token_tree(s, lexer, 1, '}')) return false;
      out->symbol = TOKEN_TREE;
      return true;
    }
    if (s->prim_active && s->prim_in_body && is_family_word(s->last_word)) {
      if (!scan_fragment(s, lexer)) return false;
      out->symbol = PRIM_FRAGMENT;
      return true;
    }
    mark(s, lexer);
    out->symbol = LBRACE;
    out->kind = KIND_LBRACE;
    return true;
  }
  if (c0 == '|') {
    take(s, lexer, false);
    if (peekc(s, lexer) == ']') {
      take(s, lexer, false);
      mark(s, lexer);
      out->symbol = RQUOTE;
      out->kind = KIND_RQUOTE;
      return true;
    }
    char run[MAX_WORD];
    size_t rlen = 0;
    run[rlen++] = '|';
    mark(s, lexer);
    scan_run(s, lexer, run, &rlen);
    out->symbol = operator_symbol(run);
    if (out->symbol < 0) out->symbol = OPERATOR;
    return true;
  }
  if (c0 == '$') {
    take(s, lexer, false);
    if (peekc(s, lexer) == '(') {
      take(s, lexer, false);
      mark(s, lexer);
      out->symbol = SPLICE_OPEN;
      out->kind = KIND_SPLICE;
      return true;
    }
    mark(s, lexer);
    out->symbol = DOLLAR;
    return true;
  }
  if (c0 == '#') {
    take(s, lexer, false);
    if (peekc(s, lexer) == '[') {
      take(s, lexer, false);
      mark(s, lexer);
      out->symbol = ATTR_OPEN;
      return true;
    }
    if (peekc(s, lexer) == '!') {
      take(s, lexer, false);
      if (peekc(s, lexer) == '[') {
        take(s, lexer, false);
        mark(s, lexer);
        out->symbol = INNER_ATTR_OPEN;
        return true;
      }
      /* `#!` without `[` is an operator run. */
      char run[MAX_WORD];
      size_t rlen = 0;
      run[rlen++] = '#';
      run[rlen++] = '!';
      scan_run(s, lexer, run, &rlen);
      out->symbol = operator_symbol(run);
      if (out->symbol < 0) out->symbol = OPERATOR;
      return true;
    }
    char run[MAX_WORD];
    size_t rlen = 0;
    run[rlen++] = '#';
    mark(s, lexer);
    scan_run(s, lexer, run, &rlen);
    out->symbol = operator_symbol(run);
    if (out->symbol < 0) out->symbol = OPERATOR;
    return true;
  }
  if (c0 == '\'') {
    /* Tick syntax: tick, one character, tick is a `Char` and wins; `''T`
       is a type Name; `'foo` a Symbol. */
    take(s, lexer, false); /* the tick */
    char c1 = peekc(s, lexer);
    if (c1 == '\\') {
      take(s, lexer, false);
      if (!scan_escape(s, lexer)) return false;
      mark(s, lexer);
      if (peekc(s, lexer) != '\'') return false;
      take(s, lexer, false);
      mark(s, lexer);
      out->symbol = CHAR_LITERAL;
      return true;
    }
    if (c1 == '\'') {
      take(s, lexer, false);
      if (!is_word_start(peekc(s, lexer))) return false;
      size_t len = 0;
      scan_word_rest(s, lexer, out->word, &len);
      scan_literal_path(s, lexer, out->word, &len);
    out->word[len] = 0;
      out->symbol = TYPE_NAME_LITERAL;
      return true;
    }
    if (c1 == '\n' || c1 == '\r' || at_eof(s, lexer)) return false;
    take(s, lexer, false); /* the one character */
    if (peekc(s, lexer) == '\'') {
      take(s, lexer, false);
      mark(s, lexer);
      out->symbol = CHAR_LITERAL;
      return true;
    }
    /* A Symbol literal: the word continues from the character taken. */
    size_t len = 0;
    if (len + 1 < MAX_WORD) out->word[len++] = c1;
    mark(s, lexer);
    scan_word_rest(s, lexer, out->word, &len);
    scan_literal_path(s, lexer, out->word, &len);
    out->word[len] = 0;
    out->symbol = SYMBOL_LITERAL;
    return true;
  }
  if (is_digit(c0)) {
    int n = scan_number(s, lexer);
    if (n < 0) return false;
    out->symbol = n;
    return true;
  }
  if (is_word_start(c0)) {
    size_t len = 0;
    scan_word_rest(s, lexer, out->word, &len);
    out->word[len] = 0;
    out->kind = KIND_WORD;
    out->symbol = -1;
    /* Recorded here because the word's final mark is still the lexer's
       position; a mark-free lookahead later moves it far ahead. */
    s->word_before_slash = peekc(s, lexer) == '/';
    return true;
  }
  if (c0 == '-') {
    /* Comment, negative literal, or symbol run. */
    char prev = s->prev_char;
    take(s, lexer, false);
    if (peekc(s, lexer) == '-') {
      while (peekc(s, lexer) != '\n' && !at_eof(s, lexer))
        take(s, lexer, false);
      mark(s, lexer);
      out->symbol = COMMENT;
      out->kind = KIND_COMMENT;
      return true;
    }
    if (sign_minus_context(prev, peekc(s, lexer))) {
      int n = scan_number(s, lexer);
      if (n < 0) return false;
      out->symbol = n;
      return true;
    }
    char run[MAX_WORD];
    size_t rlen = 0;
    run[rlen++] = '-';
    mark(s, lexer);
    scan_run(s, lexer, run, &rlen);
    out->symbol = operator_symbol(run);
    if (out->symbol < 0) out->symbol = OPERATOR;
    return true;
  }
  if (c0 == ':') {
    /* Multi-character runs (`::`, `:=`, `@:`) are operators; a single `:`
       tight on the left is the typing colon and otherwise cons. The
       previous character is the one just before the cursor, which during a
       mark-free lookahead is the replay/tracking record, not the lexer's
       position. */
    /* Tight on the left (`x: T`, `(0: U128)`) is the typing colon; spaced
       or after a delimiter (`x : xs`, `1 : Nil`, `(:)`) is cons. The
       decision reads the character before the token, which the caller
       restored. */
    bool tight = tight_left(s);
    take(s, lexer, false);
    mark(s, lexer);
    char next = peekc(s, lexer);
    if (!is_symbol_char(next)) {
      out->symbol = tight ? COLON : OP_CONS;
      return true;
    }
    char run[MAX_WORD];
    size_t rlen = 0;
    run[rlen++] = ':';
    scan_run(s, lexer, run, &rlen);
    out->symbol = operator_symbol(run);
    if (out->symbol < 0) out->symbol = OPERATOR;
    return true;
  }
  if (c0 == '/') {
    /* A single `/` tight on both sides with a path segment after it
       qualifies; otherwise it is division. */
    bool tight = tight_left(s);
    take(s, lexer, false);
    mark(s, lexer);
    char next = peekc(s, lexer);
    if (!is_symbol_char(next) && tight && (is_alpha(next) || next == '_')) {
      out->symbol = QUAL_SLASH;
      return true;
    }
    if (!is_symbol_char(next) && tight && next == '(') {
      /* `semigroup/(<>)`: a parenthesized operator after the slash. */
      out->symbol = QUAL_SLASH;
      return true;
    }
    char run[MAX_WORD];
    size_t rlen = 0;
    run[rlen++] = '/';
    mark(s, lexer);
    scan_run(s, lexer, run, &rlen);
    out->symbol = operator_symbol(run);
    if (out->symbol < 0) out->symbol = OPERATOR;
    return true;
  }
  if (is_symbol_char(c0)) {
    if (c0 == '%') {
      char run[MAX_WORD];
      size_t rlen = 0;
      scan_percent(s, lexer, run, &rlen);
      if (rlen == 1 && run[0] <= 4 && run[0] >= 1) {
        out->symbol = run[0] == 1   ? MULT_ZERO
                      : run[0] == 2 ? MULT_ONE
                      : run[0] == 3 ? MULT_AFF
                                    : MULT_MANY;
        return true;
      }
      out->symbol = operator_symbol(run);
      if (out->symbol < 0) out->symbol = OPERATOR;
      return true;
    }
    char run[MAX_WORD];
    size_t rlen = 0;
    run[rlen++] = c0;
    take(s, lexer, false);
    mark(s, lexer);
    scan_run(s, lexer, run, &rlen);
    out->symbol = operator_symbol(run);
    if (out->symbol < 0) out->symbol = OPERATOR;
    return true;
  }
  return false;
}

/* ------------------------------------------------------------ layout */

static bool frame_is_block(uint8_t kind) {
  return kind == FRAME_BLOCK || kind == FRAME_BLOCK_LET;
}

static void push_frame(Scanner *s, uint8_t kind, uint16_t col) {
  if (s->n_frames < MAX_FRAMES) {
    Frame *f = &s->frames[s->n_frames++];
    f->kind = kind;
    f->col = col;
  }
}

static void close_blocks_above(Scanner *s, uint32_t col) {
  while (s->n_frames > 0 && frame_is_block(s->frames[s->n_frames - 1].kind) &&
         s->frames[s->n_frames - 1].col > col) {
    s->n_frames--;
    queue_push(s, LAYOUT_CLOSE);
  }
}

/* The innermost enclosing implicit block's column (0 when none). */
static uint32_t enclosing_block_col(const Scanner *s) {
  for (long i = (long)s->n_frames - 1; i >= 0; i--) {
    if (frame_is_block(s->frames[i].kind)) return s->frames[i].col;
  }
  return 0;
}

static void layout_machine(Scanner *s, const TokenClass *tc, uint32_t tok_col,
                           uint32_t tok_line) {
  bool check = true;
  /* These concern the token right after the one that set them. */
  bool with_group = s->with_paren_pending;
  bool own_in = s->supply_in_pending;
  s->with_paren_pending = false;
  s->supply_in_pending = false;
  bool is_lparen_like = tc->kind == KIND_LPAREN || tc->kind == KIND_SPLICE;
  bool same_line = s->prev_tok_valid && tok_line == s->prev_tok_line;

  /* A declaration or handler header opens its body block. */
  if (s->header_pending && s->n_frames != s->header_depth) {
    /* Inside a header's own `(...)`/`[...]`: the body cannot start. */
  } else if (s->header_pending) {
    if (tc->kind == KIND_EOF) {
      queue_push(s, LAYOUT_OPEN);
      queue_push(s, LAYOUT_CLOSE);
      s->header_pending = false;
      return;
    }
    /* A `{` on the header line is a refinement type in a `prim` signature
       (`prim f: (c: Char) -> { r: U32 | P }`), not the body block: a prim
       body always starts on its own indented line. */
    if (tc->kind == KIND_LBRACE && !(s->header_is_prim && same_line)) {
      push_frame(s, FRAME_BRACE, 0);
      s->header_pending = false;
      if (s->header_is_prim) s->prim_in_body = true;
      s->prev_tok_line = tok_line;
      s->prev_tok_valid = true;
      return;
    }
    if (tc->kind == KIND_RPAREN || tc->kind == KIND_RBRACKET ||
        tc->kind == KIND_RBRACE || tc->symbol == SEMICOLON) {
      /* A bodyless header before a closing delimiter: an empty block. */
      queue_push(s, LAYOUT_OPEN);
      queue_push(s, LAYOUT_CLOSE);
      s->header_pending = false;
    } else if (!same_line && s->prev_symbol != COLON &&
               s->prev_symbol != DARROW && s->prev_symbol != ARROW &&
               s->prev_symbol != COMMA) {
      /* After one of those, the header goes on over the line end. */
      if (tok_col > s->header_col) {
        uint32_t enc = enclosing_block_col(s);
        if (enc != 0 && tok_col <= enc) {
          /* Must indent farther than the enclosing block; refuse to open so
             the parser reports the divergence. */
          s->header_pending = false;
        } else {
          push_frame(s, FRAME_BLOCK, (uint16_t)tok_col);
          queue_push(s, LAYOUT_OPEN);
          s->header_pending = false;
          if (s->header_is_prim) s->prim_in_body = true;
          check = false;
        }
      } else {
        queue_push(s, LAYOUT_OPEN);
        queue_push(s, LAYOUT_CLOSE);
        s->header_pending = false;
      }
    }
  }

  /* A block opened by `of`, `do`, `let`, `letrec`, `where`, `quote-*`. */
  if (s->pending_layout) {
    s->pending_layout = false;
    if (tc->kind == KIND_EOF) {
      queue_push(s, LAYOUT_OPEN);
      queue_push(s, LAYOUT_CLOSE);
    } else if (tc->kind == KIND_LBRACE) {
      push_frame(s, FRAME_BRACE,
                 s->pending_layout_is_let ? DELIM_BEFORE_IN : DELIM_PLAIN);
      s->prev_tok_line = tok_line;
      s->prev_tok_valid = true;
      return;
    } else {
      /* Inside an explicit delimiter (`(case x of ... )`) there is no
         enclosing block column to beat; the delimiter shields layout. */
      uint32_t enc = enclosing_block_col(s);
      bool in_delim = s->n_frames > 0 &&
                      !frame_is_block(s->frames[s->n_frames - 1].kind);
      if (!in_delim && enc != 0 && tok_col <= enc) {
        /* Not indented: refuse to open (the parser reports it). */
      } else {
        push_frame(s, s->pending_layout_is_let ? FRAME_BLOCK_LET : FRAME_BLOCK,
                   (uint16_t)tok_col);
        queue_push(s, LAYOUT_OPEN);
        check = false;
      }
    }
  }

  if (tc->kind == KIND_EOF) {
    while (s->n_frames > 0 && frame_is_block(s->frames[s->n_frames - 1].kind)) {
      s->n_frames--;
      queue_push(s, LAYOUT_CLOSE);
    }
    return;
  }

  if (tc->kind == KIND_RPAREN || tc->kind == KIND_RBRACKET ||
      tc->kind == KIND_RBRACE) {
    while (s->n_frames > 0 && frame_is_block(s->frames[s->n_frames - 1].kind)) {
      s->n_frames--;
      queue_push(s, LAYOUT_CLOSE);
    }
    uint8_t want = tc->kind == KIND_RPAREN
                       ? FRAME_PAREN
                       : (tc->kind == KIND_RBRACKET ? FRAME_BRACKET : FRAME_BRACE);
    if (s->n_frames > 0 && s->frames[s->n_frames - 1].kind == want) {
      uint16_t flag = s->frames[s->n_frames - 1].col;
      s->n_frames--;
      if (flag == DELIM_BEFORE_IN) s->supply_in_pending = true;
      if (flag == DELIM_PROVIDER) {
        s->pending_layout = true;
        s->pending_layout_is_let = false;
      }
    }
    while (s->n_handles > 0 && s->handles[s->n_handles - 1] > s->n_frames) {
      s->n_handles--;
    }
    while (s->n_tries > 0 && s->tries[s->n_tries - 1] > s->n_frames) {
      s->n_tries--;
    }
    s->prev_tok_line = tok_line;
    s->prev_tok_valid = true;
    return;
  }

  /* `x.in` and `decl/in` are names. */
  bool is_member = s->prev_symbol == PROJ_DOT || s->prev_symbol == OPTIC_DOT ||
                   s->prev_symbol == QUAL_SLASH;
  if (tc->kind == KIND_WORD && !is_member && strcmp(tc->word, "in") == 0) {
    if (own_in) {
      s->prev_tok_line = tok_line;
      s->prev_tok_valid = true;
      return;
    }
    long let_at = -1;
    for (long i = (long)s->n_frames - 1; i >= 0; i--) {
      if (!frame_is_block(s->frames[i].kind)) break;
      if (s->frames[i].kind == FRAME_BLOCK_LET) {
        let_at = i;
        break;
      }
    }
    if (let_at >= 0) {
      while ((long)s->n_frames > let_at) {
        s->n_frames--;
        queue_push(s, LAYOUT_CLOSE);
      }
    }
    s->prev_tok_line = tok_line;
    s->prev_tok_valid = true;
    return;
  }

  /* `catch` closes the blocks that its `try` opened, wherever it stands. */
  if (tc->kind == KIND_WORD && !is_member && s->n_tries > 0 &&
      strcmp(tc->word, "catch") == 0) {
    uint32_t depth = s->tries[--s->n_tries];
    while (s->n_frames > depth &&
           frame_is_block(s->frames[s->n_frames - 1].kind)) {
      s->n_frames--;
      queue_push(s, LAYOUT_CLOSE);
    }
    check = false;
  }

  if (check && s->prev_tok_valid && tok_line != s->prev_tok_line) {
    close_blocks_above(s, tok_col);
    if (s->n_frames > 0 && frame_is_block(s->frames[s->n_frames - 1].kind) &&
        s->frames[s->n_frames - 1].col == tok_col) {
      queue_push(s, LAYOUT_SEMI);
      s->bang_pending = false;
    }
  }

  if (is_lparen_like || tc->kind == KIND_LBRACKET || tc->kind == KIND_LBRACE) {
    uint8_t kind = tc->kind == KIND_LBRACKET
                       ? FRAME_BRACKET
                       : (tc->kind == KIND_LBRACE ? FRAME_BRACE : FRAME_PAREN);
    /* `with ( ... ) in body`: the `in` belongs to the clause, so it must
       not close an enclosing `let` block. */
    uint16_t flag = DELIM_PLAIN;
    if (kind == FRAME_PAREN && with_group) flag = DELIM_BEFORE_IN;
    if (kind == FRAME_PAREN && s->do_provider_pending) flag = DELIM_PROVIDER;
    s->do_provider_pending = false;
    push_frame(s, kind, flag);
  }

  s->prev_tok_line = tok_line;
  s->prev_tok_valid = true;
}

/* Record what the scan of the next token depends on. */
static void note_token(Scanner *s, const TokenClass *tc, bool tok_line_start,
                       uint32_t tok_col) {
  bool is_word = tc->kind == KIND_WORD;

  if (is_word) {
    const char *w = tc->word;
    bool is_kw = lookup_word(RESERVED_WORDS, w) >= 0 &&
                 !s->word_before_slash && !s->after_qual_slash;
    if (is_kw) {
      s->last_word[0] = 0;
    } else {
      strncpy(s->last_word, w, MAX_WORD - 1);
      s->last_word[MAX_WORD - 1] = 0;
    }

    /* `prim` starts fragment capture once its body begins. */
    if (strcmp(w, "prim") == 0 && is_kw) {
      s->prim_active = true;
      s->prim_col = s->prev_symbol == KW_UNSAFE ? s->prefix_col
                                                : (uint16_t)tok_col;
      s->prim_seen_colon = false;
      s->prim_in_body = false;
    }
  } else {
    s->last_word[0] = 0;
  }

  /* The prim context ends at the next token on or left of its column. */
  if (s->prim_active && tok_line_start && tok_col <= s->prim_col &&
      !(is_word && strcmp(tc->word, "prim") == 0)) {
    s->prim_active = false;
    s->prim_in_body = false;
  }

  if (tc->symbol == ATTR_OPEN) {
    s->attr_state = 1;
    s->in_inner_attr = false;
  } else if (tc->symbol == INNER_ATTR_OPEN) {
    s->attr_state = 1;
    s->in_inner_attr = true;
  } else if (tc->symbol == ATTR_NAME) {
    s->attr_state = 2;
  } else if (tc->symbol == RBRACKET && s->attr_state == 2) {
    s->attr_state = 0;
  } else if (tc->symbol != ATTR_ARGS) {
    s->attr_state = 0;
  }

  s->bang_pending = tc->symbol == BANG;
}

static void expect_block(Scanner *s, bool is_let) {
  s->pending_layout = true;
  s->pending_layout_is_let = is_let;
}

/* The next token after this header's first line opens the body, if it's
   indented farther than `col`. */
static void expect_body(Scanner *s, uint32_t col, bool is_prim) {
  s->header_pending = true;
  s->header_depth = (uint16_t)s->n_frames;
  s->header_is_prim = is_prim;
  s->header_col = (uint16_t)col;
}

/* Set the pending flags for the block that a keyword opens (the end of
   `layout_inner` in seed/src/layout.rs). `symbol` is the terminal that the
   parser accepted, so a field called `module` or a variable called `handler`
   opens nothing. Type headers (`data`, `type`, `extend`) open nothing either:
   their body starts at `=`, `|` or an explicit `{ ... }`. */
static void open_blocks(Scanner *s, int symbol, uint32_t tok_col,
                        uint32_t tok_line, const TokenClass *next,
                        uint32_t next_line) {
  bool next_is_effect = next->kind == KIND_WORD && next->word[0] >= 'A' &&
                        next->word[0] <= 'Z';
  switch (symbol) {
  case KW_MODULE:
    /* `module (n: Nat)` gives the file's parameters, and `export module word`
       names a module. */
    if (s->at_boundary && next->kind != KIND_LPAREN) {
      expect_body(s, tok_col, false);
    }
    break;
  case KW_INSTANCE:
    /* `type instance F a = b` is an equation. In `named instance n: ...` the
       header starts at `named`. */
    if (s->prev_symbol == KW_TYPE) break;
    expect_body(s,
                s->prev_symbol == KW_NAMED || s->prev_symbol == KW_RESOLVE
                    ? s->prefix_col
                    : tok_col,
                false);
    break;
  case KW_RESOLVE:
    if (s->prev_symbol == KW_NAMED) break; /* the header starts at `named` */
    s->prefix_col = (uint16_t)tok_col;
    break;
  case KW_NAMED:
  case KW_UNSAFE:
    s->prefix_col = (uint16_t)tok_col;
    break;
  case KW_SIGNATURE:
  case KW_EFFECT:
  case KW_MACHINE:
    expect_body(s, tok_col, false);
    break;
  case KW_PRIM:
    /* `unsafe prim` starts at `unsafe`. */
    expect_body(s, s->prev_symbol == KW_UNSAFE ? s->prefix_col : tok_col, true);
    break;
  case KW_HANDLER:
    /* The clauses are indented past the enclosing block, not past the
       keyword: `(handler Throw e` sits in the middle of an expression. */
    expect_body(s, enclosing_block_col(s), false);
    break;
  case KW_HANDLE:
    if (s->n_handles < MAX_OPEN) s->handles[s->n_handles++] = s->n_frames;
    break;
  case KW_WITH:
    if (s->n_handles > 0 && s->handles[s->n_handles - 1] == s->n_frames) {
      /* `handle e with L` + clauses, or `handle e with h`. */
      s->n_handles--;
      if (next_is_effect) expect_body(s, enclosing_block_col(s), false);
    } else {
      /* `with (x = e) in body` */
      s->with_paren_pending = true;
    }
    break;
  case KW_TRY:
    if (s->n_tries < MAX_OPEN) s->tries[s->n_tries++] = s->n_frames;
    expect_block(s, false);
    break;
  case KW_OF:
  case KW_CATCH:
  case KW_WHERE:
  case KW_QUOTE_DECLS:
  case KW_QUOTE_TYPE:
  case KW_QUOTE_INSTANCE:
  case KW_QUOTE_VALUE:
    expect_block(s, false);
    break;
  case KW_LET:
  case KW_LETREC:
    expect_block(s, true);
    break;
  case KW_DO:
    if (next->kind == KIND_LPAREN && next_line == tok_line) {
      s->do_provider_pending = true;
    } else {
      expect_block(s, false);
    }
    break;
  default:
    break;
  }
}

/* Does the token after `symbol` start a declaration? */
static bool starts_declaration(const Scanner *s, int symbol, int kind) {
  if (s->q_len > s->q_head) return s->queue[s->q_len - 1] != LAYOUT_CLOSE;
  return symbol == LBRACE || symbol == SEMICOLON || kind == KIND_ATTR_CLOSE;
}

/* Classify the next real token mark-free (comments are trivia; end of
   input is KIND_EOF). All input consumed here is discarded past the
   enclosing token's mark. */
static void classify_next(Scanner *s, TSLexer *lexer, TokenClass *out,
                          uint32_t *tok_col, uint32_t *tok_line) {
  Scanner tmp = *s;
  tmp.r_pos = 0;
  tmp.cur_line = s->marks.line;
  tmp.cur_col = s->marks.col;
  tmp.prev_char = s->marks.prev_char;
  tmp.saw_newline = s->marks.saw_newline;
  tmp.spaced = s->marks.spaced;
  tmp.line_leading = s->marks.leading;
  for (;;) {
    /* `skip = false`: the lookahead drives the real lexer, and a skipped
       advance would move the current token's start position. */
    while (peekc(&tmp, lexer) == ' ' || peekc(&tmp, lexer) == '\t' ||
           peekc(&tmp, lexer) == '\n' || peekc(&tmp, lexer) == '\r') {
      take(&tmp, lexer, false);
    }
    *tok_col = tmp.cur_col;
    *tok_line = tmp.cur_line;
    if (at_eof(&tmp, lexer)) {
      out->kind = KIND_EOF;
      out->symbol = -1;
      out->word[0] = 0;
      return;
    }
    if (!scan_token(&tmp, lexer, out)) {
      out->kind = KIND_OTHER;
      out->symbol = -1;
      out->word[0] = 0;
      return;
    }
    if (out->kind == KIND_COMMENT) continue;
    return;
  }
}

/* ----------------------------------------------------------------- scan */

bool tree_sitter_cinch_external_scanner_scan(void *payload, TSLexer *lexer,
                                             const bool *valid_symbols) {
  Scanner *s = (Scanner *)payload;
  Scanner snapshot = *s;

  /* The replay buffer survives from the previous call: it holds the
     characters that call's lookahead consumed past its final mark. */
  /* Queued virtual tokens come first (zero width at this position). */
  if (s->q_len > s->q_head) {
    uint8_t sym = s->queue[s->q_head++];
    if (s->q_head == s->q_len) {
      s->q_head = 0;
      s->q_len = 0;
    }
    s->bang_pending = false;
    s->marks.on = true;
    mark(s, lexer);
    lexer->result_symbol = sym;
    return true;
  }

  /* Whitespace (comments scan as trivia tokens below). */
  while (peekc(s, lexer) == ' ' || peekc(s, lexer) == '\t' ||
         peekc(s, lexer) == '\n' || peekc(s, lexer) == '\r') {
    take(s, lexer, true);
  }

  /* The root declaration block: an explicit `{` (SPJ root) supplies it,
     otherwise an implicit block opens zero-width at the first declaration's
     column. Inner attributes are ordinary block items. */
  if (!s->root_open) {
    s->at_boundary = true;
    s->prev_symbol = -1;
    /* A `{` can start a `{-` comment as well; what follows that decides. */
    s->root_open = peekc(s, lexer) != '{';
    if (s->root_open && valid_symbols[LAYOUT_OPEN]) {
      push_frame(s, FRAME_BLOCK, (uint16_t)s->cur_col);
      s->bang_pending = false;
      s->marks.on = true;
      mark(s, lexer);
      lexer->result_symbol = LAYOUT_OPEN;
      return true;
    }
  }

  if (at_eof(s, lexer)) {
    if (!s->machine_done) {
      TokenClass eof_tc;
      memset(&eof_tc, 0, sizeof(eof_tc));
      eof_tc.kind = KIND_EOF;
      s->marks.on = false;
      layout_machine(s, &eof_tc, s->cur_col, s->cur_line);
      s->marks.on = true;
      s->machine_done = true;
    }
    if (s->q_len > s->q_head) {
      uint8_t sym = s->queue[s->q_head++];
      if (s->q_head == s->q_len) {
        s->q_head = 0;
        s->q_len = 0;
      }
      mark(s, lexer);
      lexer->result_symbol = sym;
      return true;
    }
    return false;
  }

  uint32_t tok_col = s->cur_col;
  uint32_t tok_line = s->cur_line;
  bool tok_line_start = s->line_leading;

  /* The tightness of a token depends on the character before it; that
     record must survive the mark-free lookahead, which moves the lexer
     cursor far ahead. */
  char pre_prev_char = s->prev_char;
  bool pre_saw_newline = s->saw_newline;
  bool pre_spaced = s->spaced;

  s->marks.on = true;
  TokenClass tc;
  if (!scan_token(s, lexer, &tc)) {
    *s = snapshot;
    return false;
  }
  s->prev_char = pre_prev_char;
  s->saw_newline = pre_saw_newline;
  s->spaced = pre_spaced;

  if (tc.kind == KIND_COMMENT) {
    /* Comments are trivia: no layout machine, no note. */
    s->prev_char = s->marks.prev_char;
    s->saw_newline = s->marks.saw_newline;
    s->spaced = s->marks.spaced;
    s->cur_line = s->marks.line;
    s->cur_col = s->marks.col;
    s->line_leading = s->marks.leading;
    lexer->result_symbol = COMMENT;
    return true;
  }

  s->root_open = true;
  if (!s->machine_done) {
    /* Input start: the machine for this token could not run in an earlier
       lookahead. It queues no virtual tokens here. The root block opened
       before any leading comments, and this token gives its column. */
    if (s->n_frames == 1 && s->frames[0].kind == FRAME_BLOCK) {
      s->frames[0].col = (uint16_t)tok_col;
    }
    layout_machine(s, &tc, tok_col, tok_line);
  }
  note_token(s, &tc, tok_line_start, tok_col);
  s->machine_done = false;

  /* Classify the next real token mark-free; its class feeds both the
     contextual word decisions and its layout machine, whose virtual tokens
     are then queued before it is scanned. */
  TokenClass next_tc;
  uint32_t next_col = 0, next_line = 0;
  s->marks.on = false;
  classify_next(s, lexer, &next_tc, &next_col, &next_line);

  bool followed_by_qual_slash =
      tc.kind == KIND_WORD && s->word_before_slash;

  int symbol = tc.symbol;
  if (tc.kind == KIND_WORD) {
    symbol = word_symbol(valid_symbols, tc.word,
                         next_tc.kind == KIND_EOF ? NULL : &next_tc,
                         s->after_qual_slash, followed_by_qual_slash,
                         next_line == tok_line);
  } else if (next_tc.kind == KIND_LPAREN) {
    /* `%1 (A -> B)` is a type of its own. In `A %1 -> B` the multiplicity
       belongs to the arrow. */
    if (symbol == MULT_ONE && valid_symbols[CLOSURE_ONE]) symbol = CLOSURE_ONE;
    if (symbol == MULT_AFF && valid_symbols[CLOSURE_AFF]) symbol = CLOSURE_AFF;
  }

  open_blocks(s, symbol, tok_col, tok_line, &next_tc, next_line);
  s->prev_symbol = (int16_t)symbol;
  layout_machine(s, &next_tc, next_col, next_line);
  s->at_boundary = starts_declaration(s, symbol, tc.kind);
  s->machine_done = true;
  s->marks.on = true;

  /* Commit position tracking up to the final mark. */
  s->prev_char = s->marks.prev_char;
  s->saw_newline = s->marks.saw_newline;
  s->spaced = s->marks.spaced;
  s->cur_line = s->marks.line;
  s->cur_col = s->marks.col;
  s->line_leading = s->marks.leading;

  s->after_qual_slash = symbol == QUAL_SLASH;

  lexer->result_symbol = symbol;
  return true;
}

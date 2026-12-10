#!/usr/bin/env python3
"""Offline pure-Cinch PostgreSQL 19 parser table & keyword generator.

Reads vendored BSD-licensed PostgreSQL 19 `gram.y` and `kwlist.h`, runs
GNU Bison 3.8 (`--xml` + `-o`) on a C-action-stripped projection of `gram.y`
(verifying `%expect 0`: zero shift/reduce and zero reduce/reduce conflicts),
extracts Bison's O(1) Tarjan-Yao row-displacement LALR(1) tables (`yypact`,
`yydefact`, `yypgoto`, `yydefgoto`, `yytable`, `yycheck`, `yyr1`, `yyr2`),
and emits four compact, zero-FFI Draft-0.3 Cinch modules (<1,000 LOC each):

  - `src/postgres/parser/keywords.cinch`
  - `src/postgres/parser/tables/yytable.cinch`
  - `src/postgres/parser/tables/yycheck.cinch`
  - `src/postgres/parser/tables.cinch`
"""

from __future__ import annotations

import base64
import glob
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from pathlib import Path


def find_bison3() -> str:
    env_b = os.environ.get("BISON")
    if env_b and os.path.isfile(env_b):
        return env_b
    for cand in sorted(glob.glob("/nix/store/*bison-3*/bin/bison"), reverse=True):
        if os.access(cand, os.X_OK):
            return cand
    which_b = shutil.which("bison")
    if which_b:
        return which_b
    raise RuntimeError("GNU Bison 3.x not found")


def strip_gram_y(src: str) -> str:
    """Strip C blocks, %union, %parse-param, %lex-param, and %type <tag> from PG19 gram.y."""
    lines = src.splitlines(keepends=True)
    sec_marks: list[int] = []
    in_block_comment = False
    brace_depth = 0
    for idx, line in enumerate(lines):
        i = 0
        n = len(line)
        if not in_block_comment and brace_depth == 0 and line.startswith("%%"):
            sec_marks.append(idx)
            if len(sec_marks) == 2:
                break
            continue
        while i < n:
            if in_block_comment:
                if line[i : i + 2] == "*/":
                    in_block_comment = False
                    i += 2
                else:
                    i += 1
            else:
                ch = line[i]
                if line[i : i + 2] == "/*":
                    in_block_comment = True
                    i += 2
                elif line[i : i + 2] == "//":
                    break
                elif ch in ("'", '"'):
                    q = ch
                    i += 1
                    while i < n:
                        if line[i] == "\\":
                            i += 2
                        elif line[i] == q:
                            i += 1
                            break
                        else:
                            i += 1
                elif line[i : i + 2] == "%{":
                    brace_depth += 1
                    i += 2
                elif line[i : i + 2] == "%}" and brace_depth > 0:
                    brace_depth -= 1
                    i += 2
                elif ch == "{":
                    brace_depth += 1
                    i += 1
                elif ch == "}" and brace_depth > 0:
                    brace_depth -= 1
                    i += 1
                else:
                    i += 1

    assert len(sec_marks) == 2, f"expected 2 %% markers in gram.y, got {sec_marks}"
    header_raw = "".join(lines[: sec_marks[0]])
    rules_raw = "".join(lines[sec_marks[0] + 1 : sec_marks[1]])

    header_no_c = re.sub(r"%\{.*?%\}", "", header_raw, flags=re.S)

    def strip_directive_block(text: str, directive: str) -> str:
        out: list[str] = []
        pos = 0
        pat = re.compile(rf"%{directive}\b")
        while True:
            m = pat.search(text, pos)
            if not m:
                out.append(text[pos:])
                break
            out.append(text[pos : m.start()])
            k = text.find("{", m.end())
            assert k != -1
            depth = 1
            k += 1
            while k < len(text) and depth > 0:
                if text[k] == "{":
                    depth += 1
                elif text[k] == "}":
                    depth -= 1
                k += 1
            pos = k
        return "".join(out)

    for d in ("union", "parse-param", "lex-param"):
        header_no_c = strip_directive_block(header_no_c, d)

    header_no_c = re.sub(r"/\*.*?\*/", "", header_no_c, flags=re.S)
    kept_header: list[str] = []
    skip_type_decl = False
    for line in header_no_c.splitlines():
        s = line.strip()
        if not s:
            skip_type_decl = False
            continue
        if s.startswith("%type"):
            skip_type_decl = True
            continue
        if skip_type_decl:
            if s.startswith("%"):
                skip_type_decl = False
            else:
                continue
        if s.startswith(("%pure-parser", "%name-prefix", "%locations", "%define")):
            continue
        line_clean = re.sub(r"(%token)\s*<[^>]+>", r"\1", line)
        kept_header.append(line_clean)

    out_rules: list[str] = []
    i = 0
    n = len(rules_raw)
    while i < n:
        if rules_raw[i : i + 2] == "/*":
            end = rules_raw.find("*/", i + 2)
            i = n if end == -1 else end + 2
        elif rules_raw[i : i + 2] == "//":
            end = rules_raw.find("\n", i + 2)
            i = n if end == -1 else end
        elif rules_raw[i] in ("'", '"'):
            q = rules_raw[i]
            start = i
            i += 1
            while i < n:
                if rules_raw[i] == "\\":
                    i += 2
                elif rules_raw[i] == q:
                    i += 1
                    break
                else:
                    i += 1
            out_rules.append(rules_raw[start:i])
        elif rules_raw[i] == "{":
            depth = 1
            i += 1
            in_c_comment = False
            in_line_comment = False
            c_quote: str | None = None
            while i < n and depth > 0:
                if in_c_comment:
                    if rules_raw[i : i + 2] == "*/":
                        in_c_comment = False
                        i += 2
                    else:
                        i += 1
                elif in_line_comment:
                    if rules_raw[i] == "\n":
                        in_line_comment = False
                    i += 1
                elif c_quote is not None:
                    if rules_raw[i] == "\\":
                        i += 2
                    elif rules_raw[i] == c_quote:
                        c_quote = None
                        i += 1
                    else:
                        i += 1
                else:
                    if rules_raw[i : i + 2] == "/*":
                        in_c_comment = True
                        i += 2
                    elif rules_raw[i : i + 2] == "//":
                        in_line_comment = True
                        i += 2
                    elif rules_raw[i] in ("'", '"'):
                        c_quote = rules_raw[i]
                        i += 1
                    elif rules_raw[i] == "{":
                        depth += 1
                        i += 1
                    elif rules_raw[i] == "}":
                        depth -= 1
                        i += 1
                    else:
                        i += 1
            out_rules.append(" ")
        else:
            out_rules.append(rules_raw[i])
            i += 1

    return "\n".join(kept_header) + "\n\n%%\n\n" + "".join(out_rules) + "\n%%\n"


def parse_kwlist(kwlist_path: Path) -> list[tuple[str, str, str, bool]]:
    pat = re.compile(
        r'PG_KEYWORD\(\s*"([^"]+)"\s*,\s*([A-Za-z0-9_]+)\s*,\s*([A-Z_]+)\s*,\s*([A-Z_]+)\s*\)'
    )
    kws: list[tuple[str, str, str, bool]] = []
    for line in kwlist_path.read_text().splitlines():
        m = pat.search(line)
        if m:
            word, tok_name, cat, label_kind = m.groups()
            kws.append((word, tok_name, cat, label_kind == "BARE_LABEL"))
    assert kws == sorted(kws, key=lambda x: x[0]), "kwlist.h must be sorted in ASCII order"
    return kws


def parse_c_int_array(c_src: str, array_name: str) -> list[int]:
    m = re.search(
        rf"\b{re.escape(array_name)}\s*\[\s*\]\s*=\s*\{{(.*?)\}};",
        c_src,
        flags=re.S,
    )
    assert m is not None, f"C array {array_name}[] not found in Bison output"
    body = re.sub(r"/\*.*?\*/", " ", m.group(1), flags=re.S)
    return [int(tok) for tok in re.findall(r"-?\d+", body)]


def parse_c_define_int(c_src: str, macro_name: str) -> int:
    m = re.search(rf"#define\s+{re.escape(macro_name)}\s+\(?(-?\d+)\)?", c_src)
    assert m is not None, f"#define {macro_name} not found in Bison output"
    return int(m.group(1))


def chunk_b64_expr(
    data: bytes, var_prefix: str, line_width: int = 560, group_size: int = 24
) -> tuple[list[str], str]:
    b64 = base64.b64encode(data).decode("ascii")
    chunks = [b64[i : i + line_width] for i in range(0, len(b64), line_width)] or [""]
    defs: list[str] = []
    part_names: list[str] = []
    for g_idx in range(0, len(chunks), group_size):
        grp = chunks[g_idx : g_idx + group_size]
        pname = f"{var_prefix}-b64-p{g_idx // group_size}"
        part_names.append(pname)
        joined = "\n    <> ".join(f'"{c}"' for c in grp)
        defs.append(
            f"-- | Base64 table segment `{pname}`.\n"
            f"{pname}: String\n"
            f"{pname} =\n  {joined}\n"
        )
    if len(part_names) == 1:
        total_expr = f"decode-b64 {part_names[0]}"
    else:
        cat = " <> ".join(part_names)
        total_expr = f"decode-b64 ({cat})"
    return defs, total_expr


def main() -> None:
    pkg_dir = Path(__file__).resolve().parents[1]
    vendor_dir = pkg_dir / "vendor" / "pg19"
    out_dir = pkg_dir / "src" / "postgres" / "parser"
    shards_dir = out_dir / "tables"
    shards_dir.mkdir(parents=True, exist_ok=True)

    bison = find_bison3()
    stripped = strip_gram_y((vendor_dir / "gram.y").read_text())
    kws = parse_kwlist(vendor_dir / "kwlist.h")

    with tempfile.TemporaryDirectory(prefix="cinch_pg19_bison_") as tmp:
        tmp_path = Path(tmp)
        gram_file = tmp_path / "pg19.y"
        xml_file = tmp_path / "pg19.xml"
        out_c = tmp_path / "pg19.tab.c"
        gram_file.write_text(stripped)
        proc = subprocess.run(
            [bison, f"--xml={xml_file}", "-o", str(out_c), str(gram_file)],
            capture_output=True,
            text=True,
        )
        if proc.returncode != 0:
            sys.stderr.write(proc.stderr)
            raise SystemExit(proc.returncode)
        if proc.stderr.strip():
            print("bison stderr:", proc.stderr.strip())

        tree = ET.parse(xml_file)
        root = tree.getroot()
        c_src = out_c.read_text()

    # Extract terminals & nonterminals
    term_by_name: dict[str, int] = {}
    term_by_char: dict[int, int] = {}
    max_term_num = 0
    for t in root.findall("./grammar/terminals/terminal"):
        snum = int(t.attrib["symbol-number"])
        name = t.attrib["name"]
        max_term_num = max(max_term_num, snum)
        term_by_name[name] = snum
        if len(name) == 3 and name.startswith("'") and name.endswith("'"):
            term_by_char[ord(name[1])] = snum
        elif name.startswith("'") and name.endswith("'"):
            val = eval(name)
            if isinstance(val, str) and len(val) == 1:
                term_by_char[ord(val)] = snum

    num_terms = max_term_num + 1

    nt_names_by_idx: dict[int, str] = {}
    max_nt_idx = 0
    for nt in root.findall("./grammar/nonterminals/nonterminal"):
        snum = int(nt.attrib["symbol-number"])
        nt_idx = snum - num_terms
        assert nt_idx >= 0
        max_nt_idx = max(max_nt_idx, nt_idx)
        nt_names_by_idx[nt_idx] = nt.attrib["name"]
    num_nts = max_nt_idx + 1

    # Extract Bison Tarjan-Yao displacement arrays from pg19.tab.c
    yyfinal = parse_c_define_int(c_src, "YYFINAL")
    yylast = parse_c_define_int(c_src, "YYLAST")
    yyntokens = parse_c_define_int(c_src, "YYNTOKENS")
    yynnts = parse_c_define_int(c_src, "YYNNTS")
    yynrules = parse_c_define_int(c_src, "YYNRULES")
    yynstates = parse_c_define_int(c_src, "YYNSTATES")
    yypact_ninf = parse_c_define_int(c_src, "YYPACT_NINF")
    yytable_ninf = parse_c_define_int(c_src, "YYTABLE_NINF")

    assert yyntokens == num_terms
    assert yynnts == num_nts

    yypact = parse_c_int_array(c_src, "yypact")
    yydefact = parse_c_int_array(c_src, "yydefact")
    yypgoto = parse_c_int_array(c_src, "yypgoto")
    yydefgoto = parse_c_int_array(c_src, "yydefgoto")
    yytable = parse_c_int_array(c_src, "yytable")
    yycheck = parse_c_int_array(c_src, "yycheck")
    yyr1 = parse_c_int_array(c_src, "yyr1")
    yyr2 = parse_c_int_array(c_src, "yyr2")

    assert len(yypact) == yynstates
    assert len(yydefact) == yynstates
    assert len(yypgoto) == yynnts
    assert len(yydefgoto) == yynnts
    assert len(yytable) == yylast + 1
    assert len(yycheck) == yylast + 1
    assert len(yyr1) == yynrules + 1
    assert len(yyr2) == yynrules + 1

    # Self-test the exact O(1) displacement machine in Python on `SELECT 1 + $1;`!
    test_tokens = [
        term_by_name["SELECT"],
        term_by_name["ICONST"],
        term_by_char[ord("+")],
        term_by_name["PARAM"],
        term_by_char[ord(";")],
        term_by_name["$end"],
    ]
    st_stack = [0]
    ti = 0
    steps = 0
    accepted = False
    while steps < 500:
        steps += 1
        yystate = st_stack[-1]
        if yystate == yyfinal:
            accepted = True
            break
        yyn = yypact[yystate]
        if yyn == yypact_ninf:
            rule = yydefact[yystate]
            assert rule != 0, f"default error in state {yystate}"
            do_reduce = rule
        else:
            yytoken = test_tokens[ti]
            idx = yyn + yytoken
            if 0 <= idx <= yylast and yycheck[idx] == yytoken:
                t = yytable[idx]
                assert t != yytable_ninf and t != 0, f"table error in state {yystate}"
                if t > 0:
                    st_stack.append(t)
                    ti += 1
                    continue
                do_reduce = -t
            else:
                rule = yydefact[yystate]
                assert rule != 0, f"fallback error in state {yystate} on token {yytoken}"
                do_reduce = rule
        rlen = yyr2[do_reduce]
        if rlen > 0:
            del st_stack[-rlen:]
        yylhs = yyr1[do_reduce] - yyntokens
        yyi = yypgoto[yylhs] + st_stack[-1]
        next_st = (
            yytable[yyi]
            if (0 <= yyi <= yylast and yycheck[yyi] == st_stack[-1])
            else yydefgoto[yylhs]
        )
        st_stack.append(next_st)
    assert accepted, "Python self-test of Tarjan-Yao tables on `SELECT 1 + $1;` failed!"

    # Pack binary buffers (little-endian):
    # yypact, yypgoto: i32 (<i)
    # yydefact, yydefgoto, yyr1: u16 (<H)
    # yyr2: u8 (<B)
    # yytable, yycheck: i16 (<h)
    yypact_bin = b"".join(struct.pack("<i", v) for v in yypact)
    yydefact_bin = b"".join(struct.pack("<H", v) for v in yydefact)
    yypgoto_bin = b"".join(struct.pack("<i", v) for v in yypgoto)
    yydefgoto_bin = b"".join(struct.pack("<H", v) for v in yydefgoto)
    yytable_bin = b"".join(struct.pack("<h", v) for v in yytable)
    yycheck_bin = b"".join(struct.pack("<h", v) for v in yycheck)
    yyr1_bin = b"".join(struct.pack("<H", v) for v in yyr1)
    yyr2_bin = bytes(yyr2)

    ascii_sym_bin = b"".join(struct.pack("<H", term_by_char.get(ch, 0)) for ch in range(128))

    nt_str_blob = bytearray()
    nt_str_offs: list[int] = [0]
    for nt_idx in range(num_nts):
        nm_bytes = nt_names_by_idx.get(nt_idx, f"nt_{nt_idx}").encode("utf-8")
        nt_str_blob.extend(nm_bytes)
        nt_str_offs.append(len(nt_str_blob))
    nt_str_off_bin = b"".join(struct.pack("<I", v) for v in nt_str_offs)

    cat_map = {
        "UNRESERVED_KEYWORD": 0,
        "COL_NAME_KEYWORD": 1,
        "TYPE_FUNC_NAME_KEYWORD": 2,
        "RESERVED_KEYWORD": 3,
    }
    kw_blob = bytearray()
    kw_meta = bytearray()
    for word, tok_name, cat, is_bare in kws:
        wbytes = word.encode("ascii")
        woff = len(kw_blob)
        kw_blob.extend(wbytes)
        sym_id = term_by_name[tok_name]
        flags = cat_map[cat] | (0x10 if is_bare else 0)
        kw_meta.extend(struct.pack("<HBBH", woff, len(wbytes), flags, sym_id))

    print(
        f"PG19 O(1) displacement tables verified (self-test `SELECT 1 + $1;` accepted in {steps} steps): "
        f"YYNSTATES={yynstates}, YYNRULES={yynrules}, YYLAST={yylast}, "
        f"yytable={len(yytable_bin)} B, yycheck={len(yycheck_bin)} B, keywords={len(kws)}."
    )

    # 1. Emit `src/postgres/parser/keywords.cinch`
    special_tokens = [
        ("sym-eof", term_by_name["$end"]),
        ("sym-ident", term_by_name["IDENT"]),
        ("sym-uident", term_by_name["UIDENT"]),
        ("sym-fconst", term_by_name["FCONST"]),
        ("sym-sconst", term_by_name["SCONST"]),
        ("sym-usconst", term_by_name["USCONST"]),
        ("sym-bconst", term_by_name["BCONST"]),
        ("sym-xconst", term_by_name["XCONST"]),
        ("sym-op", term_by_name["Op"]),
        ("sym-iconst", term_by_name["ICONST"]),
        ("sym-param", term_by_name["PARAM"]),
        ("sym-typecast", term_by_name["TYPECAST"]),
        ("sym-dot-dot", term_by_name["DOT_DOT"]),
        ("sym-colon-equals", term_by_name["COLON_EQUALS"]),
        ("sym-equals-greater", term_by_name["EQUALS_GREATER"]),
        ("sym-less-equals", term_by_name["LESS_EQUALS"]),
        ("sym-greater-equals", term_by_name["GREATER_EQUALS"]),
        ("sym-not-equals", term_by_name["NOT_EQUALS"]),
        ("sym-format", term_by_name["FORMAT"]),
        ("sym-format-la", term_by_name["FORMAT_LA"]),
        ("sym-json", term_by_name["JSON"]),
        ("sym-not", term_by_name["NOT"]),
        ("sym-not-la", term_by_name["NOT_LA"]),
        ("sym-between", term_by_name["BETWEEN"]),
        ("sym-in-p", term_by_name["IN_P"]),
        ("sym-like", term_by_name["LIKE"]),
        ("sym-ilike", term_by_name["ILIKE"]),
        ("sym-similar", term_by_name["SIMILAR"]),
        ("sym-nulls-p", term_by_name["NULLS_P"]),
        ("sym-nulls-la", term_by_name["NULLS_LA"]),
        ("sym-first-p", term_by_name["FIRST_P"]),
        ("sym-last-p", term_by_name["LAST_P"]),
        ("sym-with", term_by_name["WITH"]),
        ("sym-with-la", term_by_name["WITH_LA"]),
        ("sym-without", term_by_name["WITHOUT"]),
        ("sym-without-la", term_by_name["WITHOUT_LA"]),
        ("sym-time", term_by_name["TIME"]),
        ("sym-ordinality", term_by_name["ORDINALITY"]),
        ("sym-uescape", term_by_name["UESCAPE"]),
        ("sym-mode-type-name", term_by_name["MODE_TYPE_NAME"]),
        ("sym-mode-plpgsql-expr", term_by_name["MODE_PLPGSQL_EXPR"]),
    ]

    kw_blob_defs, kw_blob_expr = chunk_b64_expr(bytes(kw_blob), "kw-words")
    kw_meta_defs, kw_meta_expr = chunk_b64_expr(bytes(kw_meta), "kw-meta")
    ascii_defs, ascii_expr = chunk_b64_expr(ascii_sym_bin, "ascii-sym")

    kw_exports = ", ".join(name for name, _ in special_tokens)
    kw_consts = "\n\n".join(
        f"-- | Bison symbol ID for `{name}`.\n{name}: U16\n{name} = {val}"
        for name, val in special_tokens
    )

    keywords_cinch = f"""-- | Official PostgreSQL 19 keyword registry, terminal symbol IDs, and O(log N)
-- binary-search keyword classifier generated from PostgreSQL 19 `kwlist.h` and `gram.y`.

import algebra/semigroup ((<>))
import data/bool
import data/bytes
import data/machine
import data/nat
import data/option
import data/ordering
import data/string
import relation/eq (Eq, (==), (/=))
import relation/ord ((<), (<=), (>), (>=))

export KeywordCategory, UnreservedKeyword, ColNameKeyword, TypeFuncNameKeyword, ReservedKeyword
export KeywordInfo, PgKeywordTable, build-keyword-table, lookup-keyword, ascii-char-sym
export decode-b64
export kw-count
export {kw_exports}

-- | Number of keywords in PostgreSQL 19 `kwlist.h`.
kw-count: I64
kw-count = {len(kws)}

{kw_consts}

-- | PostgreSQL 19 lexical keyword category (`src/include/parser/kwlist.h`).
data KeywordCategory
  -- | Unreserved keyword usable as any identifier.
  | UnreservedKeyword
  -- | Usable as column or type name, not function name.
  | ColNameKeyword
  -- | Usable as function or type name, not column name.
  | TypeFuncNameKeyword
  -- | Reserved keyword not usable as a bare identifier.
  | ReservedKeyword

-- | Structural equality for `KeywordCategory`.
instance Eq KeywordCategory
  (==) a b = case (a, b) of
    (UnreservedKeyword, UnreservedKeyword) -> True
    (ColNameKeyword, ColNameKeyword) -> True
    (TypeFuncNameKeyword, TypeFuncNameKeyword) -> True
    (ReservedKeyword, ReservedKeyword) -> True
    _ -> False
  (/=) a b = not (a == b)

-- | Resolved PostgreSQL 19 keyword metadata.
data KeywordInfo = {{
  sym: U16,
  category: KeywordCategory,
  is-bare-label: Bool,
}}

-- | Decoded read-only binary tables for O(log N) keyword and ASCII punctuation lookup.
data PgKeywordTable = {{
  words: Bytes,
  meta: Bytes,
  ascii-syms: Bytes,
}}

-- | Map an ASCII base64 character byte to its 6-bit value (`0..63`), or `255` for padding/non-b64.
b64-sextet: U8 -> U8
b64-sextet c =
  if c >= 65 && c <= 90 then wrapping-sub-u8 c 65
  else if c >= 97 && c <= 122 then wrapping-add-u8 (wrapping-sub-u8 c 97) 26
  else if c >= 48 && c <= 57 then wrapping-add-u8 (wrapping-sub-u8 c 48) 52
  else if c == 43 then 62
  else if c == 47 then 63
  else 255

-- | Decode base64 `src` quads into `dst`.
#[diverges]
b64-decode-loop: Bytes -> I64 -> Bytes -> I64 -> Unit
b64-decode-loop src si dst di =
  let slen = bytes-len-i64 src in
  if wrapping-add-i64 si 3 >= slen then ()
  else
    let
      i0 = si
      i1 = wrapping-add-i64 si 1
      i2 = wrapping-add-i64 si 2
      i3 = wrapping-add-i64 si 3
    in if 0 <= i0 && i0 < slen && 0 <= i1 && i1 < slen && 0 <= i2 && i2 < slen && 0 <= i3 && i3 < slen then
      let
        v0 = u8-to-u32 (b64-sextet (bytes-get-u8-at src i0))
        v1 = u8-to-u32 (b64-sextet (bytes-get-u8-at src i1))
        c2 = bytes-get-u8-at src i2
        c3 = bytes-get-u8-at src i3
        v2 = if c2 == 61 then 0 else u8-to-u32 (b64-sextet c2)
        v3 = if c3 == 61 then 0 else u8-to-u32 (b64-sextet c3)
        triple = bit-or-u32
          (bit-or-u32 (wrapping-shl-u32 v0 18) (wrapping-shl-u32 v1 12))
          (bit-or-u32 (wrapping-shl-u32 v2 6) v3)
        b0 = wrapping-u32-to-u8 (wrapping-shr-u32 triple 16)
        b1 = wrapping-u32-to-u8 (wrapping-shr-u32 triple 8)
        b2 = wrapping-u32-to-u8 triple
        dlen = bytes-len-i64 dst
        _ = if 0 <= di && di < dlen then bytes-set-u8-at dst di b0 else ()
        di1 = wrapping-add-i64 di 1
        _ = if c2 /= 61 && 0 <= di1 && di1 < dlen then bytes-set-u8-at dst di1 b1 else ()
        di2 = wrapping-add-i64 di 2
        _ = if c3 /= 61 && 0 <= di2 && di2 < dlen then bytes-set-u8-at dst di2 b2 else ()
      in b64-decode-loop src (wrapping-add-i64 si 4) dst (wrapping-add-i64 di 3)
    else ()

-- | Decode a standard base64-encoded ASCII string into a compact `Bytes` buffer.
decode-b64: String -> Bytes
decode-b64 s =
  let
    src = string-to-bytes s
    slen = bytes-len-i64 src
  in if slen < 4 then bytes-new 0
  else
    let
      quads = wrapping-shr-i64 slen 2
      i1 = wrapping-sub-i64 slen 1
      i2 = wrapping-sub-i64 slen 2
      pad1 = if 0 <= i1 && i1 < slen && bytes-get-u8-at src i1 == 61 then 1 else 0
      pad2 = if 0 <= i2 && i2 < slen && bytes-get-u8-at src i2 == 61 then 1 else 0
      out-len = wrapping-sub-i64 (wrapping-mul-i64 quads 3) (wrapping-add-i64 pad1 pad2)
      out-nat = if 0 <= out-len then nat-from-i64 out-len else 0
      dst = bytes-new out-nat
      _ = b64-decode-loop src 0 dst 0
    in dst

{"".join(kw_blob_defs)}
{"".join(kw_meta_defs)}
{"".join(ascii_defs)}

-- | Decode and construct the immutable PostgreSQL 19 keyword & ASCII symbol table.
build-keyword-table: Unit -> PgKeywordTable
build-keyword-table _ = PgKeywordTable {{
  words = {kw_blob_expr},
  meta = {kw_meta_expr},
  ascii-syms = {ascii_expr},
}}

-- | Read a little-endian `U16` at byte offset `off` in `b`.
read-u16-le: Bytes -> I64 -> U16
read-u16-le b off =
  let
    n = bytes-len-i64 b
    off1 = wrapping-add-i64 off 1
  in if 0 <= off && off < n && 0 <= off1 && off1 < n then
    let
      lo = u8-to-u16 (bytes-get-u8-at b off)
      hi = u8-to-u16 (bytes-get-u8-at b off1)
    in bit-or-u16 lo (wrapping-shl-u16 hi 8)
  else 0

-- | Look up the Bison terminal symbol ID for a single ASCII punctuation character (`0` if none).
ascii-char-sym: PgKeywordTable -> U8 -> U16
ascii-char-sym tbl ch =
  if ch >= 128 then 0
  else read-u16-le tbl.ascii-syms (wrapping-mul-i64 (u8-to-i64 ch) 2)

-- | Lexicographically compare lowercase `ident` against `words[woff .. woff + wlen)`.
#[diverges]
cmp-kw-slice: Bytes -> Bytes -> I64 -> I64 -> I64 -> Ordering
cmp-kw-slice ident words woff wlen idx =
  let ilen = bytes-len-i64 ident in
  if idx >= ilen && idx >= wlen then EQ
  else if idx >= ilen then LT
  else if idx >= wlen then GT
  else
    let
      wi = wrapping-add-i64 woff idx
      wmax = bytes-len-i64 words
    in if 0 <= idx && idx < ilen && 0 <= wi && wi < wmax then
      let
        a = bytes-get-u8-at ident idx
        b = bytes-get-u8-at words wi
      in if a < b then LT
      else if a > b then GT
      else cmp-kw-slice ident words woff wlen (wrapping-add-i64 idx 1)
    else EQ

-- | Decode `KeywordCategory` from packed flags byte.
decode-kw-cat: U8 -> KeywordCategory
decode-kw-cat flags =
  let low = bit-and-u8 flags 3 in
  if low == 0 then UnreservedKeyword
  else if low == 1 then ColNameKeyword
  else if low == 2 then TypeFuncNameKeyword
  else ReservedKeyword

-- | Binary-search `[lo .. hi)` in `PgKeywordTable`.
#[diverges]
kw-bsearch: PgKeywordTable -> Bytes -> I64 -> I64 -> Option KeywordInfo
kw-bsearch tbl ident lo hi =
  if lo >= hi then None
  else
    let
      mid = wrapping-add-i64 lo (wrapping-shr-i64 (wrapping-sub-i64 hi lo) 1)
      moff = wrapping-mul-i64 mid 6
      mbytes = tbl.meta
      mlen = bytes-len-i64 mbytes
      off2 = wrapping-add-i64 moff 2
      off3 = wrapping-add-i64 moff 3
      off4 = wrapping-add-i64 moff 4
    in if 0 <= off2 && off2 < mlen && 0 <= off3 && off3 < mlen then
      let
        woff = u16-to-i64 (read-u16-le mbytes moff)
        wlen = u8-to-i64 (bytes-get-u8-at mbytes off2)
        flags = bytes-get-u8-at mbytes off3
        sym = read-u16-le mbytes off4
      in case cmp-kw-slice ident tbl.words woff wlen 0 of
        EQ -> Some (KeywordInfo {{
          sym = sym,
          category = decode-kw-cat flags,
          is-bare-label = bit-and-u8 flags 16 /= 0,
        }})
        LT -> kw-bsearch tbl ident lo mid
        GT -> kw-bsearch tbl ident (wrapping-add-i64 mid 1) hi
    else None

-- | Look up an already-lowercased identifier in PostgreSQL 19's keyword table (`O(log N)`).
lookup-keyword: PgKeywordTable -> String -> Option KeywordInfo
lookup-keyword tbl lower-ident =
  let b = string-to-bytes lower-ident in
  if bytes-len-i64 b > 63 then None
  else kw-bsearch tbl b 0 kw-count
"""
    (out_dir / "keywords.cinch").write_text(keywords_cinch)

    # 2. Emit `src/postgres/parser/tables/yytable.cinch`
    yytable_defs, yytable_expr = chunk_b64_expr(yytable_bin, "yytable")
    yytable_cinch = f"""-- | Sharded `yytable` displacement buffer (`{len(yytable)}` `I16` entries) for PostgreSQL 19 `gram.y`.

import algebra/semigroup ((<>))
import data/bytes
import data/string
import postgres/parser/keywords (decode-b64)

export build-yytable-bytes

{"".join(yytable_defs)}
-- | Decode the PostgreSQL 19 `yytable` signed-16-bit displacement array.
build-yytable-bytes: Unit -> Bytes
build-yytable-bytes _ = {yytable_expr}
"""
    (shards_dir / "yytable.cinch").write_text(yytable_cinch)

    # 3. Emit `src/postgres/parser/tables/yycheck.cinch`
    yycheck_defs, yycheck_expr = chunk_b64_expr(yycheck_bin, "yycheck")
    yycheck_cinch = f"""-- | Sharded `yycheck` displacement guard buffer (`{len(yycheck)}` `I16` entries) for PostgreSQL 19 `gram.y`.

import algebra/semigroup ((<>))
import data/bytes
import data/string
import postgres/parser/keywords (decode-b64)

export build-yycheck-bytes

{"".join(yycheck_defs)}
-- | Decode the PostgreSQL 19 `yycheck` signed-16-bit guard array.
build-yycheck-bytes: Unit -> Bytes
build-yycheck-bytes _ = {yycheck_expr}
"""
    (shards_dir / "yycheck.cinch").write_text(yycheck_cinch)

    # 4. Emit `src/postgres/parser/tables.cinch`
    yypact_defs, yypact_expr = chunk_b64_expr(yypact_bin, "yypact")
    yydefact_defs, yydefact_expr = chunk_b64_expr(yydefact_bin, "yydefact")
    yypgoto_defs, yypgoto_expr = chunk_b64_expr(yypgoto_bin, "yypgoto")
    yydefgoto_defs, yydefgoto_expr = chunk_b64_expr(yydefgoto_bin, "yydefgoto")
    yyr1_defs, yyr1_expr = chunk_b64_expr(yyr1_bin, "yyr1")
    yyr2_defs, yyr2_expr = chunk_b64_expr(yyr2_bin, "yyr2")
    nt_off_defs, nt_off_expr = chunk_b64_expr(nt_str_off_bin, "nt-off")
    nt_blob_defs, nt_blob_expr = chunk_b64_expr(bytes(nt_str_blob), "nt-blob")

    tables_cinch = f"""-- | O(1) Tarjan-Yao row-displacement LALR(1) tables for PostgreSQL 19 `gram.y`
-- (`{yynstates}` states, `{yynrules}` productions, `{yyntokens}` terminals, `{yynnts}` nonterminals, `%expect 0`).

import algebra/semigroup ((<>))
import data/bool
import data/bytes
import data/machine
import data/nat
import data/option
import data/string
import postgres/parser/keywords (PgKeywordTable, build-keyword-table, decode-b64)
import postgres/parser/tables/yycheck (build-yycheck-bytes)
import postgres/parser/tables/yytable (build-yytable-bytes)
import relation/eq (Eq, (==), (/=))
import relation/ord ((<), (<=), (>), (>=))

export LrStep, StepAccept, StepShift, StepReduce, StepError
export RuleInfo, PgParserTables
export yyfinal, yylast, yyntokens, yynnts, yynrules, yynstates, yypact-ninf, yytable-ninf
export build-parser-tables, query-step, query-goto, query-rule, query-nt-name, state-needs-lookahead

-- | Final accepting LALR(1) state ID (`yyfinal`).
yyfinal: U16
yyfinal = {yyfinal}

-- | Maximum valid index in `yytable` and `yycheck` (`yylast`).
yylast: I64
yylast = {yylast}

-- | Number of terminal symbols (`yyntokens`).
yyntokens: I64
yyntokens = {yyntokens}

-- | Number of nonterminal symbols (`yynnts`).
yynnts: I64
yynnts = {yynnts}

-- | Number of grammar productions (`yynrules`).
yynrules: I64
yynrules = {yynrules}

-- | Number of LALR(1) states (`yynstates`).
yynstates: I64
yynstates = {yynstates}

-- | Sentinel `yypact` value indicating unconditional default reduction (`yypact-ninf`).
yypact-ninf: I64
yypact-ninf = {yypact_ninf}

-- | Sentinel `yytable` value indicating explicit `%nonassoc` syntax error (`yytable-ninf`).
yytable-ninf: I64
yytable-ninf = {yytable_ninf}

-- | O(1) LALR(1) step outcome at `(state, lookahead_sym)`.
data LrStep
  -- | Automaton reached `YYFINAL` and accepted `stmtblock`.
  | StepAccept
  -- | Shift current lookahead token and enter target state.
  | StepShift U16
  -- | Reduce by 1-based Bison rule number `rule-id` without consuming lookahead.
  | StepReduce U16
  -- | Syntax error at current state and lookahead token.
  | StepError

-- | Structural equality for `LrStep`.
instance Eq LrStep
  (==) a b = case (a, b) of
    (StepAccept, StepAccept) -> True
    (StepShift x, StepShift y) -> x == y
    (StepReduce x, StepReduce y) -> x == y
    (StepError, StepError) -> True
    _ -> False
  (/=) a b = not (a == b)

-- | Production metadata `(lhs-nt, rhs-len)` where `lhs-nt = yyr1[rule] - YYNTOKENS`.
data RuleInfo = {{
  lhs-nt: U16,
  rhs-len: U16,
}}

-- | Immutable decoded PostgreSQL 19 O(1) displacement tables + keyword registry.
data PgParserTables = {{
  keywords: PgKeywordTable,
  yypact: Bytes,
  yydefact: Bytes,
  yypgoto: Bytes,
  yydefgoto: Bytes,
  yytable: Bytes,
  yycheck: Bytes,
  yyr1: Bytes,
  yyr2: Bytes,
  nt-str-offs: Bytes,
  nt-str-blob: Bytes,
}}

{"".join(yypact_defs)}
{"".join(yydefact_defs)}
{"".join(yypgoto_defs)}
{"".join(yydefgoto_defs)}
{"".join(yyr1_defs)}
{"".join(yyr2_defs)}
{"".join(nt_off_defs)}
{"".join(nt_blob_defs)}

-- | Decode and construct the complete PostgreSQL 19 LALR(1) parser tables.
build-parser-tables: Unit -> PgParserTables
build-parser-tables _ = PgParserTables {{
  keywords = build-keyword-table (),
  yypact = {yypact_expr},
  yydefact = {yydefact_expr},
  yypgoto = {yypgoto_expr},
  yydefgoto = {yydefgoto_expr},
  yytable = build-yytable-bytes (),
  yycheck = build-yycheck-bytes (),
  yyr1 = {yyr1_expr},
  yyr2 = {yyr2_expr},
  nt-str-offs = {nt_off_expr},
  nt-str-blob = {nt_blob_expr},
}}

-- | Read an unsigned `U16` (little-endian) at byte offset `off` in `b`.
get-u16: Bytes -> I64 -> U16
get-u16 b off =
  let
    n = bytes-len-i64 b
    off1 = wrapping-add-i64 off 1
  in if 0 <= off && off < n && 0 <= off1 && off1 < n then
    bit-or-u16 (u8-to-u16 (bytes-get-u8-at b off)) (wrapping-shl-u16 (u8-to-u16 (bytes-get-u8-at b off1)) 8)
  else 0

-- | Read a signed `I16` (little-endian, widened to `I64`) at byte offset `off` in `b`.
get-i16-i64: Bytes -> I64 -> I64
get-i16-i64 b off =
  let u = u16-to-i64 (get-u16 b off) in
  if u >= 32768 then wrapping-sub-i64 u 65536 else u

-- | Read an unsigned `U32` (little-endian) at byte offset `off` in `b` via two `get-u16` reads.
get-u32: Bytes -> I64 -> U32
get-u32 b off =
  let
    lo = u16-to-u32 (get-u16 b off)
    hi = u16-to-u32 (get-u16 b (wrapping-add-i64 off 2))
  in bit-or-u32 lo (wrapping-shl-u32 hi 16)

-- | Read a signed `I32` (little-endian, widened to `I64`) at byte offset `off` in `b`.
get-i32-i64: Bytes -> I64 -> I64
get-i32-i64 b off = i32-to-i64 (wrapping-u32-to-i32 (get-u32 b off))

-- | Check whether `state` inspects the lookahead token (`False` when `yypact[state] == YYPACT_NINF` or `state == YYFINAL`).
state-needs-lookahead: PgParserTables -> U16 -> Bool
state-needs-lookahead tbl state =
  if state == yyfinal then False
  else
    let s = u16-to-i64 state in
    if s < 0 || s >= yynstates then False
    else get-i32-i64 tbl.yypact (wrapping-mul-i64 s 4) /= yypact-ninf

-- | Resolve default reduction for `s` (`StepError` if `yydefact[s] == 0`).
default-step: PgParserTables -> I64 -> LrStep
default-step tbl s =
  let def-rule = get-u16 tbl.yydefact (wrapping-mul-i64 s 2) in
  if def-rule == 0 then StepError else StepReduce def-rule

-- | Compute the O(1) Bison LALR(1) step for `(state, lookahead-sym)`.
query-step: PgParserTables -> U16 -> U16 -> LrStep
query-step tbl state lookahead-sym =
  if state == yyfinal then StepAccept
  else
    let s = u16-to-i64 state in
    if s < 0 || s >= yynstates then StepError
    else
      let yyn = get-i32-i64 tbl.yypact (wrapping-mul-i64 s 4) in
      if yyn == yypact-ninf then default-step tbl s
      else
        let
          tok = u16-to-i64 lookahead-sym
          idx = wrapping-add-i64 yyn tok
        in if idx < 0 || idx > yylast then default-step tbl s
        else
          let chk = get-i16-i64 tbl.yycheck (wrapping-mul-i64 idx 2) in
          if chk /= tok then default-step tbl s
          else
            let t = get-i16-i64 tbl.yytable (wrapping-mul-i64 idx 2) in
            if t > 0 then StepShift (wrapping-i64-to-u16 t)
            else if t == 0 || t == yytable-ninf then StepError
            else StepReduce (wrapping-i64-to-u16 (wrapping-sub-i64 0 t))

-- | Compute the O(1) Bison `goto` state after reducing to `lhs-nt` (`0 <= lhs-nt < YYNNTS`) atop `top-state`.
query-goto: PgParserTables -> U16 -> U16 -> U16
query-goto tbl top-state lhs-nt =
  let
    st = u16-to-i64 top-state
    nt = u16-to-i64 lhs-nt
    pg = get-i32-i64 tbl.yypgoto (wrapping-mul-i64 nt 4)
    yyi = wrapping-add-i64 pg st
  in if 0 <= yyi && yyi <= yylast && get-i16-i64 tbl.yycheck (wrapping-mul-i64 yyi 2) == st then
    wrapping-i64-to-u16 (get-i16-i64 tbl.yytable (wrapping-mul-i64 yyi 2))
  else
    get-u16 tbl.yydefgoto (wrapping-mul-i64 nt 2)

-- | Look up `(lhs-nt, rhs-len)` for 1-based Bison rule number `rule-id`.
query-rule: PgParserTables -> U16 -> RuleInfo
query-rule tbl rule-id =
  let
    r = u16-to-i64 rule-id
    raw-r1 = u16-to-i64 (get-u16 tbl.yyr1 (wrapping-mul-i64 r 2))
    lhs = wrapping-i64-to-u16 (wrapping-sub-i64 raw-r1 yyntokens)
    yyr2 = tbl.yyr2
    rlen =
      if 0 <= r && r < bytes-len-i64 yyr2 then u8-to-u16 (bytes-get-u8-at yyr2 r)
      else 0
  in RuleInfo {{ lhs-nt = lhs, rhs-len = rlen }}

-- | Copy `len` bytes from `src[soff..]` into `dst[di..]`.
#[diverges]
copy-nt-bytes: Bytes -> I64 -> Bytes -> I64 -> I64 -> Unit
copy-nt-bytes src soff dst di len =
  if di >= len then ()
  else
    let
      si = wrapping-add-i64 soff di
      slen = bytes-len-i64 src
      dlen = bytes-len-i64 dst
    in if 0 <= si && si < slen && 0 <= di && di < dlen then
      let _ = bytes-set-u8-at dst di (bytes-get-u8-at src si) in
      copy-nt-bytes src soff dst (wrapping-add-i64 di 1) len
    else ()

-- | Look up the official PostgreSQL 19 grammar nonterminal name (e.g. `"SelectStmt"`, `"a_expr"`).
query-nt-name: PgParserTables -> U16 -> String
query-nt-name tbl nt-idx =
  let i = u16-to-i64 nt-idx in
  if i < 0 || i >= yynnts then "unknown_nt"
  else
    let
      lo = u32-to-i64 (get-u32 tbl.nt-str-offs (wrapping-mul-i64 i 4))
      hi = u32-to-i64 (get-u32 tbl.nt-str-offs (wrapping-mul-i64 (wrapping-add-i64 i 1) 4))
      len = wrapping-sub-i64 hi lo
      n = if 0 <= len then nat-from-i64 len else 0
      dst = bytes-new n
      _ = copy-nt-bytes tbl.nt-str-blob lo dst 0 len
    in case string-from-bytes dst of
      Some s -> s
      None -> "unknown_nt"
"""
    (out_dir / "tables.cinch").write_text(tables_cinch)

    for rel in (
        "keywords.cinch",
        "tables/yytable.cinch",
        "tables/yycheck.cinch",
        "tables.cinch",
    ):
        p = out_dir / rel
        loc = sum(1 for _ in p.open())
        print(f"Generated {p} ({loc} LOC)")


if __name__ == "__main__":
    main()

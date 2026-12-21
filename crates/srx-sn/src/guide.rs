//! `G15` compact stdlib index and `G2` `llguidance` Lark EBNF exporter (`specs/sn.md` §6).

/// Hard token budget for the `G15` `sn-base`/`sn-sys` LLM stdlib index.
pub const MAX_STDLIB_INDEX_TOKENS: usize = 2000;

/// Wave 0 effects declared by `frontend::Effect`.
pub const REQUIRED_EFFECTS: [&str; 8] = [
    "Alloc", "BlockFfi", "Entropy", "Io", "PqcKem", "PqcSign", "Task", "Timer",
];

/// Keywords prohibited in Shulni (`.sn`) source and grammars.
pub const FORBIDDEN_KEYWORDS: [&str; 8] = [
    "async", "await", "unsafe", "macro", "dyn", "yield", "goto", "setjmp",
];

const STDLIB_INDEX_YAML: &str = "\
schema_version: 1
lang: shulni
ext: .sn
primitives: [Unit, Bool, U8, U16, U32, U64, I32, I64, F32, F64, Bytes, Slice<T>, \"[T; N]\", Secret<T>]
effects:
  pure: [Alloc, Entropy, PqcKem, PqcSign]
  yielding: [BlockFfi, Io, Task, Timer]
rules:
  syntax: \"pub fn name(arg: Ty) -> Ret ! {SortedEffects} requires expr ensures expr { body }\"
  forbidden: [async, await, unsafe, macro, dyn, yield, goto, setjmp]
  secrets: \"SN-INV-01: Secret<T> bans Clone, Debug, Eq, and indexing; use ct_eq and zeroize; Stage 1 C11 rejects @crypto_leaf\"
  cas: \"edit-CAS uses @fn:k handles, atomic K<=4 batches, and hash-free JSONL diagnostics\"
helpers:
  sn-base:
    - \"ct_eq(a: Secret<Bytes>, b: Secret<Bytes>) -> Bool ! {}\"
    - \"zeroize(buf: Secret<Bytes>) -> Unit ! {}\"
    - \"min_u32(a: U32, b: U32) -> U32 ! {}\"
    - \"max_u32(a: U32, b: U32) -> U32 ! {}\"
    - \"clamp_u32(v: U32, lo: U32, hi: U32) -> U32 ! {}\"
  sn-sys:
    - \"spsc_push(seq: U32, payload: U64) -> Bool ! {Io}\"
    - \"spsc_pop() -> U64 ! {Io}\"
    - \"wfe_tick() -> Unit ! {Timer}\"
    - \"drm_probe_plane() -> U32 ! {Io}\"
    - \"drm_present_rect(x: U32, y: U32, w: U32, h: U32) -> Unit ! {Io}\"
";

const LLGUIDANCE_EBNF: &str = r#"// Shulni (.sn) Wave 0-4 Lark EBNF grammar for llguidance (G2).
start: item*

item: attr* vis? (struct_def | enum_def | extern_fn_def | fn_def)
attr: "@" IDENT
vis: "pub"

struct_def: "struct" IDENT "{" field_list? "}"
field_list: field ("," field)* ","?
field: IDENT ":" type_expr

enum_def: "enum" IDENT "{" variant_list? "}"
variant_list: variant ("," variant)* ","?
variant: IDENT ("(" type_expr ")")?

extern_fn_def: "extern" "fn" IDENT "(" param_list? ")" "->" type_expr effect_clause contract*
fn_def: "fn" IDENT "(" param_list? ")" "->" type_expr effect_clause contract* block

param_list: param ("," param)* ","?
param: IDENT ":" type_expr

effect_clause: "!" "{" effect_list? "}"
effect_list: EFFECT ("," EFFECT)* ","?
EFFECT: "Alloc" | "BlockFfi" | "Entropy" | "Io" | "PqcKem" | "PqcSign" | "Task" | "Timer"

contract: ("requires" | "ensures") expr

type_expr: "[" type_expr ";" INT "]"
         | IDENT ("<" type_list ">")?
type_list: type_expr ("," type_expr)* ","?

block: "{" stmt* expr? "}"
stmt: let_stmt | while_stmt | return_stmt | expr_stmt
let_stmt: "let" IDENT (":" type_expr)? "=" expr
while_stmt: "while" expr block
return_stmt: "return" expr?
expr_stmt: expr

expr: logic_or
logic_or: logic_and ("||" logic_and)*
logic_and: equality ("&&" equality)*
equality: comparison (("==" | "!=") comparison)*
comparison: additive (("<" | "<=" | ">" | ">=") additive)*
additive: multiplicative (("+" | "-") multiplicative)*
multiplicative: unary (("*" | "/" | "%") unary)*
unary: ("-" | "!") unary | postfix

postfix: primary (call_suffix | field_suffix | index_suffix)*
call_suffix: "(" arg_list? ")"
arg_list: expr ("," expr)* ","?
field_suffix: "." IDENT
index_suffix: "[" expr "]"

primary: if_expr
       | match_expr
       | struct_lit
       | INT
       | FLOAT
       | STRING
       | BOOL
       | IDENT
       | "(" expr ")"

if_expr: "if" expr block ("else" (if_expr | block))?
match_expr: "match" expr "{" match_arm* "}"
match_arm: pattern "=>" (block | expr) ","?
pattern: "_" | BOOL | INT | IDENT ("(" IDENT ")")?
struct_lit: IDENT "{" field_init_list? "}"
field_init_list: field_init ("," field_init)* ","?
field_init: IDENT ":" expr

BOOL: "true" | "false"
IDENT: /[A-Za-z_][A-Za-z0-9_]*/
INT: /[0-9]+/
FLOAT: /[0-9]+\.[0-9]+/
STRING: /"([^"\\]|\\.)*"/
COMMENT: /\/\/[^\n]*/

%import common.WS
%ignore WS
%ignore COMMENT
"#;

/// Conservative BPE-safe token estimator returning `max(subword_tokens, bytes.div_ceil(4))`.
pub fn estimate_token_count(text: &str) -> usize {
    let mut subwords = 0usize;
    let mut in_word = false;
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            if !in_word {
                subwords += 1;
                in_word = true;
            }
        } else {
            in_word = false;
            if !ch.is_whitespace() {
                subwords += 1;
            }
        }
    }
    let byte_est = text.len().div_ceil(4);
    subwords.max(byte_est)
}

/// Renders the deterministic, compact `G15` `sn-base`/`sn-sys` stdlib index YAML.
pub fn render_stdlib_index() -> String {
    STDLIB_INDEX_YAML.to_owned()
}

/// Validates schema header, effect coverage, `SN-INV-01` presence, and token budget.
pub fn validate_stdlib_index(text: &str, max_tokens: usize) -> Result<usize, String> {
    if !text.contains("schema_version: 1") {
        return Err("Stdlib index missing 'schema_version: 1'.".to_owned());
    }
    if !text.contains("SN-INV-01") {
        return Err("Stdlib index missing 'SN-INV-01' secret-opacity rule.".to_owned());
    }
    for eff in REQUIRED_EFFECTS {
        if !text.contains(eff) {
            return Err(format!("Stdlib index missing effect '{eff}'."));
        }
    }
    let tokens = estimate_token_count(text);
    if tokens > max_tokens {
        return Err(format!(
            "Stdlib index exceeds token budget: estimated {tokens} > max {max_tokens}."
        ));
    }
    Ok(tokens)
}

/// Returns the deterministic `llguidance`-compatible Lark EBNF grammar for Shulni (`.sn`).
pub fn render_llguidance_ebnf() -> &'static str {
    LLGUIDANCE_EBNF
}

/// Validates entry rule, balanced delimiters, core keywords, and zero forbidden keywords.
pub fn validate_ebnf_grammar(ebnf: &str) -> Result<usize, String> {
    if !ebnf.lines().any(|l| l.starts_with("start:")) {
        return Err("EBNF grammar missing 'start:' entry rule.".to_owned());
    }

    let mut rule_count = 0usize;
    let mut paren_depth = 0i32;
    let mut bracket_depth = 0i32;
    let mut brace_depth = 0i32;

    for (line_idx, raw_line) in ebnf.lines().enumerate() {
        let line_no = line_idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") || line.starts_with('%') {
            continue;
        }
        if let Some((lhs, _)) = line.split_once(':') {
            let name = lhs.trim();
            if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                rule_count += 1;
            }
        }

        let chars: Vec<char> = line.chars().collect();
        let mut i = 0usize;
        let mut in_quote = false;
        let mut in_regex = false;
        while i < chars.len() {
            let ch = chars[i];
            if in_quote {
                if ch == '\\' {
                    i += 2;
                    continue;
                }
                if ch == '"' {
                    in_quote = false;
                }
                i += 1;
                continue;
            }
            if in_regex {
                if ch == '\\' {
                    i += 2;
                    continue;
                }
                if ch == '/' {
                    in_regex = false;
                }
                i += 1;
                continue;
            }
            if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
                break;
            }
            match ch {
                '"' => in_quote = true,
                '/' => in_regex = true,
                '(' => paren_depth += 1,
                ')' => {
                    paren_depth -= 1;
                    if paren_depth < 0 {
                        return Err(format!("Unmatched ')' at line {line_no}."));
                    }
                }
                '[' => bracket_depth += 1,
                ']' => {
                    bracket_depth -= 1;
                    if bracket_depth < 0 {
                        return Err(format!("Unmatched ']' at line {line_no}."));
                    }
                }
                '{' => brace_depth += 1,
                '}' => {
                    brace_depth -= 1;
                    if brace_depth < 0 {
                        return Err(format!("Unmatched '}}' at line {line_no}."));
                    }
                }
                _ => {}
            }
            i += 1;
        }
        if in_quote {
            return Err(format!("Unclosed quote at line {line_no}."));
        }
        if in_regex {
            return Err(format!("Unclosed regex at line {line_no}."));
        }
    }

    if paren_depth != 0 || bracket_depth != 0 || brace_depth != 0 {
        return Err("Unbalanced delimiter in EBNF grammar.".to_owned());
    }

    for required in [
        "\"pub\"",
        "\"struct\"",
        "\"enum\"",
        "\"extern\"",
        "\"fn\"",
        "\"let\"",
        "\"if\"",
        "\"else\"",
        "\"while\"",
        "\"match\"",
        "\"return\"",
        "\"requires\"",
        "\"ensures\"",
        "\"@\"",
    ] {
        if !ebnf.contains(required) {
            return Err(format!("EBNF grammar missing required token {required}."));
        }
    }
    for eff in REQUIRED_EFFECTS {
        let needle = format!("\"{eff}\"");
        if !ebnf.contains(&needle) {
            return Err(format!("EBNF grammar missing effect {needle}."));
        }
    }

    let words: Vec<&str> = ebnf
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|w| !w.is_empty())
        .collect();
    for bad in FORBIDDEN_KEYWORDS {
        if words.contains(&bad) {
            return Err(format!("EBNF grammar contains forbidden keyword '{bad}'."));
        }
    }

    Ok(rule_count)
}

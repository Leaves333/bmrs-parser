# bmrs dsl grammar

a program is a set of function definitions...

```txt
<program>   ::= <def>*

<def>       ::= "let" <marker> IDENT "(" <params> ")" "=" <expr>
<marker>    ::= "@" IDENT [ ":" NUM ]                          // output phoneme (optionally at a copy index)
              | "@"                                            // debug row
              |                                                // plain helper (hidden)
<params>    ::= IDENT ( "," IDENT )*                        // one or more distinct parameters

<expr>      ::= <or_expr>
<or_expr>   ::= <and_expr> ("or" <and_expr>)*
<and_expr>  ::= <not_expr> ("and" <not_expr>)*
<not_expr>  ::= "not" <atomic>
              | <atomic>

<atomic>    ::= "if" <expr> "then" <expr> "else" <expr>
              | IDENT "(" <expr> ( "," <expr> )* ")"        // application
              | "(" <expr> ")"                              // grouping
              | IDENT                                       // variable
              | "true"
              | "false"
```

## copy sets

following Bhaskar, Chandlee, Jardine & Oakden (2020), "Boolean Monadic Recursive
Schemes as a Logical Characterization of the Subsequential Functions" (§4.2),
output phonemes are evaluated over a *copy set* `C = {1, ..., m}`. each output
def is declared at one copy with a suffix on its `@` marker:

```txt
let @a:2 a2(x) = a(x)    -- output phoneme `a` at copy 2
let @b b1(x) = b(x)      -- same as @b:1; unsuffixed labels are copy 1
```

- the copy set is inferred as `1..=max(copy)` over all output defs
  (just `{1}` if no suffixes appear).
- a label not declared at some copy is implicitly false there — the position
  simply emits nothing in that copy.
- the output word is read position by position; within each position, copy by
  copy (copy-minor). each (position, copy) emits at most one phoneme: the
  unique output def true there. zero true defs = deletion; two or more true
  defs in the same copy is an error.
- this makes insertion expressible with two or more copies (a position emits
  a chunk of several symbols) and deletion with any copy set. edge insertion
  works too, by emitting at earlier copies of the first position and later
  copies of the last.
- the copy suffix is decorator-only: it cannot appear in expressions, and
  output defs are referenced by their function names (`a2(x)`), not by label.

boundary positions (the `⋈`/`⋉` sentinels of the paper's string models) are
not modeled: predicates only range over the input word's own positions.

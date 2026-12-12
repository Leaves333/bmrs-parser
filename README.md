# bmrs-parser

A parser and evaluator for BMRS (Boolean Monadic Recursive Schemes), written in
Rust 🦀.

## Background

Boolean Monadic Recursive Schemes (BMRS) are recursive Boolean programs that
characterize the subsequential functions and are used to model phonological
transformations. For the formal background, see [Bhaskar, Chandlee, Jardine &
Oakden (2020)](https://link.springer.com/chapter/10.1007/978-3-030-40608-0_10)
and [Chandlee & Jardine
(2021)](http://adamjardine.net/files/chandleejardineBMRSms.pdf).

This project implements the BMRS notation as a small domain specific language.
Programs are lexed (`logos`), parsed, and evaluated top-down with memoization,
then a truth table and the output word are printed. See also
[jhdeov/BMRS](https://github.com/jhdeov/BMRS) and
[rucll/bmrs](https://github.com/rucll/bmrs) (Rutgers Computational Linguistics
Lab) for other implementations of the notation.

## Building

Requires a recent Rust toolchain.

```
cargo build --release
```

## Usage

Evaluate a program on a single input word. Here we evaluate `tests/isl.bmrs`,
which models *a → b / b_* (`a` becomes `b` right after a `b`):

```
cargo run -- tests/isl.bmrs baab
```


Expected output for the program is given below. A truth table is printed,
followed by the reconstructed output code.

```
running program with source:tests/isl.bmrs input:baab

      | 1  2  3  4
------|------------
    E | ⊤  ⊥  ⊥  ⊤
------|------------
a' @a | ⊥  ⊥  ⊤  ⊥
b' @b | ⊤  ⊤  ⊥  ⊤

output word: bbab
```

We can check a program against a file of testcases instead:

```
cargo run -- tests/isl.bmrs --cases tests/isl.cases.csv
```

Testcases should be supplied through a CSV file consisting of `input,output`
pairs. The runner prints `PASS`/`FAIL` per case with the expected and actual
outputs and an `n/m passed` summary.

## Examples

A program is a set of function definitions. For example, cluster epenthesis
(inserting `i` between two consonants):

```
let cons(y) = k(y) or t(y) or p(y)

let @a:1 a'(x) = a(x)
let @k:1 k'(x) = k(x)
let @t:1 t'(x) = t(x)
let @p:1 p'(x) = p(x)

let @i:2 i2(x) = cons(x) and cons(S(x))
```

The essentials:

- `let @label f(x) = ...` declares an **output def**: when it is true at a
position, the phoneme `label` is emitted there. Defs without `@` are hidden
helper functions. `@` without a label marks a debug row, which is printed in the
truth table but does not affect the outputted word.
- Single-char symbol predicates like `a(x)` are built in automatically, and
evaluate to true at positions whose input symbol is that character. `S(x)` and
`P(x)` are the successor and predecessor position functions.
- Expressions support `and` / `or` / `not` and `if ... then ... else ...`.
- The `:2` suffix on the label declares an output def at **copy 2** of the copy
set. The size of the copy set is assumed to be the max of all suffixes present
in the program.

A context free grammar description of the language is in [dsl.md](dsl.md).

## Project layout

| Path | Contents |
| --- | --- |
| `src/lexer.rs` | tokenizer (`logos`) |
| `src/parser.rs` | tokens → AST |
| `src/eval.rs` | top-down evaluator, memoized per function argument |
| `src/report.rs` | truth table rendering and output-word reconstruction |
| `src/testcases.rs` | testcase CSV parsing |
| `src/main.rs` | CLI |
| `tests/` | end-to-end tests and `.bmrs` / `.cases.csv` fixtures |
| `dsl.md` | grammar reference |

## References

- Bhaskar, Chandlee, Jardine & Oakden (2020). *Boolean monadic recursive
  schemes as a logical characterization of the subsequential functions.*
  <https://link.springer.com/chapter/10.1007/978-3-030-40608-0_10>
- Chandlee & Jardine (2021). *Computational universals in linguistic theory:
  Using recursive programs for phonological analysis.*
  <http://adamjardine.net/files/chandleejardineBMRSms.pdf>

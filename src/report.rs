use std::collections::HashMap;

use unicode_width::UnicodeWidthStr;

use crate::eval::{CacheKey, EvalError, StringModel, Value};
use crate::parser::{DefKind, Program};

/// column width of the printed table
const COL_WIDTH: usize = 3;

/// render `s` centered in `width` display columns
fn center(s: &str) -> String {
    let pad = COL_WIDTH.saturating_sub(s.width());
    " ".repeat(pad.div_ceil(2)) + s + &" ".repeat(pad / 2)
}

/// one row-producing def with its computed per-position values
struct Row {
    function: String,
    kind: DefKind,
    values: Vec<Value>,
}

pub struct Table {
    /// one row per row-producing def, in program order
    rows: Vec<Row>,
    num_columns: usize,
}

impl Table {
    pub fn new(program: &Program, model: &StringModel, results: &HashMap<CacheKey, Value>) -> Self {
        let rows = program
            .defs
            .iter()
            .filter(|def| def.kind.produces_row())
            .map(|def| {
                let values = (0..model.len())
                    .map(|i| {
                        let key = CacheKey {
                            function: def.function.clone(),
                            args: vec![Value::Pos(i)],
                        };
                        *results
                            .get(&key)
                            .expect("missing cached result for row-producing def")
                    })
                    .collect();
                Row {
                    function: def.function.clone(),
                    kind: def.kind.clone(),
                    values,
                }
            })
            .collect();

        Self {
            rows,
            num_columns: model.len(),
        }
    }

    /// reconstructs the output word.
    ///
    /// output is order-preserving:
    /// for each position, output in order of copy sets.
    /// copies where all defs are false correspond to an empty output.
    /// several true defs in one copy are an error.
    pub fn output_word(&self) -> Result<Vec<String>, EvalError> {
        // partition output rows by copy index once, so each (position, copy)
        // cell only inspects the rows that can actually match
        let mut by_copy: HashMap<usize, Vec<(&str, &Vec<Value>)>> = HashMap::new();
        for row in &self.rows {
            if let DefKind::Output { label, copy } = &row.kind {
                by_copy
                    .entry(*copy)
                    .or_default()
                    .push((label.as_str(), &row.values));
            }
        }

        // the copy set is inferred from the defs themselves
        let max_copy = by_copy.keys().copied().max().unwrap_or(1);

        let mut word = Vec::with_capacity(self.num_columns);
        for pos in 0..self.num_columns {
            for copy in 1..=max_copy {
                // plain Vec indexing into precomputed rows — no cache keys,
                // no hashing
                let true_labels: Vec<&str> = by_copy
                    .get(&copy)
                    .map(Vec::as_slice)
                    .unwrap_or(&[])
                    .iter()
                    .filter(|(_, values)| values.get(pos) == Some(&Value::Bool(true)))
                    .map(|(label, _)| *label)
                    .collect();

                match true_labels.len() {
                    0 => {} // empty chunk: deletion at this (position, copy)
                    1 => word.push(true_labels[0].to_string()),
                    _ => {
                        return Err(EvalError::AmbiguousOutputPhoneme {
                            pos,
                            copy,
                            labels: true_labels.iter().map(|l| l.to_string()).collect(),
                        });
                    }
                }
            }
        }
        Ok(word)
    }

    pub fn print(&self) {
        print!("{}", self.render());
    }

    pub fn render(&self) -> String {
        // NOTE: renders a table like
        //      | 1  2  3  4 ... 12 13
        // -----|------------   ------
        //   a' | T  T  T  F
        //  bar | F  T  F  F
        // -----|------------   ------
        // o @a | T  F  T  F

        // section the rows by kind, with a display name each
        let mut debug_rows: Vec<(String, &Vec<Value>)> = Vec::new();
        let mut output_rows: Vec<(String, &str, &Vec<Value>, usize)> = Vec::new();
        for row in &self.rows {
            match &row.kind {
                DefKind::Debug => debug_rows.push((row.function.clone(), &row.values)),
                DefKind::Output { label, copy } => {
                    output_rows.push((row.function.clone(), label, &row.values, *copy))
                }
                DefKind::Hidden => {}
            }
        }

        let max_copy = output_rows
            .iter()
            .map(|&(_, _, _, copy)| copy)
            .max()
            .unwrap_or(1);
        let mut output_rows: Vec<(String, &Vec<Value>)> = output_rows
            .into_iter()
            .map(|(function, label, values, copy)| {
                let name = if max_copy > 1 {
                    format!("{function} @{label}:{copy}")
                } else {
                    format!("{function} @{label}")
                };
                (name, values)
            })
            .collect();
        debug_rows.sort_by(|a, b| a.0.cmp(&b.0));
        output_rows.sort_by(|a, b| a.0.cmp(&b.0));

        // shared name-column width so both sections align
        // (display width, so CJK names measure 2 columns per char)
        let max_name_len = debug_rows
            .iter()
            .chain(output_rows.iter())
            .map(|(name, _)| name.width())
            .max()
            .unwrap_or(0);

        let header = format!(
            "{} |{}\n",
            " ".repeat(max_name_len),
            (1..=self.num_columns)
                .map(|i| center(&i.to_string()))
                .collect::<String>()
        );
        let separator = format!(
            "{}|{}\n",
            "-".repeat(max_name_len + 1),
            "-".repeat(COL_WIDTH * self.num_columns)
        );
        let render_rows = |rows: &[(String, &Vec<Value>)], out: &mut String| {
            for (name, row) in rows {
                // pad to display width: format! width counts chars, which
                // misaligns double-width names
                let pad = " ".repeat(max_name_len.saturating_sub(name.width()));
                out.push_str(&format!("{pad}{name} |"));
                for value in row.iter() {
                    out.push_str(&center(&value.to_string()));
                }
                out.push('\n');
            }
        };

        let mut out = header + &separator;
        render_rows(&debug_rows, &mut out);
        if !debug_rows.is_empty() && !output_rows.is_empty() {
            out.push_str(&separator);
        }
        render_rows(&output_rows, &mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval::eval_program;
    use crate::test_util::{app, def, lit, odef, odef_copy, tdef, var};

    /// evaluates `defs` over `word` and builds the table
    fn table_of(defs: Vec<crate::parser::Def>, word: &str) -> Table {
        let program = Program { defs };
        let model = StringModel::new(word);
        let results = eval_program(&program, &model).expect("eval error");
        Table::new(&program, &model, &results)
    }

    #[test]
    fn output_word_from_unique_true_def() {
        // `o` is true exactly where the input letter is `a`
        let defs = vec![
            def("a", &["x"], lit(true)),
            odef("out", "o", "x", app("a", vec![var("x")])),
        ];
        let table = table_of(defs, "aa");
        assert_eq!(
            table.output_word().expect("valid output"),
            vec!["out", "out"]
        );
    }

    #[test]
    fn output_word_uses_the_label_not_the_function_name() {
        // label `x'` differs from the function name `o`
        let defs = vec![
            def("a", &["x"], lit(true)),
            odef("x'", "o", "x", app("a", vec![var("x")])),
        ];
        let table = table_of(defs, "a");
        assert_eq!(table.output_word().expect("valid output"), vec!["x'"]);
    }

    #[test]
    fn output_word_varies_by_position() {
        // over input "ab": builtin `a` is true only at position 0, builtin
        // `b` only at position 1, so each position has exactly one true output
        let defs = vec![
            odef("oa", "oa", "x", app("a", vec![var("x")])),
            odef("ob", "ob", "x", app("b", vec![var("x")])),
        ];
        let table = table_of(defs, "ab");
        assert_eq!(table.output_word().expect("valid output"), vec!["oa", "ob"]);
    }

    #[test]
    fn zero_true_output_defs_is_an_empty_chunk() {
        // with copy sets, a position with no true output def emits nothing
        // (deletion) instead of erroring
        let defs = vec![def("a", &["x"], lit(true)), odef("o", "o", "x", lit(false))];
        let table = table_of(defs, "ab");
        assert_eq!(
            table.output_word().expect("valid output"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn two_true_output_defs_is_an_error() {
        let defs = vec![
            def("a", &["x"], lit(true)),
            odef("o1", "o1", "x", lit(true)),
            odef("o2", "o2", "x", lit(true)),
        ];
        let table = table_of(defs, "a");
        match table.output_word() {
            Err(EvalError::AmbiguousOutputPhoneme {
                pos: 0,
                copy: 1,
                labels,
            }) => {
                assert_eq!(labels.len(), 2);
                assert!(labels.contains(&"o1".to_string()));
                assert!(labels.contains(&"o2".to_string()));
            }
            other => panic!("expected AmbiguousOutputPhoneme at pos 0, got {other:?}"),
        }
    }

    #[test]
    fn fish_is_not_true() {
        // `p` (predecessor) returns fish at position 0, so the output def is
        // neither true nor false there -> the position emits nothing
        let defs = vec![odef("o", "o", "x", app("P", vec![var("x")]))];
        let table = table_of(defs, "a");
        assert_eq!(
            table.output_word().expect("valid output"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn debug_defs_do_not_contribute_to_the_output_word() {
        let defs = vec![
            def("a", &["x"], lit(true)),
            tdef("t", "x", lit(true)),
            odef("o", "o", "x", lit(false)),
        ];
        let table = table_of(defs, "a");
        // only `o` is an output def; it's false, so no phoneme — the debug
        // def being true must not count
        assert_eq!(
            table.output_word().expect("valid output"),
            Vec::<String>::new()
        );
    }

    // --- copy sets ---

    #[test]
    fn output_word_chunks_by_copy_within_each_position() {
        // copy 1 emits `a` at every position; copy 2 emits `t` only where the
        // input is `a` — so each `a` becomes a two-symbol chunk "at"
        let defs = vec![
            odef("a", "a1", "x", app("a", vec![var("x")])),
            odef_copy("t", 2, "t2", "x", app("a", vec![var("x")])),
        ];
        let table = table_of(defs, "aa");
        assert_eq!(
            table.output_word().expect("valid output"),
            vec!["a", "t", "a", "t"]
        );
    }

    #[test]
    fn undeclared_labels_are_implicitly_false_at_every_copy() {
        // only copy 1 is declared, so copy 2 doesn't exist in the inferred
        // copy set (max copy = 1): output is the copy-1 rows alone
        let defs = vec![odef("a", "a1", "x", app("a", vec![var("x")]))];
        let table = table_of(defs, "ab");
        assert_eq!(table.output_word().expect("valid output"), vec!["a"]);
    }

    #[test]
    fn copy_set_is_inferred_from_the_max_copy_index() {
        // only a copy-2 def exists: the inferred copy set is {1, 2}, copy 1
        // emits nothing anywhere (deletion), copy 2 emits `b`
        let defs = vec![odef_copy("b", 2, "b2", "x", app("b", vec![var("x")]))];
        let table = table_of(defs, "ab");
        assert_eq!(table.output_word().expect("valid output"), vec!["b"]);
    }

    #[test]
    fn deletion_mid_word() {
        // `a` survives, `b` is simply not declared -> deleted
        let defs = vec![odef("a", "a1", "x", app("a", vec![var("x")]))];
        let table = table_of(defs, "bab");
        assert_eq!(table.output_word().expect("valid output"), vec!["a"]);
    }

    #[test]
    fn ambiguity_within_one_copy_is_an_error() {
        // both copy-1 defs are true at position 0
        let defs = vec![
            odef("o1", "o1", "x", lit(true)),
            odef("o2", "o2", "x", lit(true)),
            odef_copy("o3", 2, "o3", "x", lit(true)),
        ];
        let table = table_of(defs, "a");
        match table.output_word() {
            Err(EvalError::AmbiguousOutputPhoneme {
                pos: 0,
                copy: 1,
                labels,
            }) => assert_eq!(labels.len(), 2),
            other => panic!("expected AmbiguousOutputPhoneme at copy 1, got {other:?}"),
        }
    }

    #[test]
    fn several_true_defs_across_copies_is_not_ambiguous() {
        // one true def per copy is exactly the insertion case, not an error
        let defs = vec![
            odef("a", "a1", "x", lit(true)),
            odef_copy("t", 2, "t2", "x", lit(true)),
        ];
        let table = table_of(defs, "a");
        assert_eq!(table.output_word().expect("valid output"), vec!["a", "t"]);
    }

    // --- render layout ---

    #[test]
    fn render_splits_debug_and_output_sections() {
        let defs = vec![
            tdef("d1", "x", app("a", vec![var("x")])),
            odef("oa", "oa", "x", app("a", vec![var("x")])),
            tdef("d2", "x", app("b", vec![var("x")])),
            odef("ob", "ob", "x", app("b", vec![var("x")])),
        ];
        let table = table_of(defs, "ab");
        let rendered = table.render();
        let lines: Vec<&str> = rendered.lines().collect();

        // header, separator, debug section, separator, output section
        assert_eq!(lines.len(), 2 + 2 + 1 + 2);
        assert!(lines[0].trim_end().ends_with("| 1  2"));
        assert!(lines[1].starts_with('-') && lines[1].contains('|'));
        // debug rows come first, sorted by name, with bare function names
        assert_eq!(lines[2], "    d1 | ⊤  ⊥ ");
        assert_eq!(lines[3], "    d2 | ⊥  ⊤ ");
        assert!(lines[4].starts_with('-') && lines[4].contains('|'));
        // output rows show `function @label`
        assert_eq!(lines[5], "oa @oa | ⊤  ⊥ ");
        assert_eq!(lines[6], "ob @ob | ⊥  ⊤ ");
    }

    #[test]
    fn render_aligns_columns_across_sections() {
        // long function + label names force a wide name column
        let defs = vec![
            tdef("d", "x", lit(true)),
            odef("alonglabel", "alongfunction", "x", lit(true)),
        ];
        let table = table_of(defs, "a");
        for line in table.render().lines() {
            let cols: Vec<&str> = line.splitn(2, "|").collect();
            if cols.len() == 2 {
                // name column (incl. the space before `|`) is identical on
                // every row, header included
                assert_eq!(
                    cols[0].chars().count(),
                    "alongfunction @alonglabel".len() + 1
                );
            }
        }
    }

    #[test]
    fn render_single_section_has_no_extra_separator() {
        // only output defs: no debug section, so only one separator
        let defs = vec![odef("oa", "oa", "x", lit(true))];
        let table = table_of(defs, "a");
        let rendered = table.render();
        let lines: Vec<&str> = rendered.lines().collect();
        assert_eq!(lines.len(), 3); // header, separator, one output row
        assert_eq!(lines[2], "oa @oa | ⊤ ");
    }

    #[test]
    fn render_shows_copy_index_on_all_rows_when_multi_copy() {
        // when the copy set has more than one member, every copy shows its
        // index, including copy 1
        let defs = vec![
            odef("a", "a1", "x", lit(true)),
            odef_copy("t", 2, "t2", "x", lit(true)),
        ];
        let table = table_of(defs, "a");
        let rendered = table.render();
        let lines: Vec<&str> = rendered.lines().collect();
        // header, separator, two output rows; the name column is padded to
        // the widest name ("a1 @a:1" == "t2 @t:2")
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[2], "a1 @a:1 | ⊤ ");
        assert_eq!(lines[3], "t2 @t:2 | ⊤ ");
    }

    #[test]
    fn render_aligns_wide_chars() {
        // CJK names occupy 2 display columns per char; every line's name
        // column must have identical display width so `|` lines up
        let defs = vec![
            tdef("変数", "x", lit(true)),
            odef("音", "長い関数名", "x", lit(true)),
        ];
        let table = table_of(defs, "a");
        let rendered = table.render();

        // widest display name: "長い関数名 @音" = 5 CJK chars (10 cols)
        // + " " (1) + "@" (1) + "音" (2) = 14
        let want = "長い関数名 @音".width();
        assert_eq!(want, 14);

        for line in rendered.lines() {
            let (name_col, rest) = line.split_once('|').expect("every line has a `|`");
            // measure display width, not chars: the padded name column plus
            // the single space before `|` must equal `want + 1` on every line
            assert_eq!(name_col.width(), want + 1, "misaligned line: {line:?}");
            assert!(rest.starts_with(' ') || line.starts_with('-'));
        }

        // spot-check an actual row: "変数" is 4 display cols, padded with 10 spaces
        assert!(rendered.contains("          変数 | ⊤ "));
    }
}

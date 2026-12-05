use std::collections::{HashMap, HashSet};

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

pub struct Table {
    rows: HashMap<String, Vec<Value>>,
    /// the value computed for each def at each position, keyed by function name
    results: HashMap<CacheKey, Value>,
    /// defs in program order, kept for output-word reconstruction
    defs: Vec<(String, DefKind)>,
    num_columns: usize,
}

impl Table {
    pub fn new(program: &Program, model: &StringModel, results: &HashMap<CacheKey, Value>) -> Self {
        let row_defs: HashSet<_> = program
            .defs
            .iter()
            .filter(|def| def.kind.produces_row())
            .map(|def| def.function.clone())
            .collect();

        let mut rows = HashMap::new();
        for function in &row_defs {
            let row = (0..model.len())
                .map(|i| {
                    let key = CacheKey {
                        function: function.clone(),
                        args: vec![Value::Pos(i)],
                    };
                    *results
                        .get(&key)
                        .expect("missing cached result for row-producing def")
                })
                .collect();
            rows.insert(function.clone(), row);
        }

        let defs = program
            .defs
            .iter()
            .map(|d| (d.function.clone(), d.kind.clone()))
            .collect();

        Self {
            rows,
            defs,
            num_columns: model.len(),
            results: results.clone(),
        }
    }

    /// reconstructs the output word
    /// errors if a position has zero or several true output defs.
    pub fn output_word(&self) -> Result<Vec<String>, EvalError> {
        let output_defs: Vec<(&str, &str)> = self
            .defs
            .iter()
            .filter_map(|(function, kind)| match kind {
                DefKind::Output(label) => Some((function.as_str(), label.as_str())),
                _ => None,
            })
            .collect();

        let mut word = Vec::with_capacity(self.num_columns);
        for pos in 0..self.num_columns {
            let true_labels: Vec<&str> = output_defs
                .iter()
                .filter(|(function, _)| {
                    let key = CacheKey {
                        function: (*function).to_string(),
                        args: vec![Value::Pos(pos)],
                    };
                    self.results.get(&key) == Some(&Value::Bool(true))
                })
                .map(|(_, label)| *label)
                .collect();

            match true_labels.len() {
                0 => return Err(EvalError::NoOutputPhoneme { pos }),
                1 => word.push(true_labels[0].to_string()),
                _ => {
                    return Err(EvalError::AmbiguousOutputPhoneme {
                        pos,
                        labels: true_labels.iter().map(|l| l.to_string()).collect(),
                    });
                }
            }
        }
        Ok(word)
    }

    pub fn print(&self) {
        print!("{}", self.render());
    }

    /// renders the truth table: header, then the debug (`@`-bare) rows,
    /// a separator, then the output (`@label`) rows. Output rows display
    /// their phoneme label as `function @label`.
    pub fn render(&self) -> String {
        // NOTE: renders a table like
        //     | 1  2  3  4 ... 12 13
        // ----|------------   ------
        //  a' | T  T  T  F
        // bar | F  T  F  F
        // ----|------------   ------
        // o @a | T  F  T  F

        // section the row-producing defs by kind, with a display name each
        let mut debug_rows: Vec<(String, &Vec<Value>)> = Vec::new();
        let mut output_rows: Vec<(String, &Vec<Value>)> = Vec::new();
        for (function, kind) in &self.defs {
            let Some(row) = self.rows.get(function) else {
                continue;
            };
            match kind {
                DefKind::Debug => debug_rows.push((function.clone(), row)),
                DefKind::Output(label) => {
                    output_rows.push((format!("{function} @{label}"), row))
                }
                DefKind::Hidden => {}
            }
        }
        debug_rows.sort_by(|a, b| a.0.cmp(&b.0));
        output_rows.sort_by(|a, b| a.0.cmp(&b.0));

        // shared name-column width so both sections align (display width,
        // so CJK names measure 2 columns per char)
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
    use crate::test_util::{app, def, lit, odef, tdef, var};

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
    fn zero_true_output_defs_is_an_error() {
        let defs = vec![def("a", &["x"], lit(true)), odef("o", "o", "x", lit(false))];
        let table = table_of(defs, "ab");
        match table.output_word() {
            Err(EvalError::NoOutputPhoneme { pos: 0 }) => {}
            other => panic!("expected NoOutputPhoneme at pos 0, got {other:?}"),
        }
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
            Err(EvalError::AmbiguousOutputPhoneme { pos: 0, labels }) => {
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
        // neither true nor false there -> no output phoneme
        let defs = vec![odef("o", "o", "x", app("P", vec![var("x")]))];
        let table = table_of(defs, "a");
        assert!(matches!(
            table.output_word(),
            Err(EvalError::NoOutputPhoneme { pos: 0 })
        ));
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
        assert!(matches!(
            table.output_word(),
            Err(EvalError::NoOutputPhoneme { pos: 0 })
        ));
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

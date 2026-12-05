use std::collections::{HashMap, HashSet};

use crate::eval::{CacheKey, EvalError, StringModel, Value};
use crate::parser::{DefKind, Program};

/// column width of the printed table
const COL_WIDTH: usize = 3;

/// render `s` centered in `COL_WIDTH` columns
fn center(s: &str) -> String {
    let pad = COL_WIDTH.saturating_sub(s.chars().count());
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
        // NOTE: prints a table like
        //     | 1  2  3  4 ... 12 13
        // ----|------------   ------
        //  a' | T  T  T  F
        // bar | F  T  F  F

        let max_name_len = self
            .rows
            .keys()
            .fold(0, |acc, name| acc.max(name.chars().count()));

        // print header of domain elements
        println!(
            "{} |{}",
            " ".repeat(max_name_len),
            (1..=self.num_columns)
                .map(|i| center(&i.to_string()))
                .collect::<String>()
        );

        // separator of hyphens
        println!(
            "{}|{}",
            "-".repeat(max_name_len + 1),
            "-".repeat(COL_WIDTH * self.num_columns)
        );

        // print each row
        let mut names: Vec<&String> = self.rows.keys().collect();
        names.sort();
        for name in names {
            print!("{name:>max_name_len$} |");
            for value in &self.rows[name] {
                print!("{}", center(&value.to_string()));
            }
            println!();
        }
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
        let defs = vec![odef("o", "o", "x", app("p", vec![var("x")]))];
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
}

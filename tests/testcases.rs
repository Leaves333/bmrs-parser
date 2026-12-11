//! End-to-end test of the testcase runner: lex -> parse -> eval -> output word,
//! checked against every row of a CSV testcase file.

use std::collections::HashMap;

use bmrs_parser::{
    eval,
    eval::{CacheKey, StringModel, Value, eval_program},
    lexer, parser,
    report::Table,
    testcases::{self, TestCase},
};

fn fixture(name: &str) -> String {
    let path = format!("{}/tests/{}", env!("CARGO_MANIFEST_DIR"), name);
    std::fs::read_to_string(path).expect("fixture not found")
}

/// Mirrors `main.rs`'s `run_case`: the library route one testcase takes.
fn run_case(program: &parser::Program, case: &TestCase) -> Result<Vec<String>, eval::EvalError> {
    let model = StringModel::new(&case.input);
    let results: HashMap<CacheKey, Value> = eval_program(program, &model)?;
    Table::new(program, &model, &results).output_word()
}

#[test]
fn isl_program_models_its_testcases() {
    let toks = lexer::tokenize(&fixture("isl.bmrs")).expect("lex error");
    let prog = parser::Parser::new(toks).parse().expect("parse error");

    let cases = testcases::parse_cases(&fixture("isl.cases.csv")).expect("valid testcase file");
    assert_eq!(cases.len(), 5);

    for case in &cases {
        let actual = run_case(&prog, case).expect("valid output").concat();
        assert_eq!(actual, case.expected, "case {case} failed");
    }
}

/// phonological-process fixtures: (program stem, expected case count)
const PROCESS_FIXTURES: &[(&str, usize)] = &[
    ("fusion", 7),
    ("finaldel", 5),
    ("epenth", 5),
    ("harmony", 9),
    ("dissim", 5),
];

#[test]
fn phonological_processes_are_modeled() {
    for (stem, expected_count) in PROCESS_FIXTURES {
        let toks = lexer::tokenize(&fixture(&format!("{stem}.bmrs"))).expect("lex error");
        let prog = parser::Parser::new(toks).parse().expect("parse error");

        let cases = testcases::parse_cases(&fixture(&format!("{stem}.cases.csv")))
            .expect("valid testcase file");
        assert_eq!(cases.len(), *expected_count, "{stem} case count");

        for case in &cases {
            let actual = run_case(&prog, case).expect("valid output").concat();
            assert_eq!(actual, case.expected, "{stem} case {case} failed");
        }
    }
}

#[test]
fn failing_case_is_detected() {
    let toks = lexer::tokenize(&fixture("isl.bmrs")).expect("lex error");
    let prog = parser::Parser::new(toks).parse().expect("parse error");

    // "baab" maps to "bbab" in the isl variant, so this expectation is wrong
    let cases = testcases::parse_cases("baab, bbb\n").expect("valid testcase file");
    let actual = run_case(&prog, &cases[0]).expect("valid output").concat();
    assert_ne!(actual, cases[0].expected);
}

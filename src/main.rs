use clap::Parser;
use std::{fs::read, path::PathBuf, process::exit};

use bmrs_parser::{
    eval, lexer, parser,
    report::Table,
    testcases::{self, TestCase},
};

/// Evaluate a BMRS program on a single input word, or check it against a
/// file of testcases (`--cases`).
#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Args {
    /// path to the BMRS program source
    source: PathBuf,
    /// a single input word to run the program on
    input: Option<String>,
    /// csv file of testcases, with two entries per row: `input,output`
    #[arg(long, conflicts_with = "input")]
    cases: Option<PathBuf>,
}

fn main() {
    let args = Args::parse();

    let bytes = read(&args.source).expect("error while reading program file!");
    let program_source =
        String::from_utf8(bytes).expect("invalid UTF-8 formatting in program text");

    // println!("program source:\n{program_source}");

    let tokens = lexer::tokenize(&program_source)
        .unwrap_or_else(|e| panic!("invalid program: encountered lexing error\n{e:?}"));

    let program = parser::Parser::new(tokens)
        .parse()
        .unwrap_or_else(|e| panic!("invalid program: encountered parsing error\n{e:?}"));

    if let Some(path) = &args.cases {
        run_testcases(&program, path);
    } else {
        let input = args
            .input
            .expect("clap guarantees one of `input` or `--cases`");
        run_single(&program, &args.source, &input);
    }
}

fn run_single(program: &parser::Program, source: &std::path::Path, input: &str) {
    println!(
        "running program with source:{} input:{}\n",
        source.display(),
        input,
    );

    let model = eval::StringModel::new(input);
    let results = eval::eval_program(program, &model)
        .unwrap_or_else(|e| panic!("invalid program: encountered runtime error\n{e:?}"));

    let table = Table::new(program, &model, &results);
    table.print();

    println!();

    // the truth table always prints, even if the output word is invalid
    match table.output_word() {
        Ok(word) => println!("output word: {}", word.concat()),
        Err(e) => {
            eprintln!("error: {e}");
            exit(1);
        }
    }
}

fn run_testcases(program: &parser::Program, path: &std::path::Path) {
    let bytes = read(path).unwrap_or_else(|e| panic!("error while reading testcase file: {e}"));
    let text = String::from_utf8(bytes).expect("invalid UTF-8 formatting in testcase file");

    let cases = testcases::parse_cases(&text)
        .unwrap_or_else(|e| panic!("invalid testcase file {path:?}: {e}"));

    if cases.is_empty() {
        panic!("invalid testcase file {path:?}: no testcases found");
    }

    println!(
        "running {} testcases from {}\n",
        cases.len(),
        path.display()
    );

    let mut passed = 0;
    for case in &cases {
        match run_case(program, case) {
            Ok(actual) if actual.concat() == case.expected => {
                passed += 1;
                println!("PASS  {case}");
            }
            Ok(actual) => println!(
                "FAIL  {}\n      expected: {}\n      got:      {}",
                case,
                case.expected,
                actual.concat(),
            ),
            Err(e) => println!("FAIL  {}\n      runtime error: {e}", case),
        }
    }

    println!("\n{}/{} passed", passed, cases.len());
    if passed < cases.len() {
        exit(1);
    }
}

fn run_case(program: &parser::Program, case: &TestCase) -> Result<Vec<String>, eval::EvalError> {
    let model = eval::StringModel::new(&case.input);
    let results = eval::eval_program(program, &model)?;
    Table::new(program, &model, &results).output_word()
}

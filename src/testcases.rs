//! Test-case files: CSV files with two entries per row, `input,output`,
//! used to check whether a BMRS program models a process.

use std::fmt;

/// A single testcase: an input word and the expected output word.
/// The expected output is matched as a plain string — phonemes are
/// assumed to be one char each, so labels concatenate unambiguously.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestCase {
    pub input: String,
    pub expected: String,
}

impl fmt::Display for TestCase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} -> {}", self.input, self.expected)
    }
}

/// parses a testcase file, each line should be `input,output`.
/// blank lines and lines starting with `#` are skipped.
/// fields are trimmed.
pub fn parse_cases(text: &str) -> Result<Vec<TestCase>, String> {
    let mut cases = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        let mut fields = line.split(',');
        let input = fields
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("line {}: missing input field", i + 1))?;
        let output = fields
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("line {}: missing output field", i + 1))?;
        if fields.next().is_some() {
            return Err(format!(
                "line {}: too many fields, expected exactly two (input,output)",
                i + 1
            ));
        }

        // phonemes are assumed to be one char each, so any whitespace in the
        // output field is a readability affordance: strip it and match directly
        let expected: String = output.split_whitespace().collect();

        cases.push(TestCase {
            input: input.to_string(),
            expected,
        });
    }
    Ok(cases)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_simple_rows() {
        let cases = parse_cases("ab, ab\nbba,aa\n").expect("valid cases");
        assert_eq!(
            cases,
            vec![
                TestCase {
                    input: "ab".into(),
                    expected: "ab".into(),
                },
                TestCase {
                    input: "bba".into(),
                    expected: "aa".into(),
                },
            ]
        );
    }

    #[test]
    fn whitespace_in_output_field_is_stripped() {
        let cases = parse_cases("abca, a b b a\n").expect("valid cases");
        assert_eq!(cases[0].expected, "abba");
    }

    #[test]
    fn skips_blank_and_comment_lines() {
        let cases =
            parse_cases("# comment\n\nab,a\n   \n# another\nba,b\n").expect("valid cases");
        assert_eq!(cases.len(), 2);
        assert_eq!(cases[0].input, "ab");
        assert_eq!(cases[1].input, "ba");
    }

    #[test]
    fn rejects_missing_output_field() {
        let err = parse_cases("ab\n").expect_err("missing output");
        assert!(err.contains("line 1"), "{err}");
        assert!(err.contains("missing output field"), "{err}");
    }

    #[test]
    fn rejects_missing_input_field() {
        let err = parse_cases(",a\n").expect_err("missing input");
        assert!(err.contains("line 1"), "{err}");
        assert!(err.contains("missing input field"), "{err}");
    }

    #[test]
    fn rejects_too_many_fields() {
        let err = parse_cases("ab,a,extra\n").expect_err("too many fields");
        assert!(err.contains("line 1"), "{err}");
        assert!(err.contains("too many fields"), "{err}");
    }

    #[test]
    fn rejects_empty_output() {
        let err = parse_cases("ab,   \n").expect_err("empty output");
        assert!(err.contains("missing output field"), "{err}");
    }

    #[test]
    fn empty_file_yields_no_cases() {
        assert_eq!(
            parse_cases("# only comments\n\n").expect("no cases"),
            vec![]
        );
    }
}

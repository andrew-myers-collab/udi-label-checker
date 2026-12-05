// CLI tests for the Round 1 features: escaped HRI, quoted values, --expired-before, and the rules command.

use std::collections::BTreeMap;
use std::process::{Command, Output};

const EXTRA: &str = "samples/labels_extra.lbl";

// Expected rule IDs per extra record (--ref-year 2026 --allow-restricted), without and with --expired-before 2028-12-01.
const EXPECTED: [(&str, &[&str], &[&str]); 6] = [
    ("DEMO-XTR-001", &[], &["LBL007"]),
    ("DEMO-XTR-002", &["UDI001"], &["UDI001"]),
    ("DEMO-XTR-003", &[], &[]),
    ("DEMO-XTR-004", &["HIB001"], &["HIB001"]),
    ("DEMO-XTR-005", &[], &["LBL007"]),
    ("DEMO-XTR-006", &[], &[]),
];

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_udicheck")).args(args).output().expect("run udicheck")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

// Rule IDs per label from text output lines "ID: RULE severity: message".
fn rules_by_label(text: &str) -> BTreeMap<String, Vec<String>> {
    let mut got: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for line in text.lines() {
        if let Some((id, rest)) = line.split_once(": ") {
            got.entry(id.to_string()).or_default().push(rest.split(' ').next().unwrap_or("").to_string());
        }
    }
    got
}

// Write a temporary .lbl file, run check on it, and remove it.
fn check_text(name: &str, text: &str, extra: &[&str]) -> Output {
    let path = std::env::temp_dir().join(format!("udicheck-{name}-{}.lbl", std::process::id()));
    std::fs::write(&path, text).unwrap();
    let mut args = vec!["check", "--ref-year", "2026", "--allow-restricted"];
    args.extend_from_slice(extra);
    args.push(path.to_str().unwrap());
    let o = run(&args);
    std::fs::remove_file(&path).ok();
    o
}

#[test]
fn extra_samples_give_expected_rules() {
    let o = run(&["check", "--ref-year", "2026", "--allow-restricted", EXTRA]);
    let text = stdout(&o);
    let mut got = rules_by_label(&text);
    for (id, want, _) in EXPECTED {
        assert_eq!(got.remove(id).unwrap_or_default(), want, "{id}\n{text}");
    }
    assert!(got.is_empty(), "unexpected labels: {got:?}");
    assert!(text.ends_with("6 label(s), 2 error(s), 0 warning(s)\n"), "{text}");
    assert_eq!(o.status.code(), Some(1));
}

#[test]
fn extra_samples_with_expired_before() {
    let o = run(&["check", "--ref-year", "2026", "--allow-restricted", "--expired-before", "2028-12-01", EXTRA]);
    let text = stdout(&o);
    let mut got = rules_by_label(&text);
    for (id, _, want) in EXPECTED {
        assert_eq!(got.remove(id).unwrap_or_default(), want, "{id}\n{text}");
    }
    assert!(got.is_empty(), "unexpected labels: {got:?}");
    assert!(text.contains("DEMO-XTR-001: LBL007 warning: encoded expiry 2028-11-30 is before 2028-12-01\n"), "{text}");
    assert!(text.contains("DEMO-XTR-005: LBL007 warning: encoded expiry 2028-11-30 is before 2028-12-01\n"), "{text}");
    assert!(text.ends_with("6 label(s), 2 error(s), 2 warning(s)\n"), "{text}");
    assert_eq!(o.status.code(), Some(1));
}

// 1.1: escaped HRI.

#[test]
fn escape_bad_escape_message() {
    let o = run(&["check", "--ref-year", "2026", "--allow-restricted", EXTRA]);
    assert!(stdout(&o).contains("DEMO-XTR-002: UDI001 error: bad escape at position 26\n"), "{}", stdout(&o));
}

#[test]
fn escape_hri_and_aidc_round_trip() {
    let payload = "]d2010200000000001510A(10)B<GS>21SN1";
    let h = run(&["hri", payload]);
    let hri = stdout(&h).trim_end().to_string();
    assert_eq!(hri, r"(01)02000000000015(10)A\(10\)B(21)SN1");
    assert_eq!(h.status.code(), Some(0));
    let a = run(&["aidc", hri.as_str()]);
    assert_eq!(stdout(&a).trim_end(), payload);
    assert_eq!(a.status.code(), Some(0));
}

#[test]
fn escape_in_parse_input() {
    let o = run(&["parse", "--ref-year", "2026", r"(01)02000000000015(10)A\\B"]);
    assert!(stdout(&o).contains(r"10 LOT: (10)A\B"), "{}", stdout(&o));
    let o = run(&["parse", "--ref-year", "2026", r"(01)02000000000015(10)A\B"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stdout(&o).contains("UDI001 error: bad escape at position 23"), "{}", stdout(&o));
}

// 1.2: quoted values.

#[test]
fn quoted_space_check_character() {
    let o = run(&["check", "--ref-year", "2026", "--allow-restricted", EXTRA]);
    let text = stdout(&o);
    assert!(!text.contains("DEMO-XTR-003:"), "{text}");
    assert!(text.contains("DEMO-XTR-004: HIB001 error: check character is '0', expected ' '\n"), "{text}");
}

#[test]
fn quoted_missing_close_quote_exits_2() {
    let o = check_text("open-quote", "[label X]\n# c\nprinted_lot = \"ABC\n", &[]);
    assert_eq!(o.status.code(), Some(2));
    assert!(stderr(&o).contains("line 3: missing closing quote"), "{}", stderr(&o));
}

// 1.3: --expired-before.

#[test]
fn expired_option_absent_gives_no_lbl007() {
    for file in ["samples/labels.lbl", EXTRA] {
        let o = run(&["check", "--ref-year", "2026", "--allow-restricted", file]);
        assert!(!stdout(&o).contains("LBL007"), "{file}");
        let o = run(&["check", "--format", "json", "--ref-year", "2026", "--allow-restricted", file]);
        assert!(!stdout(&o).contains("LBL007"), "{file}");
    }
}

#[test]
fn expired_same_day_does_not_fire() {
    let o = run(&["check", "--ref-year", "2026", "--allow-restricted", "--expired-before", "2028-11-30", EXTRA]);
    assert!(!stdout(&o).contains("LBL007"), "{}", stdout(&o));
}

#[test]
fn expired_bad_date_exits_2() {
    for bad in ["2028-02-30", "28-12-01", "2028/12/01", ""] {
        let o = run(&["check", "--expired-before", bad, EXTRA]);
        assert_eq!(o.status.code(), Some(2), "{bad}");
        assert!(stderr(&o).contains("bad --expired-before"), "{bad}: {}", stderr(&o));
    }
    assert_eq!(run(&["check", EXTRA, "--expired-before"]).status.code(), Some(2));
}

#[test]
fn expired_in_json_is_a_warning() {
    let o = run(&["check", "--format", "json", "--ref-year", "2026", "--allow-restricted", "--expired-before", "2028-12-01", EXTRA]);
    let j = stdout(&o);
    assert!(j.contains("{\"rule\":\"LBL007\",\"severity\":\"warning\",\"message\":\"encoded expiry 2028-11-30 is before 2028-12-01\"}"), "{j}");
    assert!(j.trim_end().ends_with("\"summary\":{\"labels\":6,\"errors\":2,\"warnings\":2}}"), "{j}");
}

// 1.4: rules command.

// (ID, severity, source) of each row in the README Rules table.
fn readme_rules() -> Vec<(String, String, String)> {
    // Git on Windows can check out CRLF line ends.
    let text = std::fs::read_to_string("README.md").unwrap().replace("\r\n", "\n");
    let section = text.split("\n## Rules\n").nth(1).unwrap().split("\n## ").next().unwrap();
    section
        .lines()
        .filter_map(|l| {
            let cells: Vec<&str> = l.split('|').map(str::trim).collect();
            // "| ID | Severity | Fires when | Source |" splits into 6 cells.
            let id = cells.get(1)?;
            if cells.len() != 6 || id.len() != 6 || !id.ends_with(|c: char| c.is_ascii_digit()) {
                return None;
            }
            Some((id.to_string(), cells[2].to_string(), cells[4].to_string()))
        })
        .collect()
}

#[test]
fn rules_match_readme_table() {
    let o = run(&["rules"]);
    assert_eq!(o.status.code(), Some(0));
    let text = stdout(&o);
    let got: Vec<(String, String, String)> = text
        .lines()
        .map(|l| {
            let mut p = l.splitn(3, ' ');
            let mut next = || p.next().unwrap_or("").to_string();
            (next(), next(), next())
        })
        .collect();
    let want = readme_rules();
    assert_eq!(want.len(), 25);
    assert_eq!(got, want);
}

#[test]
fn rules_json_parses() {
    let text = stdout(&run(&["rules"]));
    let o = run(&["rules", "--json"]);
    assert_eq!(o.status.code(), Some(0));
    // Rebuild the JSON from the text lines; the shape must match exactly.
    let items: Vec<String> = text
        .lines()
        .map(|l| {
            let p: Vec<&str> = l.splitn(3, ' ').collect();
            assert!(!l.contains('"') && !l.contains('\\'), "{l}");
            format!("{{\"id\":\"{}\",\"severity\":\"{}\",\"source\":\"{}\"}}", p[0], p[1], p[2])
        })
        .collect();
    assert_eq!(stdout(&o), format!("{{\"rules\":[{}]}}\n", items.join(",")));
    assert_eq!(run(&["rules", "extra"]).status.code(), Some(2));
}

#[test]
fn demo_has_round_1_lines_at_the_end() {
    let o = run(&["demo"]);
    let text = stdout(&o);
    assert_eq!(o.status.code(), Some(0));
    let old_end = text.find("18 label(s), 13 error(s), 1 warning(s)\n").unwrap();
    let tail = &text[old_end..];
    assert!(tail.contains(r"(01)02000000000015(10)DEMO\(10\)LOT(21)DEMO-SN-0001"), "{text}");
    assert!(tail.contains("DEMO-XTR-005: LBL007 warning: encoded expiry 2028-11-30 is before 2028-12-01"), "{text}");
    assert!(tail.trim_end().ends_with("LBL007 warning GS1 GSCN 21-040 (day 00); FDA v1.4"), "{text}");
}

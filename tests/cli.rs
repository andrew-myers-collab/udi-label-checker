// CLI tests: run the udicheck binary and check output and exit codes.

use std::collections::BTreeMap;
use std::process::{Command, Output};

const SAMPLES: &str = "samples/labels.lbl";

// Expected rule IDs per sample record (checked with --ref-year 2026 --allow-restricted).
const EXPECTED: [(&str, &[&str]); 18] = [
    ("DEMO-LBL-001", &[]),
    ("DEMO-LBL-002", &["UDI004"]),
    ("DEMO-LBL-003", &["UDI005"]),
    ("DEMO-LBL-004", &["UDI006"]),
    ("DEMO-LBL-005", &["UDI006"]),
    ("DEMO-LBL-006", &["LBL001"]),
    ("DEMO-LBL-007", &["UDI008"]),
    ("DEMO-LBL-008", &["LBL003"]),
    ("DEMO-LBL-009", &["UDI010"]),
    ("DEMO-LBL-010", &["UDI011"]),
    ("DEMO-LBL-011", &[]),
    ("DEMO-LBL-012", &["UDI012"]),
    ("DEMO-LBL-013", &[]),
    ("DEMO-LBL-014", &["HIB001"]),
    ("DEMO-LBL-015", &["LBL002"]),
    ("DEMO-LBL-016", &[]),
    ("DEMO-LBL-017", &["ICB001"]),
    ("DEMO-LBL-018", &["UDI005"]),
];

const HRI_001: &str = "(01)02000000000015(17)281130(10)DEMO-LOT-1001(21)DEMO-SN-0001";

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_udicheck")).args(args).output().expect("run udicheck")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn samples_give_expected_rules() {
    let o = run(&["check", "--ref-year", "2026", "--allow-restricted", SAMPLES]);
    let text = stdout(&o);
    let mut got: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for line in text.lines() {
        // "DEMO-LBL-002: UDI004 error: message"
        if let Some((id, rest)) = line.split_once(": ") {
            let rule = rest.split(' ').next().unwrap_or("").to_string();
            got.entry(id.to_string()).or_default().push(rule);
        }
    }
    for (id, want) in EXPECTED {
        let have = got.remove(id).unwrap_or_default();
        assert_eq!(have, want, "{id}\n{text}");
    }
    assert!(got.is_empty(), "unexpected labels: {got:?}");
    assert!(text.ends_with("18 label(s), 13 error(s), 1 warning(s)\n"), "{text}");
    assert_eq!(o.status.code(), Some(1));
}

#[test]
fn exit_0_when_no_errors() {
    let o = run(&["parse", "--aidc", "--ref-year", "2026", "+A999DEMO10010/$$3281130DEMOLOT1001/SDEMOSN0001T"]);
    assert_eq!(o.status.code(), Some(0), "{}", stdout(&o));
    // A restricted GTIN is only a warning, so the exit code stays 0.
    let o = run(&["parse", "--ref-year", "2026", HRI_001]);
    assert_eq!(o.status.code(), Some(0));
    assert!(stdout(&o).contains("UDI013 warning"));
}

#[test]
fn exit_1_when_errors() {
    let o = run(&["parse", "(01)02000000000016"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stdout(&o).contains("UDI004 error"));
}

#[test]
fn exit_2_for_usage_and_file_errors() {
    assert_eq!(run(&["check"]).status.code(), Some(2));
    assert_eq!(run(&["check", "no-such-file.lbl"]).status.code(), Some(2));
    assert_eq!(run(&["parse", "--format", "x", "y"]).status.code(), Some(2));
    let path = std::env::temp_dir().join(format!("udicheck-bad-key-{}.lbl", std::process::id()));
    std::fs::write(&path, "[label X]\ncolour = red\n").unwrap();
    let o = run(&["check", path.to_str().unwrap()]);
    std::fs::remove_file(&path).ok();
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("unknown key"));
}

#[test]
fn json_shape() {
    let o = run(&["check", "--format", "json", "--ref-year", "2026", "--allow-restricted", SAMPLES]);
    let j = stdout(&o);
    assert!(j.starts_with("{\"labels\":[{\"id\":\"DEMO-LBL-001\",\"agency\":\"gs1\",\"valid\":true,\"elements\":[{\"ai\":\"01\",\"name\":\"GTIN\",\"value\":\"02000000000015\",\"text\":\"(01)02000000000015\"}"), "{j}");
    assert!(j.contains("{\"id\":\"DEMO-LBL-002\",\"agency\":\"gs1\",\"valid\":false,"));
    assert!(j.contains("\"findings\":[{\"rule\":\"UDI004\",\"severity\":\"error\",\"message\":"));
    assert!(j.contains("{\"ai\":\"$$3\",\"name\":\"EXPIRY + LOT\",\"value\":\"281130DEMOLOT1001\""));
    assert!(j.contains("{\"ai\":\"=>\",\"name\":\"EXPIRY\",\"value\":\"028334\",\"text\":\"2028-11-29\"}"));
    assert!(j.trim_end().ends_with("\"summary\":{\"labels\":18,\"errors\":13,\"warnings\":1}}"), "{j}");
    assert_eq!(j.matches('{').count(), j.matches('}').count());
}

#[test]
fn hri_of_aidc_round_trip_record_001() {
    let a = run(&["aidc", HRI_001]);
    assert_eq!(a.status.code(), Some(0));
    let payload = stdout(&a).trim_end().to_string();
    assert_eq!(payload, "]d201020000000000151728113010DEMO-LOT-1001<GS>21DEMO-SN-0001");
    let h = run(&["hri", payload.as_str()]);
    assert_eq!(stdout(&h).trim_end(), HRI_001);
    assert_eq!(h.status.code(), Some(0));
}

#[test]
fn aidc_and_hri_are_gs1_only() {
    let o = run(&["aidc", "+A999DEMO10010/$$3281130DEMOLOT1001/SDEMOSN0001T"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("GS1 only"));
    assert_eq!(run(&["hri", "=/A9999DEMO10T0001"]).status.code(), Some(2));
}

#[test]
fn demo_runs_and_exits_0() {
    let o = run(&["demo"]);
    let text = stdout(&o);
    assert_eq!(o.status.code(), Some(0));
    assert!(text.contains("DEMO-LBL-002: UDI004 error: "), "{text}");
    assert!(text.contains("18 label(s), 13 error(s), 1 warning(s)"));
    assert!(text.contains("agency: iccbba"));
}

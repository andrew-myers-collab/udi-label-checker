// Shared types, date helpers, and small checks used by all three agencies.

#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    pub ai: String,
    pub value: String,
    pub pos: usize,
}

// Every rule in README table order: (ID, severity, source).
pub static RULES: [(&str, &str, &str); 25] = [
    ("UDI001", "error", "FDA UDI formats v1.4"),
    ("UDI002", "error", "GS1 GenSpecs R26.0"),
    ("UDI003", "error", "21 CFR 830.20"),
    ("UDI004", "error", "GS1 GenSpecs R26.0"),
    ("UDI005", "error", "GS1 GenSpecs 7.12; FDA v1.4"),
    ("UDI006", "error", "GS1 GenSpecs 7.11; FDA v1.4"),
    ("UDI007", "warning", "GS1 GenSpecs R26.0"),
    ("UDI008", "error", "21 CFR 801.40"),
    ("UDI009", "warning", "GS1 GenSpecs R26.0"),
    ("UDI010", "error", "GS1 GenSpecs R26.0"),
    ("UDI011", "warning", "GS1 GenSpecs R26.0; ICCBBA ST-011"),
    ("UDI012", "error", "GS1 GenSpecs R26.0"),
    ("UDI013", "warning", "GS1 GenSpecs R26.0"),
    ("HIB001", "error", "ANSI/HIBC 2.5 Appendix B"),
    ("HIB002", "error", "ANSI/HIBC 2.6; FDA v1.4"),
    ("HIB003", "warning", "FDA v1.4"),
    ("ICB001", "error", "FDA v1.4; ICCBBA ST-011"),
    ("ICB002", "error", "FDA v1.4"),
    ("LBL001", "error", "21 CFR 801.18"),
    ("LBL002", "error", "21 CFR 801.18"),
    ("LBL003", "error", "21 CFR 801.40(b)"),
    ("LBL004", "warning", "21 CFR 801.40(b)"),
    ("LBL005", "error", "21 CFR 801.40"),
    ("LBL006", "error", "21 CFR 801.40(a)"),
    ("LBL007", "warning", "GS1 GSCN 21-040 (day 00); FDA v1.4"),
];

#[derive(Clone, Debug)]
pub struct Finding {
    pub rule: &'static str,
    pub message: String,
}

impl Finding {
    pub fn new(rule: &'static str, message: impl Into<String>) -> Finding {
        Finding { rule, message: message.into() }
    }

    pub fn severity(&self) -> &'static str {
        RULES.iter().find(|r| r.0 == self.rule).map_or("error", |r| r.1)
    }

    pub fn is_error(&self) -> bool {
        self.severity() == "error"
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Agency {
    Gs1,
    Hibcc,
    Iccbba,
}

impl Agency {
    pub fn name(self) -> &'static str {
        match self {
            Agency::Gs1 => "gs1",
            Agency::Hibcc => "hibcc",
            Agency::Iccbba => "iccbba",
        }
    }

    pub fn from_name(s: &str) -> Option<Agency> {
        match s {
            "gs1" => Some(Agency::Gs1),
            "hibcc" => Some(Agency::Hibcc),
            "iccbba" => Some(Agency::Iccbba),
            _ => None,
        }
    }

    // Detect the agency from the first characters. No guess when this fails.
    pub fn detect(s: &str) -> Option<Agency> {
        let s = s.trim_start();
        if s.starts_with('(') || s.starts_with("]d2") || s.starts_with("<FNC1>") {
            Some(Agency::Gs1)
        } else if s.starts_with('+') {
            Some(Agency::Hibcc)
        } else if s.starts_with('=') || s.starts_with('&') {
            Some(Agency::Iccbba)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Opts {
    pub ref_year: i32,
    pub allow_restricted: bool,
}

// A calendar date. Day 0 means "month only".
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Date {
    pub y: i32,
    pub m: u32,
    pub d: u32,
}

impl Date {
    pub fn iso(&self) -> String {
        if self.d == 0 {
            format!("{:04}-{:02}", self.y, self.m)
        } else {
            format!("{:04}-{:02}-{:02}", self.y, self.m, self.d)
        }
    }
}

// Label-relevant values found in a UDI. The outer Option says "element present";
// the inner Option for dates says "date is real".
#[derive(Clone, Debug, Default)]
pub struct Fields {
    pub expiry: Option<Option<Date>>,
    pub mfg: Option<Option<Date>>,
    pub lot: Option<String>,
    pub serial: Option<String>,
}

// The result of reading one UDI text form.
#[derive(Debug, Default)]
pub struct Analysis {
    pub elements: Vec<Element>,
    // Findings about this text form only (GS1 plain text or payload syntax).
    pub parse: Vec<Finding>,
    // Findings about the data content.
    pub content: Vec<Finding>,
    pub fields: Fields,
    // True when all elements were read.
    pub ok: bool,
}

// Keep the first value when an element repeats.
pub fn set_first<T>(slot: &mut Option<T>, v: T) {
    if slot.is_none() {
        *slot = Some(v);
    }
}

// Parse a string of ASCII digits.
pub fn num(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

pub fn upper_alnum(c: char) -> bool {
    c.is_ascii_uppercase() || c.is_ascii_digit()
}

// Describe a lot or serial problem, or return None when the value is good.
pub fn bad_text(v: &str, max: usize, ok: fn(char) -> bool) -> Option<String> {
    let n = v.chars().count();
    if n > max {
        return Some(format!("'{v}' has {n} characters, maximum {max}"));
    }
    v.chars().find(|c| !ok(*c)).map(|c| format!("'{v}' has the bad character '{c}'"))
}

// Report each identifier that appears more than once (UDI012).
pub fn dup_check(els: &[Element], out: &mut Vec<Finding>) {
    let mut seen: Vec<&str> = Vec::new();
    for (k, e) in els.iter().enumerate() {
        let ai = e.ai.as_str();
        if els[..k].iter().any(|p| p.ai == ai) && !seen.contains(&ai) {
            seen.push(ai);
            out.push(Finding::new("UDI012", format!("{ai} appears more than once")));
        }
    }
}

pub fn is_leap(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

pub fn days_in_month(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(y) => 29,
        2 => 28,
        _ => 0,
    }
}

// Make a real date. Day 0 is accepted only when day0_ok is true.
pub fn make_date(y: i32, m: u32, d: u32, day0_ok: bool) -> Option<Date> {
    if !(1..=12).contains(&m) {
        return None;
    }
    if d == 0 {
        return day0_ok.then_some(Date { y, m, d });
    }
    if d > days_in_month(y, m) {
        return None;
    }
    Some(Date { y, m, d })
}

// Day of year (1..365 or 366) to a date.
pub fn from_julian(y: i32, jjj: u32) -> Option<Date> {
    let len = if is_leap(y) { 366 } else { 365 };
    if !(1..=len).contains(&jjj) {
        return None;
    }
    let mut left = jjj;
    for m in 1..=12 {
        let dim = days_in_month(y, m);
        if left <= dim {
            return Some(Date { y, m, d: left });
        }
        left -= dim;
    }
    None
}

// GS1 century rule (General Specifications 7.12).
pub fn gs1_year(yy: i32, ref_year: i32) -> i32 {
    let century = ref_year - ref_year % 100;
    let d = yy - ref_year % 100;
    if (51..=99).contains(&d) {
        century - 100 + yy
    } else if (-99..=-50).contains(&d) {
        century + 100 + yy
    } else {
        century + yy
    }
}

// Strict YYYY-MM-DD.
pub fn parse_iso(s: &str) -> Option<Date> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let y = num(&s[0..4])? as i32;
    make_date(y, num(&s[5..7])?, num(&s[8..10])?, false)
}

// A month-only encoded date compares year and month only.
pub fn same_date(printed: Date, encoded: Date) -> bool {
    printed.y == encoded.y && printed.m == encoded.m && (encoded.d == 0 || printed.d == encoded.d)
}

pub fn json_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // Century rule: d = YY - (ref_year mod 100).
    #[test]
    fn century_same_century() { assert_eq!(gs1_year(28, 2026), 2028); }
    #[test]
    fn century_d_50_stays() { assert_eq!(gs1_year(76, 2026), 2076); }
    #[test]
    fn century_d_51_previous() { assert_eq!(gs1_year(77, 2026), 1977); }
    #[test]
    fn century_d_minus_50_next() { assert_eq!(gs1_year(25, 2075), 2125); }
    #[test]
    fn century_d_minus_49_stays() { assert_eq!(gs1_year(26, 2075), 2026); }
    #[test]
    fn century_wraps_to_2100() { assert_eq!((gs1_year(0, 2075), gs1_year(99, 2000)), (2100, 1999)); }

    #[test]
    fn date_leap_day() { assert!(make_date(2028, 2, 29, false).is_some() && make_date(2000, 2, 29, false).is_some()); }
    #[test]
    fn date_not_leap() { assert!(make_date(2027, 2, 29, false).is_none() && make_date(2100, 2, 29, false).is_none()); }

    #[test]
    fn date_bad_month_and_day() {
        assert!(make_date(2028, 13, 1, false).is_none());
        assert!(make_date(2028, 4, 31, false).is_none());
        assert!(make_date(2028, 0, 1, true).is_none());
    }

    #[test]
    fn date_day_zero_month_only() {
        assert_eq!(make_date(2028, 11, 0, true).map(|d| d.iso()), Some("2028-11".to_string()));
        assert!(make_date(2028, 11, 0, false).is_none());
        assert!(same_date(parse_iso("2028-11-30").unwrap(), make_date(2028, 11, 0, true).unwrap()));
    }

    // Every rule ID in a Finding::new call in the source is in RULES.
    #[test]
    fn rules_table_lists_every_finding() {
        let src = [
            include_str!("common.rs"),
            include_str!("gs1.rs"),
            include_str!("hibcc.rs"),
            include_str!("iccbba.rs"),
            include_str!("label.rs"),
            include_str!("main.rs"),
        ];
        let pat = "Finding::new(\"";
        let mut found = 0;
        for text in src {
            for (k, _) in text.match_indices(pat) {
                let id = &text[k + pat.len()..k + pat.len() + 6];
                assert!(RULES.iter().any(|r| r.0 == id), "{id} is not in RULES");
                found += 1;
            }
        }
        assert!(found > 40, "only {found} calls found");
        let mut ids: Vec<&str> = RULES.iter().map(|r| r.0).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), RULES.len());
    }

    #[test]
    fn rules_table_severity() {
        let warn: Vec<&str> = RULES.iter().filter(|r| r.1 == "warning").map(|r| r.0).collect();
        assert_eq!(warn, ["UDI007", "UDI009", "UDI011", "UDI013", "HIB003", "LBL004", "LBL007"]);
        assert!(RULES.iter().all(|r| r.1 == "warning" || r.1 == "error"));
        // An ID that is not in the table is an error.
        assert_eq!(Finding { rule: "NOPE01", message: String::new() }.severity(), "error");
    }
}

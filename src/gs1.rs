// GS1: plain text "(01)...", payload text "]d2...", check digit, dates, and content rules.

use crate::common::*;

pub struct AiDef {
    pub code: &'static str,
    pub name: &'static str,
    pub fixed: bool,
    pub max: usize,
}

pub static AIS: [AiDef; 7] = [
    AiDef { code: "01", name: "GTIN", fixed: true, max: 14 },
    AiDef { code: "11", name: "PROD DATE", fixed: true, max: 6 },
    AiDef { code: "17", name: "EXPIRY", fixed: true, max: 6 },
    AiDef { code: "10", name: "LOT", fixed: false, max: 20 },
    AiDef { code: "21", name: "SERIAL", fixed: false, max: 20 },
    AiDef { code: "30", name: "VAR. COUNT", fixed: false, max: 8 },
    AiDef { code: "240", name: "ADDITIONAL ID", fixed: false, max: 30 },
];

pub fn ai_def(code: &str) -> Option<&'static AiDef> {
    AIS.iter().find(|a| a.code == code)
}

// GS1 character set 82 (General Specifications 7.11).
pub fn in_set82(c: char) -> bool {
    c.is_ascii_alphanumeric() || "!\"%&'()*+,-./:;<=>?_".contains(c)
}

// Check digit for the given digits: weights 3,1,3,1... from the right.
pub fn check_digit(body: &str) -> Option<u32> {
    let mut sum = 0;
    for (i, c) in body.chars().rev().enumerate() {
        let d = c.to_digit(10)?;
        sum += if i % 2 == 0 { d * 3 } else { d };
    }
    Some((10 - sum % 10) % 10)
}

// YYMMDD with the century rule. Day 00 means month only.
pub fn gs1_date(v: &str, ref_year: i32) -> Option<Date> {
    if v.len() != 6 {
        return None;
    }
    let n = num(v)?;
    make_date(gs1_year((n / 10000) as i32, ref_year), n / 100 % 100, n % 100, true)
}

// One plain-text character: (byte position in the input, character, true when escaped).
type Ch = (usize, char, bool);

// Read "\(", "\)", and "\\" as literal characters. Any other backslash is UDI001.
fn unescape(s: &str) -> Result<Vec<Ch>, Finding> {
    let mut out = Vec::new();
    let mut it = s.char_indices();
    while let Some((p, c)) = it.next() {
        if c != '\\' {
            out.push((p, c, false));
            continue;
        }
        match it.next() {
            Some((_, n @ ('(' | ')' | '\\'))) => out.push((p, n, true)),
            _ => return Err(Finding::new("UDI001", format!("bad escape at position {p}"))),
        }
    }
    Ok(out)
}

// True when character k is the given character and is not escaped.
fn plain_at(t: &[Ch], k: usize, c: char) -> bool {
    t.get(k).is_some_and(|x| x.1 == c && !x.2)
}

// Parse "(01)...(17)..." text. Return the elements or one UDI001 finding.
pub fn parse_hri(s: &str) -> Result<Vec<Element>, Finding> {
    if !s.starts_with('(') {
        return Err(Finding::new("UDI001", "GS1 plain text must start with '(' and an AI"));
    }
    let t = unescape(s)?;
    let mut out = Vec::new();
    let mut i = 0;
    while i < t.len() {
        let close = match (i..t.len()).find(|&k| plain_at(&t, k, ')')) {
            Some(k) => k,
            None => return Err(Finding::new("UDI001", format!("no ')' after position {}", t[i].0))),
        };
        let ai: String = t[i + 1..close].iter().map(|x| x.1).collect();
        if ai_def(&ai).is_none() {
            return Err(Finding::new("UDI001", format!("unknown AI ({ai})")));
        }
        let end = next_ai_start(&t, close + 1);
        let value: String = t[close + 1..end].iter().map(|x| x.1).collect();
        if value.is_empty() {
            return Err(Finding::new("UDI001", format!("empty value for AI ({ai})")));
        }
        out.push(Element { ai, value, pos: t[i].0 });
        i = end;
    }
    Ok(out)
}

// Find the next "(" that opens an AI: "(" + 2 to 4 digits + ")". Escaped characters do not count.
fn next_ai_start(t: &[Ch], from: usize) -> usize {
    (from..t.len())
        .find(|&k| {
            let digits = t[k + 1..].iter().take_while(|x| x.1.is_ascii_digit()).count();
            plain_at(t, k, '(') && (2..=4).contains(&digits) && plain_at(t, k + 1 + digits, ')')
        })
        .unwrap_or(t.len())
}

// Write "(", ")", and "\" in a value as "\(", "\)", and "\\".
fn escape_hri(v: &str) -> String {
    let mut s = String::new();
    for c in v.chars() {
        if matches!(c, '(' | ')' | '\\') {
            s.push('\\');
        }
        s.push(c);
    }
    s
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tok {
    Ch(char),
    Gs,
    Fnc1,
}

// Split payload text into characters, GS (<GS> or byte 0x1D), and <FNC1>.
fn tokens(s: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        if let Some(r) = rest.strip_prefix("<GS>") {
            out.push(Tok::Gs);
            rest = r;
        } else if let Some(r) = rest.strip_prefix("<FNC1>") {
            out.push(Tok::Fnc1);
            rest = r;
        } else {
            out.push(if c == '\u{1d}' { Tok::Gs } else { Tok::Ch(c) });
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

fn text_at(t: &[Tok], i: usize, n: usize) -> String {
    t.iter()
        .skip(i)
        .take(n)
        .map(|k| match k {
            Tok::Ch(c) => *c,
            _ => '\u{1d}',
        })
        .collect()
}

// Parse payload text. Syntax findings go to `parse`; `ok` is false after UDI002.
pub fn parse_aidc(s: &str) -> Analysis {
    let mut a = Analysis::default();
    let t = tokens(s.trim());
    let mut i = 0;
    let mut start_ok = false;
    if t.first() == Some(&Tok::Ch(']')) {
        let id = text_at(&t, 0, 3);
        if id != "]d2" {
            a.parse.push(Finding::new("UDI009", format!("symbology identifier '{id}' is not ]d2")));
        }
        i = t.len().min(3);
        start_ok = true;
    }
    if t.get(i) == Some(&Tok::Fnc1) {
        i += 1;
        start_ok = true;
    }
    if !start_ok {
        a.parse.push(Finding::new("UDI010", "payload has no ]d2 and no leading <FNC1>"));
    }
    while i < t.len() {
        match t[i] {
            Tok::Fnc1 => {
                a.parse.push(Finding::new("UDI010", format!("<FNC1> at payload position {i}; only a leading <FNC1> is allowed")));
                i += 1;
                continue;
            }
            Tok::Gs => {
                let what = if i + 1 == t.len() { "trailing GS" } else { "extra GS" };
                a.parse.push(Finding::new("UDI009", format!("{what} at payload position {i}")));
                i += 1;
                continue;
            }
            Tok::Ch(_) => {}
        }
        let pos = i;
        let Some(def) = ai_def(&text_at(&t, i, 2)).or_else(|| ai_def(&text_at(&t, i, 3))) else {
            a.parse.push(Finding::new("UDI002", format!("unknown AI at payload position {pos}")));
            return a;
        };
        let code = def.code;
        i += code.len();
        let run: Vec<char> = t[i..]
            .iter()
            .map_while(|k| match k {
                Tok::Ch(c) => Some(*c),
                _ => None,
            })
            .collect();
        if def.fixed && run.len() < def.max {
            a.parse.push(Finding::new("UDI002", format!("AI ({code}) value is truncated: {} of {} characters", run.len(), def.max)));
            return a;
        }
        let take = if def.fixed { def.max } else { run.len() };
        if take == 0 {
            a.parse.push(Finding::new("UDI002", format!("empty value for AI ({code})")));
            return a;
        }
        // Lot and serial length is UDI006, checked with the content rules.
        if !def.fixed && code != "10" && code != "21" && take > def.max {
            a.parse.push(Finding::new("UDI002", format!("AI ({code}) value is too long: {take} characters, maximum {}", def.max)));
            return a;
        }
        let value: String = run[..take].iter().collect();
        a.elements.push(Element { ai: code.to_string(), value, pos });
        i += take;
        if t.get(i) == Some(&Tok::Gs) {
            if def.fixed {
                a.parse.push(Finding::new("UDI009", format!("GS after fixed-length AI ({code})")));
            } else if i + 1 == t.len() {
                a.parse.push(Finding::new("UDI009", format!("trailing GS after AI ({code})")));
            }
            i += 1;
        }
    }
    a.ok = true;
    a
}

// Read one GS1 text form and apply the content rules when it parses.
pub fn analyze(s: &str, payload: bool, opts: &Opts) -> Analysis {
    let s = s.trim();
    let payload = payload || s.starts_with(']') || s.starts_with("<FNC1>");
    let mut a = if payload {
        parse_aidc(s)
    } else {
        match parse_hri(s) {
            Ok(elements) => Analysis { elements, ok: true, ..Default::default() },
            Err(f) => Analysis { parse: vec![f], ..Default::default() },
        }
    };
    if a.ok {
        a.fields = check(&a.elements, opts, &mut a.content);
    }
    a
}

// Content rules for GS1 elements. Return the label-relevant fields.
pub fn check(els: &[Element], opts: &Opts, out: &mut Vec<Finding>) -> Fields {
    let mut f = Fields::default();
    match els.iter().position(|e| e.ai == "01") {
        None => out.push(Finding::new("UDI003", "no device identifier (AI 01)")),
        Some(0) => {}
        Some(k) => out.push(Finding::new("UDI011", format!("AI 01 is element {} of {}, not the first", k + 1, els.len()))),
    }
    dup_check(els, out);
    for e in els {
        let (ai, v) = (e.ai.as_str(), e.value.as_str());
        match ai {
            "01" => check_gtin(v, opts.allow_restricted, out),
            "11" | "17" => {
                let d = gs1_date(v, opts.ref_year);
                if d.is_none() {
                    out.push(Finding::new("UDI005", format!("AI ({ai}) value '{v}' is not a real YYMMDD date")));
                }
                set_first(if ai == "17" { &mut f.expiry } else { &mut f.mfg }, d);
            }
            "10" | "21" => {
                if let Some(why) = bad_text(v, 20, in_set82) {
                    out.push(Finding::new("UDI006", format!("AI ({ai}) {why} (GS1: 20, set 82)")));
                }
                set_first(if ai == "10" { &mut f.lot } else { &mut f.serial }, v.to_string());
            }
            _ => out.push(Finding::new("UDI007", format!("AI ({ai}) is not a UDI production identifier"))),
        }
    }
    f
}

fn check_gtin(v: &str, allow_restricted: bool, out: &mut Vec<Finding>) {
    if v.len() != 14 || !v.bytes().all(|b| b.is_ascii_digit()) {
        out.push(Finding::new("UDI004", format!("GTIN '{v}' is not 14 digits")));
        return;
    }
    let Some(expected) = check_digit(&v[..13]) else {
        return;
    };
    let actual = u32::from(v.as_bytes()[13] - b'0');
    if actual != expected {
        out.push(Finding::new("UDI004", format!("GTIN {v} has check digit {actual}, expected {expected}")));
    }
    let r = &v[1..];
    if !allow_restricted && (r.starts_with("02") || r.starts_with('2')) {
        out.push(Finding::new("UDI013", format!("GTIN {v} is in a restricted circulation range")));
    }
}

// Build payload text: ]d2, then elements, <GS> after each variable value that is not last.
pub fn build_aidc(els: &[Element]) -> String {
    let mut s = String::from("]d2");
    for (k, e) in els.iter().enumerate() {
        s.push_str(&e.ai);
        s.push_str(&e.value);
        let fixed = ai_def(&e.ai).is_some_and(|d| d.fixed);
        if !fixed && k + 1 < els.len() {
            s.push_str("<GS>");
        }
    }
    s
}

// Build plain text: AI 01 first, then the other elements in input order. Values are escaped.
pub fn build_hri(els: &[Element]) -> String {
    let mut s = String::new();
    for e in els.iter().filter(|e| e.ai == "01").chain(els.iter().filter(|e| e.ai != "01")) {
        s.push_str(&format!("({}){}", e.ai, escape_hri(&e.value)));
    }
    s
}

pub fn describe(e: &Element) -> (&'static str, String) {
    let name = ai_def(&e.ai).map_or("UNKNOWN", |d| d.name);
    (name, format!("({}){}", e.ai, e.value))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HRI: &str = "(01)02000000000015(17)281130(10)DEMO-LOT-1001(21)DEMO-SN-0001";
    const AIDC: &str = "]d201020000000000151728113010DEMO-LOT-1001<GS>21DEMO-SN-0001";

    fn rules(a: &Analysis) -> Vec<&'static str> {
        a.parse.iter().map(|f| f.rule).collect()
    }

    #[test]
    fn check_digit_sample() {
        assert_eq!(check_digit("0200000000001"), Some(5));
    }

    #[test]
    fn check_digit_public_example() {
        assert_eq!(check_digit("0950110153000"), Some(3));
    }

    #[test]
    fn check_digit_zero_and_non_digit() {
        assert_eq!(check_digit("0000000000000"), Some(0));
        assert_eq!(check_digit("12345678901X3"), None);
    }

    #[test]
    fn check_digit_wrong_gives_expected_in_message() {
        let mut out = Vec::new();
        check_gtin("02000000000023", true, &mut out);
        assert_eq!(out.len(), 1);
        assert!(out[0].message.contains("expected 2"), "{}", out[0].message);
    }

    #[test]
    fn hri_parse_four_elements() {
        let els = parse_hri(HRI).unwrap();
        let ais: Vec<&str> = els.iter().map(|e| e.ai.as_str()).collect();
        assert_eq!(ais, ["01", "17", "10", "21"]);
        assert_eq!(els[2].value, "DEMO-LOT-1001");
        assert_eq!(els[1].pos, 18);
    }

    #[test]
    fn hri_parse_unknown_ai() {
        assert_eq!(parse_hri("(01)02000000000015(99)X").unwrap_err().rule, "UDI001");
    }

    #[test]
    fn hri_parse_empty_value() {
        let e = parse_hri("(01)02000000000015(10)").unwrap_err();
        assert!(e.message.contains("empty"), "{}", e.message);
    }

    #[test]
    fn hri_parse_parenthesis_inside_value() {
        let els = parse_hri("(01)02000000000015(10)A(B)C").unwrap();
        assert_eq!(els[1].value, "A(B)C");
    }

    #[test]
    fn hri_parse_needs_leading_ai() {
        assert!(parse_hri("01020000000000151728113").is_err());
    }

    #[test]
    fn aidc_parse_sample() {
        let a = parse_aidc(AIDC);
        assert!(a.ok && a.parse.is_empty(), "{:?}", a.parse);
        let pairs = |els: &[Element]| els.iter().map(|e| format!("{}={}", e.ai, e.value)).collect::<Vec<_>>();
        assert_eq!(pairs(&a.elements), pairs(&parse_hri(HRI).unwrap()));
    }

    #[test]
    fn aidc_parse_gs_byte_and_leading_fnc1() {
        let a = parse_aidc("<FNC1>0102000000000015");
        assert!(a.ok && a.parse.is_empty());
        let b = parse_aidc("]d210LOT1\u{1d}21SN1");
        assert_eq!(b.elements.len(), 2);
        assert_eq!(b.elements[1].value, "SN1");
    }

    #[test]
    fn aidc_parse_trailing_gs_and_gs_after_fixed() {
        assert_eq!(rules(&parse_aidc("]d210LOT1<GS>")), ["UDI009"]);
        assert_eq!(rules(&parse_aidc("]d20102000000000015<GS>10LOT1")), ["UDI009"]);
    }

    #[test]
    fn aidc_parse_fnc1_in_middle_and_no_prefix() {
        assert_eq!(rules(&parse_aidc("]d210LOT1<FNC1>21SN1")), ["UDI010"]);
        assert_eq!(rules(&parse_aidc("0102000000000015")), ["UDI010"]);
    }

    #[test]
    fn aidc_parse_unknown_ai_and_truncated() {
        let a = parse_aidc("]d2990001");
        assert!(!a.ok);
        assert_eq!(rules(&a), ["UDI002"]);
        assert_eq!(rules(&parse_aidc("]d201020000000")), ["UDI002"]);
    }

    #[test]
    fn aidc_parse_other_symbology_and_long_240() {
        assert_eq!(rules(&parse_aidc("]C10102000000000015")), ["UDI009"]);
        let long = format!("]d2240{}", "A".repeat(31));
        assert_eq!(rules(&parse_aidc(&long)), ["UDI002"]);
    }

    #[test]
    fn round_trip_aidc_build() {
        assert_eq!(build_aidc(&parse_hri(HRI).unwrap()), AIDC);
    }

    #[test]
    fn round_trip_hri_build() {
        assert_eq!(build_hri(&parse_aidc(AIDC).elements), HRI);
    }

    #[test]
    fn round_trip_hri_puts_di_first() {
        let a = parse_aidc("]d2172811300102000000000015");
        assert_eq!(build_hri(&a.elements), "(01)02000000000015(17)281130");
        let back = build_aidc(&parse_hri("(10)LOT1(01)02000000000015(21)SN1").unwrap());
        assert_eq!(back, "]d210LOT1<GS>010200000000001521SN1");
    }

    // A lot that holds "(10)", which is not an AI when escaped.
    const PAREN_AIDC: &str = "]d2010200000000001510A(10)B<GS>21SN1";
    const PAREN_HRI: &str = r"(01)02000000000015(10)A\(10\)B(21)SN1";

    #[test]
    fn escape_paren_in_lot() {
        let els = parse_hri(PAREN_HRI).unwrap();
        let ais: Vec<&str> = els.iter().map(|e| e.ai.as_str()).collect();
        assert_eq!(ais, ["01", "10", "21"]);
        assert_eq!(els[1].value, "A(10)B");
        assert_eq!(els[2].pos, 30);
    }

    #[test]
    fn escape_backslash() {
        let els = parse_hri(r"(01)02000000000015(10)A\\B").unwrap();
        assert_eq!(els[1].value, r"A\B");
    }

    #[test]
    fn escape_bad_gives_udi001() {
        let e = parse_hri(r"(01)02000000000015(10)A\xB").unwrap_err();
        assert_eq!((e.rule, e.message.as_str()), ("UDI001", "bad escape at position 23"));
        let e = parse_hri(r"(01)02000000000015(10)AB\").unwrap_err();
        assert_eq!(e.message, "bad escape at position 24");
    }

    #[test]
    fn escape_hri_build_of_paren_lot() {
        let a = parse_aidc(PAREN_AIDC);
        assert!(a.ok && a.parse.is_empty(), "{:?}", a.parse);
        assert_eq!(build_hri(&a.elements), PAREN_HRI);
    }

    #[test]
    fn escape_round_trip_aidc_of_hri() {
        let hri = build_hri(&parse_aidc(PAREN_AIDC).elements);
        assert_eq!(build_aidc(&parse_hri(&hri).unwrap()), PAREN_AIDC);
    }
}

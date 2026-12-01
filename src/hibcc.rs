// HIBCC: primary structure, combined primary/secondary string, supplements, modulo 43 check.

use crate::common::*;

const MOD43: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ-. $/+%";

// Longest first, so "$$+3" wins over "$$+" and "$$".
const FLAGS: &[&str] = &[
    "$$+2", "$$+3", "$$+4", "$$+5", "$$+6", "$$+7", "$$+", "$$2", "$$3", "$$4", "$$5", "$$6", "$$7", "$$",
    "$+", "$", "16D", "14D", "S",
];

// Modulo 43 check character over all given characters (including the leading '+').
pub fn mod43(data: &str) -> Option<char> {
    let mut sum = 0;
    for c in data.chars() {
        sum += MOD43.find(c)?;
    }
    MOD43.chars().nth(sum % 43)
}

fn date_len(flag: &str) -> usize {
    match flag {
        "$$" | "$$+" => 4,
        "$$2" | "$$+2" | "$$3" | "$$+3" => 6,
        "$$4" | "$$+4" | "16D" | "14D" => 8,
        "$$5" | "$$+5" => 5,
        "$$6" | "$$+6" => 7,
        _ => 0,
    }
}

// Split segment data after the flag into (date text, lot or serial).
fn split<'a>(flag: &str, data: &'a str) -> (&'a str, &'a str) {
    if flag == "16D" || flag == "14D" {
        (data, "")
    } else {
        data.split_at(date_len(flag).min(data.len()))
    }
}

// Parse a HIBCC date by flag. Two-digit years mean 20YY.
fn hibcc_date(flag: &str, d: &str) -> Option<Date> {
    if d.len() != date_len(flag) || !d.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let v = |a: usize, b: usize| d[a..b].parse::<u32>().unwrap_or(99);
    let y = |a: usize| 2000 + v(a, a + 2) as i32;
    let hour_ok = |a: usize| v(a, a + 2) <= 23;
    match flag {
        "$$" | "$$+" => make_date(y(2), v(0, 2), 0, true),
        "$$2" | "$$+2" => make_date(y(4), v(0, 2), v(2, 4), false),
        "$$3" | "$$+3" => make_date(y(0), v(2, 4), v(4, 6), false),
        "$$4" | "$$+4" => make_date(y(0), v(2, 4), v(4, 6), false).filter(|_| hour_ok(6)),
        "$$5" | "$$+5" => from_julian(y(0), v(2, 5)),
        "$$6" | "$$+6" => from_julian(y(0), v(2, 5)).filter(|_| hour_ok(5)),
        "16D" | "14D" => make_date(v(0, 4) as i32, v(4, 6), v(6, 8), false),
        _ => None,
    }
}

// Read a HIBCC data string. The HRI and payload forms hold the same string.
pub fn analyze(s: &str) -> Analysis {
    // No trim here: the check character can be a space.
    let mut a = Analysis::default();
    if !s.is_ascii() || !s.starts_with('+') || s.len() < 3 {
        a.content.push(Finding::new("UDI001", "HIBCC data must be ASCII, start with '+', and end with a check character"));
        return a;
    }
    let data = &s[..s.len() - 1];
    let check = s.as_bytes()[s.len() - 1] as char;
    match mod43(data) {
        Some(exp) if exp != check => {
            a.content.push(Finding::new("HIB001", format!("check character is '{check}', expected '{exp}'")));
        }
        Some(_) => {}
        None => a.content.push(Finding::new("HIB001", "a character is outside the modulo 43 set; no check character")),
    }
    let mut pos = 1;
    let mut ok = true;
    for (k, seg) in data[1..].split('/').enumerate() {
        match (k, seg.starts_with('$')) {
            (0, _) if seg.is_empty() => {}
            (0, false) => {
                check_primary(seg, &mut a.content);
                a.elements.push(Element { ai: "+".to_string(), value: seg.to_string(), pos });
            }
            _ => ok &= segment(seg, pos, &mut a),
        }
        pos += seg.len() + 1;
    }
    if !a.elements.iter().any(|e| e.ai == "+") {
        a.content.push(Finding::new("UDI003", "no HIBCC primary data (LIC, PCN, unit of measure)"));
    }
    dup_check(&a.elements, &mut a.content);
    a.ok = ok;
    a
}

fn check_primary(p: &str, out: &mut Vec<Finding>) {
    let b = p.as_bytes();
    let lic_ok = b.len() >= 4 && b[0].is_ascii_uppercase() && b[1..4].iter().all(|c| upper_alnum(*c as char));
    if !lic_ok {
        out.push(Finding::new("HIB002", format!("LIC in '{p}' must be A-Z, then 3 A-Z/0-9")));
    }
    let pcn = if b.len() >= 6 { &p[4..p.len() - 1] } else { "" };
    if pcn.is_empty() || pcn.len() > 18 || !pcn.chars().all(upper_alnum) {
        out.push(Finding::new("HIB002", format!("PCN '{pcn}' must be 1-18 A-Z/0-9")));
    }
    if b.len() < 6 || !b[b.len() - 1].is_ascii_digit() {
        out.push(Finding::new("HIB002", format!("unit of measure (last character of '{p}') must be a digit")));
    }
}

// Read one secondary or supplement segment. Return false when it cannot be read.
fn segment(seg: &str, pos: usize, a: &mut Analysis) -> bool {
    let Some(flag) = FLAGS.iter().copied().find(|f| seg.starts_with(*f)) else {
        a.content.push(Finding::new("UDI001", format!("unknown HIBCC flag or supplement '{seg}'")));
        return false;
    };
    let supplement = !flag.starts_with('$');
    let data = &seg[flag.len()..];
    let (date_txt, id) = split(flag, data);
    if flag == "$" || flag == "$+" {
        a.content.push(Finding::new("HIB003", format!("'{flag}' form is listed for backward compatibility only")));
    }
    if date_len(flag) > 0 {
        let d = hibcc_date(flag, date_txt);
        if d.is_none() {
            a.content.push(Finding::new("UDI005", format!("{flag} date '{date_txt}' is not a real date")));
        }
        set_first(if flag == "16D" { &mut a.fields.mfg } else { &mut a.fields.expiry }, d);
    }
    if flag != "16D" && flag != "14D" {
        if id.is_empty() {
            a.content.push(Finding::new("UDI001", format!("empty lot or serial after '{flag}'")));
            return false;
        }
        if let Some(why) = bad_text(id, 18, upper_alnum) {
            a.content.push(Finding::new("UDI006", format!("{flag} {why} (HIBCC: 18, A-Z/0-9)")));
        }
        let serial = flag.contains('+') || flag == "S";
        set_first(if serial { &mut a.fields.serial } else { &mut a.fields.lot }, id.to_string());
    }
    let ai = if supplement { format!("/{flag}") } else { flag.to_string() };
    a.elements.push(Element { ai, value: data.to_string(), pos });
    true
}

pub fn describe(e: &Element) -> (&'static str, String) {
    let v = e.value.as_str();
    if e.ai == "+" {
        if v.len() >= 6 {
            return ("PRIMARY DI", format!("LIC {} PCN {} unit of measure {}", &v[..4], &v[4..v.len() - 1], &v[v.len() - 1..]));
        }
        return ("PRIMARY DI", v.to_string());
    }
    let flag = e.ai.trim_start_matches('/');
    let (date_txt, id) = split(flag, v);
    let date = hibcc_date(flag, date_txt).map_or_else(|| format!("'{date_txt}' (not a real date)"), |d| d.iso());
    let serial = flag.contains('+') || flag == "S";
    match (flag, date_len(flag) > 0, serial) {
        ("16D", _, _) => ("MFG DATE", date),
        ("14D", _, _) => ("EXPIRY", date),
        (_, true, false) => ("EXPIRY + LOT", format!("expiry {date}, lot {id}")),
        (_, true, true) => ("EXPIRY + SERIAL", format!("expiry {date}, serial {id}")),
        (_, false, false) => ("LOT", id.to_string()),
        (_, false, true) => ("SERIAL", id.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_check(data: &str) -> String {
        format!("{data}{}", mod43(data).unwrap())
    }

    fn rules(a: &Analysis) -> Vec<&'static str> {
        a.content.iter().map(|f| f.rule).collect()
    }

    #[test]
    fn mod43_public_vector() {
        assert_eq!(mod43("+A123BJC5D6E71"), Some('G'));
    }

    #[test]
    fn mod43_sample_013() {
        assert_eq!(mod43("+A999DEMO10010/$$3281130DEMOLOT1001/SDEMOSN0001"), Some('T'));
    }

    #[test]
    fn primary_only() {
        let a = analyze("+A123BJC5D6E71G");
        assert!(a.ok && a.content.is_empty(), "{:?}", a.content);
        assert_eq!(a.elements.len(), 1);
        assert_eq!(describe(&a.elements[0]).1, "LIC A123 PCN BJC5D6E7 unit of measure 1");
    }

    #[test]
    fn combined_each_date_form() {
        let cases = [
            ("$$1128LOT1", "2028-11"),
            ("$$2113028LOT1", "2028-11-30"),
            ("$$3281130LOT1", "2028-11-30"),
            ("$$428113023LOT1", "2028-11-30"),
            ("$$528335LOT1", "2028-11-30"),
            ("$$62833523LOT1", "2028-11-30"),
        ];
        for (sec, iso) in cases {
            let a = analyze(&with_check(&format!("+A999DEMO10010/{sec}")));
            assert!(a.content.is_empty(), "{sec}: {:?}", a.content);
            assert_eq!(a.fields.expiry.flatten().map(|d| d.iso()), Some(iso.to_string()), "{sec}");
            assert_eq!(a.fields.lot.as_deref(), Some("LOT1"));
        }
    }

    #[test]
    fn combined_bad_dates() {
        for sec in ["$$1328LOT1", "$$3280230LOT1", "$$428113024LOT1", "$$527366LOT1"] {
            let a = analyze(&with_check(&format!("+A999DEMO10010/{sec}")));
            assert_eq!(rules(&a), ["UDI005"], "{sec}");
        }
    }

    #[test]
    fn lot_only_flag_7() {
        let a = analyze(&with_check("+A999DEMO10010/$$7LOT77"));
        assert!(a.content.is_empty());
        assert_eq!(a.fields.lot.as_deref(), Some("LOT77"));
        assert!(a.fields.expiry.is_none());
    }

    #[test]
    fn serial_with_date() {
        let a = analyze(&with_check("+A999DEMO10010/$$+3281130SN42"));
        assert!(a.content.is_empty());
        assert_eq!(a.fields.serial.as_deref(), Some("SN42"));
        assert!(a.fields.lot.is_none());
        assert_eq!(a.elements[1].ai, "$$+3");
    }

    #[test]
    fn supplement_serial() {
        let a = analyze(&with_check("+A999DEMO10010/$$7LOT1/SSN9"));
        assert!(a.content.is_empty());
        assert_eq!(a.fields.serial.as_deref(), Some("SN9"));
        assert_eq!(a.elements[2].ai, "/S");
    }

    #[test]
    fn supplement_mfg_date() {
        let a = analyze(&with_check("+A999DEMO10010/$$7LOT1/16D20260115"));
        assert!(a.content.is_empty());
        assert_eq!(a.fields.mfg.flatten().map(|d| d.iso()), Some("2026-01-15".to_string()));
    }

    #[test]
    fn supplement_expiry_date() {
        let a = analyze(&with_check("+A999DEMO10010/$$7LOT1/14D20281130"));
        assert!(a.content.is_empty());
        assert_eq!(a.fields.expiry.flatten().map(|d| d.iso()), Some("2028-11-30".to_string()));
        assert_eq!(describe(&a.elements[2]), ("EXPIRY", "2028-11-30".to_string()));
    }
}

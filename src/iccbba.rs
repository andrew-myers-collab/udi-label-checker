// ICCBBA (ISBT 128 for medical devices): fixed-length data structures after each data identifier.

use crate::common::*;

// (data identifier, name, fixed length). The DIN ("=" + A-Z/0-9) is handled apart.
const IDS: &[(&str, &str, usize)] = &[
    ("&,1", "LOT", 18),
    ("=/", "DI", 16),
    ("=,", "SERIAL", 6),
    ("=>", "EXPIRY", 6),
    ("=}", "MFG DATE", 6),
];

// YYYJJJ: year 2000 + YYY, day of year JJJ.
fn julian(v: &str) -> Option<Date> {
    if v.len() != 6 {
        return None;
    }
    let n = num(v)?;
    from_julian(2000 + (n / 1000) as i32, n % 1000)
}

// Read an ICCBBA data string. Spaces in the plain-text form are ignored.
pub fn analyze(s: &str, payload: bool) -> Analysis {
    let mut a = Analysis::default();
    let text: String = if payload { s.trim().to_string() } else { s.chars().filter(|c| *c != ' ').collect() };
    if !text.is_ascii() || text.is_empty() {
        a.content.push(Finding::new("ICB001", "ICCBBA data must be ASCII and not empty"));
        return a;
    }
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        let (di, name, len) = if rest.starts_with("=)") || rest.starts_with("&)") {
            let what = &rest[..2];
            a.content.push(Finding::new("ICB002", format!("'{what}' is an ISBT 128 blood bag structure (out of scope)")));
            return a;
        } else if let Some(&(di, name, len)) = IDS.iter().find(|(d, _, _)| rest.starts_with(*d)) {
            (di, name, len)
        } else if rest.starts_with('=') && rest.as_bytes().get(1).is_some_and(|b| upper_alnum(*b as char)) {
            ("=", "DIN", 15)
        } else {
            a.content.push(Finding::new("ICB002", format!("'{rest}' does not start with a known data identifier")));
            return a;
        };
        let start = i + di.len();
        let end = text[start..].find(['=', '&']).map_or(text.len(), |k| start + k);
        let value = &text[start..end];
        let is_date = di == "=>" || di == "=}";
        if value.len() != len || !value.chars().all(upper_alnum) {
            a.content.push(Finding::new("ICB001", format!("{di} {name} '{value}' must be {len} characters A-Z/0-9")));
        } else if is_date && julian(value).is_none() {
            a.content.push(Finding::new("UDI005", format!("{di} {name} '{value}' is not a real YYYJJJ date")));
        }
        match di {
            "=>" => set_first(&mut a.fields.expiry, julian(value)),
            "=}" => set_first(&mut a.fields.mfg, julian(value)),
            "&,1" => set_first(&mut a.fields.lot, value.to_string()),
            "=," => set_first(&mut a.fields.serial, value.to_string()),
            _ => {}
        }
        a.elements.push(Element { ai: di.to_string(), value: value.to_string(), pos: i });
        i = end;
    }
    match a.elements.iter().position(|e| e.ai == "=/") {
        None => a.content.push(Finding::new("UDI003", "no device identifier (=/)")),
        Some(0) => {}
        Some(k) => a.content.push(Finding::new("UDI011", format!("=/ DI is element {} of {}, not the first", k + 1, a.elements.len()))),
    }
    dup_check(&a.elements, &mut a.content);
    a.ok = true;
    a
}

pub fn describe(e: &Element) -> (&'static str, String) {
    let name = IDS.iter().find(|(d, _, _)| *d == e.ai).map_or("DIN", |(_, n, _)| *n);
    let text = match e.ai.as_str() {
        "=>" | "=}" => julian(&e.value).map_or_else(|| format!("'{}' (not a real date)", e.value), |d| d.iso()),
        _ => e.value.clone(),
    };
    (name, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const S016: &str = "=/A9999DEMO10T0001=,000001=>028334&,1000000DEMOLOT00001";

    fn rules(a: &Analysis) -> Vec<&'static str> {
        a.content.iter().map(|f| f.rule).collect()
    }

    #[test]
    fn each_data_identifier() {
        let a = analyze(&format!("{S016}=}}026015=A99992612345600"), true);
        assert!(a.content.is_empty(), "{:?}", a.content);
        let ais: Vec<&str> = a.elements.iter().map(|e| e.ai.as_str()).collect();
        assert_eq!(ais, ["=/", "=,", "=>", "&,1", "=}", "="]);
        assert_eq!(a.fields.expiry.flatten().map(|d| d.iso()), Some("2028-11-29".to_string()));
        assert_eq!(a.fields.mfg.flatten().map(|d| d.iso()), Some("2026-01-15".to_string()));
        assert_eq!(a.fields.lot.as_deref(), Some("000000DEMOLOT00001"));
        assert_eq!(a.fields.serial.as_deref(), Some("000001"));
        assert_eq!(describe(&a.elements[5]), ("DIN", "A99992612345600".to_string()));
    }

    #[test]
    fn di_must_be_first() {
        let a = analyze("=,000001=/A9999DEMO10T0001", true);
        assert_eq!(rules(&a), ["UDI011"]);
    }

    #[test]
    fn leap_year_day_366() {
        assert_eq!(julian("028366").map(|d| d.iso()), Some("2028-12-31".to_string()));
        assert!(julian("027366").is_none());
        assert!(julian("028367").is_none());
    }

    #[test]
    fn spaces_ignored_in_plain_text() {
        let h = analyze("=/A9999DEMO10T0001 =,000001 =>028334", false);
        let p = analyze("=/A9999DEMO10T0001=,000001=>028334", true);
        assert!(h.content.is_empty());
        let vals = |a: &Analysis| a.elements.iter().map(|e| e.value.clone()).collect::<Vec<_>>();
        assert_eq!(vals(&h), vals(&p));
        assert_eq!(rules(&analyze("=/A9999DEMO10T0001 =,000001", true)), ["ICB001"]);
    }

    #[test]
    fn unknown_identifier_and_blood_bag() {
        assert_eq!(rules(&analyze("=/A9999DEMO10T0001&9XYZ", true)), ["ICB002"]);
        assert_eq!(rules(&analyze("=/A9999DEMO10T0001=)1234", true)), ["ICB002"]);
    }

    #[test]
    fn wrong_length_and_bad_date() {
        assert_eq!(rules(&analyze("=/A9999DEMO10T0001&,100000DEMOLOT00017", true)), ["ICB001"]);
        assert_eq!(rules(&analyze("=/A9999DEMO10T0001=>028367", true)), ["UDI005"]);
    }
}

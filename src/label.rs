// Label record files (.lbl) and the label cross-checks (LBL rules).

use crate::common::*;
use crate::{gs1, hibcc, iccbba};

#[derive(Debug, Default)]
pub struct Record {
    pub id: String,
    pub agency: Option<String>,
    pub udi_hri: Option<String>,
    pub udi_aidc: Option<String>,
    pub printed_expiry: Option<String>,
    pub printed_mfg: Option<String>,
    pub printed_lot: Option<String>,
    pub printed_serial: Option<String>,
}

pub struct Outcome {
    pub id: String,
    pub agency: Option<Agency>,
    pub elements: Vec<Element>,
    pub findings: Vec<Finding>,
}

// Parse a label record file. An error here is a usage error (exit 2).
pub fn parse_file(text: &str) -> Result<Vec<Record>, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut recs: Vec<Record> = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let ln = n + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("[label ") {
            let id = rest.strip_suffix(']').map(str::trim).unwrap_or_default();
            if id.is_empty() {
                return Err(format!("line {ln}: bad label header '{line}'"));
            }
            recs.push(Record { id: id.to_string(), ..Default::default() });
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("line {ln}: expected 'key = value' or '[label ID]'"));
        };
        let Some(rec) = recs.last_mut() else {
            return Err(format!("line {ln}: key before the first [label ID] header"));
        };
        let key = key.trim();
        let slot = match key {
            "agency" => &mut rec.agency,
            "udi_hri" => &mut rec.udi_hri,
            "udi_aidc" => &mut rec.udi_aidc,
            "printed_expiry" => &mut rec.printed_expiry,
            "printed_mfg" => &mut rec.printed_mfg,
            "printed_lot" => &mut rec.printed_lot,
            "printed_serial" => &mut rec.printed_serial,
            _ => return Err(format!("line {ln}: unknown key '{key}'")),
        };
        if slot.is_some() {
            return Err(format!("line {ln}: duplicate key '{key}'"));
        }
        let value = value.trim();
        if key == "agency" && Agency::from_name(value).is_none() {
            return Err(format!("line {ln}: agency must be gs1, hibcc, or iccbba"));
        }
        *slot = Some(value.to_string());
    }
    Ok(recs)
}

pub fn analyze(agency: Agency, s: &str, payload: bool, opts: &Opts) -> Analysis {
    match agency {
        Agency::Gs1 => gs1::analyze(s, payload, opts),
        Agency::Hibcc => hibcc::analyze(s),
        Agency::Iccbba => iccbba::analyze(s, payload),
    }
}

pub fn describe(agency: Agency, e: &Element) -> (&'static str, String) {
    match agency {
        Agency::Gs1 => gs1::describe(e),
        Agency::Hibcc => hibcc::describe(e),
        Agency::Iccbba => iccbba::describe(e),
    }
}

pub fn check_record(r: &Record, opts: &Opts) -> Outcome {
    let mut findings = Vec::new();
    if r.udi_hri.is_none() {
        findings.push(Finding::new("LBL006", "no udi_hri: the label needs the plain-text UDI (21 CFR 801.40(a))"));
    }
    if r.udi_aidc.is_none() {
        findings.push(Finding::new("LBL006", "no udi_aidc: the label needs the AIDC (barcode) UDI (21 CFR 801.40(a))"));
    }
    let agency = match r.agency.as_deref() {
        Some(name) => Agency::from_name(name),
        None => r.udi_hri.as_deref().or(r.udi_aidc.as_deref()).and_then(Agency::detect),
    };
    let Some(agency) = agency else {
        if r.udi_hri.is_some() || r.udi_aidc.is_some() {
            findings.push(Finding::new("UDI001", "unknown issuing agency format"));
        }
        return Outcome { id: r.id.clone(), agency: None, elements: Vec::new(), findings };
    };
    let hri = r.udi_hri.as_deref().map(|s| analyze(agency, s, false, opts));
    let aidc = r.udi_aidc.as_deref().map(|s| analyze(agency, s, true, opts));
    for a in hri.iter().chain(aidc.iter()) {
        findings.extend(a.parse.iter().cloned());
    }
    // Content rules come from one form only: the plain text, unless only the payload reads.
    let use_hri = match (&hri, &aidc) {
        (Some(h), Some(p)) => h.ok || !p.ok,
        (Some(_), None) => true,
        _ => false,
    };
    let primary = if use_hri { hri.as_ref() } else { aidc.as_ref() };
    if let Some(p) = primary {
        findings.extend(p.content.iter().cloned());
    }
    let elements = primary.map(|p| p.elements.clone()).unwrap_or_default();
    if let (Some(h), Some(p)) = (hri.as_ref().filter(|a| a.ok), aidc.as_ref().filter(|a| a.ok)) {
        compare(&h.elements, &p.elements, &mut findings);
    }
    if let Some(p) = primary.filter(|p| p.ok) {
        label_checks(r, &p.fields, &mut findings);
    }
    Outcome { id: r.id.clone(), agency: Some(agency), elements, findings }
}

fn values<'a>(els: &'a [Element], ai: &str) -> Vec<&'a str> {
    let mut v: Vec<&str> = els.iter().filter(|e| e.ai == ai).map(|e| e.value.as_str()).collect();
    v.sort_unstable();
    v
}

// UDI008: list each element or value that differs between the two forms. Order is not compared.
fn compare(h: &[Element], p: &[Element], out: &mut Vec<Finding>) {
    let mut ais: Vec<&str> = Vec::new();
    for e in h.iter().chain(p) {
        if !ais.contains(&e.ai.as_str()) {
            ais.push(&e.ai);
        }
    }
    let mut diffs = Vec::new();
    for ai in ais {
        let (hv, pv) = (values(h, ai), values(p, ai));
        if hv != pv {
            let (ht, pt) = (hv.join("|"), pv.join("|"));
            diffs.push(match (hv.is_empty(), pv.is_empty()) {
                (false, true) => format!("{ai} in plain text only"),
                (true, false) => format!("{ai} in payload only"),
                _ => format!("{ai} plain text '{ht}', payload '{pt}'"),
            });
        }
    }
    if !diffs.is_empty() {
        out.push(Finding::new("UDI008", diffs.join("; ")));
    }
}

fn label_checks(r: &Record, f: &Fields, out: &mut Vec<Finding>) {
    date_check("printed_expiry", "expiry", r.printed_expiry.as_deref(), f.expiry, out);
    date_check("printed_mfg", "manufacturing date", r.printed_mfg.as_deref(), f.mfg, out);
    text_check("printed_lot", "lot", r.printed_lot.as_deref(), f.lot.as_deref(), out);
    text_check("printed_serial", "serial", r.printed_serial.as_deref(), f.serial.as_deref(), out);
}

fn date_check(key: &str, what: &str, printed: Option<&str>, enc: Option<Option<Date>>, out: &mut Vec<Finding>) {
    let Some(p) = printed else {
        if enc.is_some() {
            out.push(Finding::new("LBL004", format!("the UDI has a {what} element, but the label prints no {key}")));
        }
        return;
    };
    let Some(pd) = parse_iso(p) else {
        out.push(Finding::new("LBL001", format!("{key} '{p}' is not a real YYYY-MM-DD date (21 CFR 801.18)")));
        return;
    };
    match enc {
        None => out.push(Finding::new("LBL003", format!("{key} is printed, but the UDI has no {what} element (21 CFR 801.40(b))"))),
        Some(Some(ed)) if !same_date(pd, ed) => {
            let (a, b) = (pd.iso(), ed.iso());
            out.push(Finding::new("LBL002", format!("{key} {a} differs from the encoded {what} {b}")));
        }
        _ => {}
    }
}

fn text_check(key: &str, what: &str, printed: Option<&str>, enc: Option<&str>, out: &mut Vec<Finding>) {
    match (printed, enc) {
        (None, Some(_)) => out.push(Finding::new("LBL004", format!("the UDI has a {what} element, but the label prints no {key}"))),
        (Some(_), None) => out.push(Finding::new("LBL003", format!("{key} is printed, but the UDI has no {what} element (21 CFR 801.40(b))"))),
        (Some(p), Some(e)) if p != e => out.push(Finding::new("LBL005", format!("{key} '{p}' differs from the encoded {what} '{e}'"))),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HRI: &str = "(01)02000000000015(17)281130(10)DEMO-LOT-1001(21)DEMO-SN-0001";
    const AIDC: &str = "]d201020000000000151728113010DEMO-LOT-1001<GS>21DEMO-SN-0001";
    const PRINTED: &str = "printed_expiry = 2028-11-30\nprinted_lot = DEMO-LOT-1001\nprinted_serial = DEMO-SN-0001\n";

    // Rule IDs for one record made of the given lines.
    fn rules_opt(lines: &str, allow_restricted: bool) -> Vec<&'static str> {
        let recs = parse_file(&format!("[label T]\n{lines}")).unwrap();
        let o = Opts { ref_year: 2026, allow_restricted };
        check_record(&recs[0], &o).findings.iter().map(|f| f.rule).collect()
    }

    fn rules(lines: &str) -> Vec<&'static str> {
        rules_opt(lines, true)
    }

    // A GS1 record with both forms and all printed fields.
    fn gs1(hri: &str, aidc: &str) -> Vec<&'static str> {
        rules(&format!("udi_hri = {hri}\nudi_aidc = {aidc}\n{PRINTED}"))
    }

    fn hib(data: &str, printed: &str) -> Vec<&'static str> {
        let s = format!("{data}{}", hibcc::mod43(data).unwrap());
        rules(&format!("udi_hri = {s}\nudi_aidc = {s}\n{printed}"))
    }

    fn icb(s: &str) -> Vec<&'static str> {
        rules(&format!("udi_hri = {s}\nudi_aidc = {s}\n"))
    }

    #[test]
    fn clean_gs1_record() {
        assert!(gs1(HRI, AIDC).is_empty());
    }

    #[test]
    fn file_errors() {
        assert!(parse_file("[label A]\ncolour = red\n").unwrap_err().contains("unknown key"));
        assert!(parse_file("udi_hri = (01)1\n").is_err());
        assert!(parse_file("[label A]\nagency = xyz\n").is_err());
        assert_eq!(parse_file("# c\n\n[label A]\nudi_hri = =/X\n").unwrap()[0].udi_hri.as_deref(), Some("=/X"));
    }

    // One test per rule ID: the record gives exactly that rule.
    macro_rules! rule_test {
        ($name:ident, $got:expr, $want:literal) => {
            #[test]
            fn $name() {
                assert_eq!($got, [$want]);
            }
        };
    }

    const NO_DI: &str = "udi_hri = (17)281130(10)DEMO-LOT-1001\nudi_aidc = ]d21728113010DEMO-LOT-1001\nprinted_expiry = 2028-11-30\nprinted_lot = DEMO-LOT-1001\n";
    const BAD_LOT: &str = "udi_hri = (01)02000000000015(10)DEMO#1\nudi_aidc = ]d2010200000000001510DEMO#1\nprinted_lot = DEMO#1\n";
    const HIB_X: &str = "udi_hri = +A999DEMO10010/$$3281130DEMOLOT1001/SDEMOSN0001X\nudi_aidc = +A999DEMO10010/$$3281130DEMOLOT1001/SDEMOSN0001X\nprinted_expiry = 2028-11-30\nprinted_lot = DEMOLOT1001\nprinted_serial = DEMOSN0001\n";

    rule_test!(udi001_unknown_agency, rules("udi_hri = 0102000000000015\nudi_aidc = 0102000000000015\n"), "UDI001");
    rule_test!(udi002_payload_unknown_ai, gs1(HRI, "]d299123"), "UDI002");
    rule_test!(udi003_no_di, rules(NO_DI), "UDI003");
    rule_test!(udi004_check_digit, gs1(&HRI.replace("0015", "0016"), &AIDC.replace("0015", "0016")), "UDI004");
    rule_test!(udi005_bad_date, gs1(&HRI.replace("281130", "281131"), &AIDC.replace("281130", "281131")), "UDI005");
    rule_test!(udi006_bad_lot_character, rules(BAD_LOT), "UDI006");
    rule_test!(udi007_non_udi_ai, gs1(&format!("{HRI}(240)ABC"), &format!("{AIDC}<GS>240ABC")), "UDI007");
    rule_test!(udi008_forms_differ, gs1(HRI, &AIDC.replace("LOT-1001", "LOT-1002")), "UDI008");
    rule_test!(udi009_trailing_gs, gs1(HRI, &format!("{AIDC}<GS>")), "UDI009");
    rule_test!(udi010_no_prefix, gs1(HRI, &AIDC.replace("]d2", "")), "UDI010");
    rule_test!(udi011_di_not_first, gs1("(17)281130(01)02000000000015(10)DEMO-LOT-1001(21)DEMO-SN-0001", AIDC), "UDI011");
    rule_test!(udi012_repeat, gs1(&format!("{HRI}(21)DEMO-SN-0002"), &format!("{AIDC}<GS>21DEMO-SN-0002")), "UDI012");
    rule_test!(udi013_restricted_range, rules_opt(&format!("udi_hri = {HRI}\nudi_aidc = {AIDC}\n{PRINTED}"), false), "UDI013");
    rule_test!(hib001_check_character, rules(HIB_X), "HIB001");
    rule_test!(hib002_bad_lic, hib("+9999DEMO10010", ""), "HIB002");
    rule_test!(hib003_old_lot_form, hib("+A999DEMO10010/$LOT1", "printed_lot = LOT1\n"), "HIB003");
    rule_test!(icb001_wrong_length, icb("=/A9999DEMO10T001"), "ICB001");
    rule_test!(icb002_unknown_identifier, icb("=/A9999DEMO10T0001=)12345"), "ICB002");
    rule_test!(lbl001_printed_date_format, rules(&format!("udi_hri = {HRI}\nudi_aidc = {AIDC}\n{}", PRINTED.replace("2028-11-30", "30.11.2028"))), "LBL001");
    rule_test!(lbl002_printed_date_differs, hib("+A999DEMO10010/$$3281130LOT1", "printed_expiry = 2028-12-31\nprinted_lot = LOT1\n"), "LBL002");
    rule_test!(lbl003_printed_but_not_encoded, gs1("(01)02000000000015(17)281130(10)DEMO-LOT-1001", "]d201020000000000151728113010DEMO-LOT-1001"), "LBL003");
    rule_test!(lbl004_encoded_but_not_printed, hib("+A999DEMO10010/$$7LOT1", ""), "LBL004");
    rule_test!(lbl005_printed_lot_differs, rules(&format!("udi_hri = {HRI}\nudi_aidc = {AIDC}\n{}", PRINTED.replace("DEMO-LOT-1001", "DEMO-LOT-9999"))), "LBL005");
    rule_test!(lbl006_missing_form, rules("udi_hri = =/A9999DEMO10T0001\n"), "LBL006");
}

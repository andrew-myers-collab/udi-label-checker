// udicheck: parse and cross-check UDI strings (GS1, HIBCC, ICCBBA) against printed label fields.

mod common;
mod gs1;
mod hibcc;
mod iccbba;
mod label;

use common::*;
use std::process::ExitCode;

const USAGE: &str = "usage:
  udicheck check FILE [--ref-year YYYY] [--format text|json] [--allow-restricted] [--expired-before YYYY-MM-DD]
  udicheck parse [--aidc] [--agency gs1|hibcc|iccbba] [--ref-year YYYY] [--json] STRING
  udicheck aidc HRI
  udicheck hri PAYLOAD
  udicheck rules [--json]
  udicheck demo";

const SAMPLES: &str = include_str!("../samples/labels.lbl");
const SAMPLES_EXTRA: &str = include_str!("../samples/labels_extra.lbl");

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok((out, code)) => {
            print!("{out}");
            ExitCode::from(code)
        }
        Err(msg) => {
            eprintln!("udicheck: {msg}\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

// Return (stdout text, exit code), or Err for a usage error or unreadable file (exit 2).
fn run(args: &[String]) -> Result<(String, u8), String> {
    let Some((cmd, rest)) = args.split_first() else {
        return Err("no command".to_string());
    };
    match cmd.as_str() {
        "check" => cmd_check(rest),
        "parse" => cmd_parse(rest),
        "aidc" => cmd_aidc(rest),
        "hri" => cmd_hri(rest),
        "rules" => cmd_rules(rest),
        "demo" if rest.is_empty() => Ok((demo(), 0)),
        _ => Err(format!("unknown command or arguments: {}", args.join(" "))),
    }
}

type Split<'a> = (Vec<(&'a str, &'a str)>, Vec<&'a str>);

// Split arguments into options and positionals. `valued` options take the next argument.
fn split_args<'a>(args: &'a [String], valued: &[&str], bare: &[&str]) -> Result<Split<'a>, String> {
    let (mut opts, mut pos) = (Vec::new(), Vec::new());
    let mut i = 0;
    while i < args.len() {
        let x = args[i].as_str();
        if valued.contains(&x) {
            let v = args.get(i + 1).ok_or_else(|| format!("{x} needs a value"))?;
            opts.push((x, v.as_str()));
            i += 2;
        } else if bare.contains(&x) {
            opts.push((x, ""));
            i += 1;
        } else if x.starts_with("--") {
            return Err(format!("unknown option {x}"));
        } else {
            pos.push(x);
            i += 1;
        }
    }
    Ok((opts, pos))
}

fn opt<'a>(opts: &[(&str, &'a str)], key: &str) -> Option<&'a str> {
    opts.iter().rev().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

fn ref_year(v: Option<&str>) -> Result<i32, String> {
    match v {
        None => Ok(current_year()),
        Some(s) => s.parse::<i32>().ok().filter(|y| (1000..=9999).contains(y)).ok_or_else(|| format!("bad --ref-year '{s}'")),
    }
}

fn current_year() -> i32 {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mut days = (secs / 86_400) as i64;
    let mut y = 1970;
    loop {
        let len = if is_leap(y) { 366 } else { 365 };
        if days < len {
            return y;
        }
        days -= len;
        y += 1;
    }
}

fn cmd_check(rest: &[String]) -> Result<(String, u8), String> {
    let (opts, pos) = split_args(rest, &["--ref-year", "--format", "--expired-before"], &["--allow-restricted"])?;
    let [file] = pos[..] else {
        return Err("check needs exactly one FILE".to_string());
    };
    let o = Opts { ref_year: ref_year(opt(&opts, "--ref-year"))?, allow_restricted: opt(&opts, "--allow-restricted").is_some() };
    let json = match opt(&opts, "--format") {
        None | Some("text") => false,
        Some("json") => true,
        Some(f) => return Err(format!("bad --format '{f}'")),
    };
    let before = opt(&opts, "--expired-before")
        .map(|s| parse_iso(s).ok_or_else(|| format!("bad --expired-before '{s}' (use YYYY-MM-DD)")))
        .transpose()?;
    let text = std::fs::read_to_string(file).map_err(|e| format!("cannot read {file}: {e}"))?;
    let recs = label::parse_file(&text).map_err(|e| format!("{file}: {e}"))?;
    Ok(report(&recs, &o, json, before))
}

// `before` turns on LBL007 (encoded expiry before that date).
fn report(recs: &[label::Record], o: &Opts, json: bool, before: Option<Date>) -> (String, u8) {
    let outs: Vec<label::Outcome> = recs
        .iter()
        .map(|r| {
            let mut x = label::check_record(r, o);
            if let Some(d) = before {
                label::expiry_check(&mut x, d);
            }
            x
        })
        .collect();
    let total = outs.iter().map(|x| x.findings.len()).sum::<usize>();
    let errors = outs.iter().flat_map(|x| &x.findings).filter(|f| f.is_error()).count();
    let warnings = total - errors;
    let n = outs.len();
    let mut s = String::new();
    if json {
        let labels: Vec<String> = outs.iter().map(|x| label_json(Some(x.id.as_str()),x.agency, &x.elements, &x.findings)).collect();
        let labels = labels.join(",");
        s.push_str(&format!("{{\"labels\":[{labels}],\"summary\":{{\"labels\":{n},\"errors\":{errors},\"warnings\":{warnings}}}}}\n"));
    } else {
        for x in &outs {
            for f in &x.findings {
                s.push_str(&format!("{}: {} {}: {}\n", x.id, f.rule, f.severity(), f.message));
            }
        }
        s.push_str(&format!("{n} label(s), {errors} error(s), {warnings} warning(s)\n"));
    }
    (s, u8::from(errors > 0))
}

fn label_json(id: Option<&str>, agency: Option<Agency>, els: &[Element], fs: &[Finding]) -> String {
    let els_j: Vec<String> = els
        .iter()
        .map(|e| {
            let (name, text) = agency.map_or(("", String::new()), |a| label::describe(a, e));
            let (ai, name, value, text) = (json_str(&e.ai), json_str(name), json_str(&e.value), json_str(&text));
            format!("{{\"ai\":{ai},\"name\":{name},\"value\":{value},\"text\":{text}}}")
        })
        .collect();
    let fs_j: Vec<String> = fs
        .iter()
        .map(|f| {
            let (rule, sev, msg) = (json_str(f.rule), json_str(f.severity()), json_str(&f.message));
            format!("{{\"rule\":{rule},\"severity\":{sev},\"message\":{msg}}}")
        })
        .collect();
    let id_j = id.map(|i| format!("\"id\":{},", json_str(i))).unwrap_or_default();
    let agency_j = agency.map_or_else(|| "null".to_string(), |a| json_str(a.name()));
    let valid = !fs.iter().any(|f| f.is_error());
    let (els_j, fs_j) = (els_j.join(","), fs_j.join(","));
    format!("{{{id_j}\"agency\":{agency_j},\"valid\":{valid},\"elements\":[{els_j}],\"findings\":[{fs_j}]}}")
}

fn cmd_parse(rest: &[String]) -> Result<(String, u8), String> {
    let (opts, pos) = split_args(rest, &["--agency", "--ref-year"], &["--aidc", "--json"])?;
    let [input] = pos[..] else {
        return Err("parse needs exactly one STRING".to_string());
    };
    let agency = match opt(&opts, "--agency") {
        Some(n) => Some(Agency::from_name(n).ok_or_else(|| format!("bad --agency '{n}'"))?),
        None => Agency::detect(input),
    };
    let o = Opts { ref_year: ref_year(opt(&opts, "--ref-year"))?, allow_restricted: false };
    Ok(parse_report(input, agency, opt(&opts, "--aidc").is_some(), opt(&opts, "--json").is_some(), &o))
}

fn parse_report(input: &str, agency: Option<Agency>, payload: bool, json: bool, o: &Opts) -> (String, u8) {
    let (els, findings) = match agency {
        Some(a) => {
            let an = label::analyze(a, input, payload, o);
            let mut f = an.parse;
            f.extend(an.content);
            (an.elements, f)
        }
        None => (Vec::new(), vec![Finding::new("UDI001", "unknown issuing agency format")]),
    };
    let code = u8::from(findings.iter().any(|f| f.is_error()));
    if json {
        return (format!("{}\n", label_json(None, agency, &els, &findings)), code);
    }
    let mut s = String::new();
    if let Some(a) = agency {
        s.push_str(&format!("agency: {}\n", a.name()));
        for e in &els {
            let (name, text) = label::describe(a, e);
            s.push_str(&format!("  [{}] {} {name}: {text}\n", e.pos, e.ai));
        }
    }
    for f in &findings {
        s.push_str(&format!("{} {}: {}\n", f.rule, f.severity(), f.message));
    }
    (s, code)
}

fn gs1_only(s: &str) -> Result<(), String> {
    match Agency::detect(s) {
        Some(Agency::Gs1) => Ok(()),
        Some(_) => Err("GS1 only".to_string()),
        None => Err("unknown issuing agency format (GS1 only)".to_string()),
    }
}

fn cmd_aidc(rest: &[String]) -> Result<(String, u8), String> {
    let [input] = rest else {
        return Err("aidc needs exactly one HRI string".to_string());
    };
    gs1_only(input)?;
    Ok(match gs1::parse_hri(input.trim()) {
        Ok(els) => (format!("{}\n", gs1::build_aidc(&els)), 0),
        Err(f) => (format!("{} {}: {}\n", f.rule, f.severity(), f.message), 1),
    })
}

fn cmd_hri(rest: &[String]) -> Result<(String, u8), String> {
    let [input] = rest else {
        return Err("hri needs exactly one PAYLOAD string".to_string());
    };
    gs1_only(input)?;
    let a = gs1::parse_aidc(input);
    for f in &a.parse {
        eprintln!("{} {}: {}", f.rule, f.severity(), f.message);
    }
    let code = u8::from(!a.ok || a.parse.iter().any(|f| f.is_error()));
    let out = if a.ok { format!("{}\n", gs1::build_hri(&a.elements)) } else { String::new() };
    Ok((out, code))
}

// List every rule as "ID SEVERITY source", in README table order.
fn cmd_rules(rest: &[String]) -> Result<(String, u8), String> {
    let (opts, pos) = split_args(rest, &[], &["--json"])?;
    if !pos.is_empty() {
        return Err("rules takes no arguments".to_string());
    }
    if opt(&opts, "--json").is_some() {
        let items: Vec<String> = RULES
            .iter()
            .map(|(id, sev, src)| format!("{{\"id\":{},\"severity\":{},\"source\":{}}}", json_str(id), json_str(sev), json_str(src)))
            .collect();
        return Ok((format!("{{\"rules\":[{}]}}\n", items.join(",")), 0));
    }
    let lines: Vec<String> = RULES.iter().map(|(id, sev, src)| format!("{id} {sev} {src}\n")).collect();
    Ok((lines.concat(), 0))
}

// Run each command on built-in samples. Always exit 0.
fn demo() -> String {
    let o = Opts { ref_year: 2026, allow_restricted: true };
    let mut s = String::from("udicheck demo (options: --ref-year 2026 --allow-restricted)\n");
    let payloads = [
        "]d201020000000000151728113010DEMO-LOT-1001<GS>21DEMO-SN-0001",
        "+A999DEMO10010/$$3281130DEMOLOT1001/SDEMOSN0001T",
        "=/A9999DEMO10T0001=,000001=>028334&,1000000DEMOLOT00001",
    ];
    for p in payloads {
        s.push_str(&format!("\n$ udicheck parse --aidc '{p}'\n"));
        s.push_str(&parse_report(p, Agency::detect(p), true, false, &o).0);
    }
    let hri = "(01)02000000000015(17)281130(10)DEMO-LOT-1001(21)DEMO-SN-0001";
    for (cmd, input) in [("aidc", hri), ("hri", payloads[0])] {
        s.push_str(&format!("\n$ udicheck {cmd} '{input}'\n"));
        let args = [cmd.to_string(), input.to_string()];
        match run(&args) {
            Ok((out, _)) => s.push_str(&out),
            Err(e) => s.push_str(&format!("error: {e}\n")),
        }
    }
    s.push_str("\n$ udicheck check samples/labels.lbl\n");
    match label::parse_file(SAMPLES) {
        Ok(recs) => s.push_str(&report(&recs, &o, false, None).0),
        Err(e) => s.push_str(&format!("error: {e}\n")),
    }
    // Round 1 additions: escaped HRI, quoted values and LBL007, rule list.
    let paren = "]d2010200000000001510DEMO(10)LOT<GS>21DEMO-SN-0001";
    s.push_str(&format!("\n$ udicheck hri '{paren}'\n"));
    match run(&["hri".to_string(), paren.to_string()]) {
        Ok((out, _)) => s.push_str(&out),
        Err(e) => s.push_str(&format!("error: {e}\n")),
    }
    s.push_str("\n$ udicheck check --expired-before 2028-12-01 samples/labels_extra.lbl\n");
    match label::parse_file(SAMPLES_EXTRA) {
        Ok(recs) => s.push_str(&report(&recs, &o, false, parse_iso("2028-12-01")).0),
        Err(e) => s.push_str(&format!("error: {e}\n")),
    }
    s.push_str("\n$ udicheck rules\n");
    match cmd_rules(&[]) {
        Ok((out, _)) => s.push_str(&out),
        Err(e) => s.push_str(&format!("error: {e}\n")),
    }
    s
}

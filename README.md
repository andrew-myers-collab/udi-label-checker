# udi-label-checker

[![ci](https://github.com/andrew-myers-collab/udi-label-checker/actions/workflows/ci.yml/badge.svg)](https://github.com/andrew-myers-collab/udi-label-checker/actions/workflows/ci.yml)

## Problem

A medical device label shows the UDI two times: as plain text (HRI) and as a barcode payload (AIDC).
The label also prints the expiry date, the manufacturing date, the lot, and the serial number.
Small differences between these forms are hard to see by eye: a missing separator, a wrong check digit
or check character, a printed expiry that is not the encoded expiry, or a printed lot that is not in the UDI.
`udicheck` is a Rust command-line tool (standard library only). It parses UDI strings in the formats of the three
FDA-accredited issuing agencies (GS1, HIBCC, ICCBBA), checks them against public format rules, and compares them
with the printed label fields.

## Quick start

You need a Rust toolchain (stable).

```
cargo run --quiet -- demo
cargo run --quiet -- check --ref-year 2026 --allow-restricted samples/labels.lbl
cargo run --quiet -- parse --aidc "]d201020000000000151728113010DEMO-LOT-1001<GS>21DEMO-SN-0001"
cargo run --quiet -- aidc "(01)02000000000015(17)281130(10)DEMO-LOT-1001(21)DEMO-SN-0001"
cargo run --quiet -- hri "]d201020000000000151728113010DEMO-LOT-1001<GS>21DEMO-SN-0001"
cargo run --quiet -- check --ref-year 2026 --allow-restricted --expired-before 2028-12-01 samples/labels_extra.lbl
cargo run --quiet -- rules
cargo test
```

Commands:

```
udicheck check FILE [--ref-year YYYY] [--format text|json] [--allow-restricted] [--expired-before YYYY-MM-DD]
udicheck parse [--aidc] [--agency gs1|hibcc|iccbba] [--ref-year YYYY] [--json] STRING
udicheck aidc HRI        (GS1 only)
udicheck hri PAYLOAD     (GS1 only)
udicheck rules [--json]
udicheck demo
```

Exit codes: 0 = no errors (warnings are allowed), 1 = one or more errors, 2 = usage error or unreadable file.
`--ref-year` sets the reference year for the GS1 century rule. The default is the current year.
`--allow-restricted` turns off UDI013 (the synthetic samples use a restricted GTIN range).
`--expired-before` turns on LBL007 (see "Expiry against a date"). It is off by default.

## Sample output

Real output of the demo from the GitHub Actions workflow (Linux job, artifact `samples`, file `ci-out/demo-output.txt`). In that run, 78 tests passed (70 unit, 8 command line) on Linux and Windows, and clippy was clean.

```
udicheck demo (options: --ref-year 2026 --allow-restricted)

$ udicheck parse --aidc ']d201020000000000151728113010DEMO-LOT-1001<GS>21DEMO-SN-0001'
agency: gs1
  [3] 01 GTIN: (01)02000000000015
  [19] 17 EXPIRY: (17)281130
  [27] 10 LOT: (10)DEMO-LOT-1001
  [43] 21 SERIAL: (21)DEMO-SN-0001

$ udicheck parse --aidc '+A999DEMO10010/$$3281130DEMOLOT1001/SDEMOSN0001T'
agency: hibcc
  [1] + PRIMARY DI: LIC A999 PCN DEMO1001 unit of measure 0
  [15] $$3 EXPIRY + LOT: expiry 2028-11-30, lot DEMOLOT1001
  [36] /S SERIAL: DEMOSN0001

$ udicheck parse --aidc '=/A9999DEMO10T0001=,000001=>028334&,1000000DEMOLOT00001'
agency: iccbba
  [0] =/ DI: A9999DEMO10T0001
  [18] =, SERIAL: 000001
  [26] => EXPIRY: 2028-11-29
  [34] &,1 LOT: 000000DEMOLOT00001

$ udicheck aidc '(01)02000000000015(17)281130(10)DEMO-LOT-1001(21)DEMO-SN-0001'
]d201020000000000151728113010DEMO-LOT-1001<GS>21DEMO-SN-0001

$ udicheck hri ']d201020000000000151728113010DEMO-LOT-1001<GS>21DEMO-SN-0001'
(01)02000000000015(17)281130(10)DEMO-LOT-1001(21)DEMO-SN-0001

$ udicheck check samples/labels.lbl
DEMO-LBL-002: UDI004 error: GTIN 02000000000023 has check digit 3, expected 2
DEMO-LBL-003: UDI005 error: AI (17) value '270230' is not a real YYMMDD date
DEMO-LBL-004: UDI006 error: AI (10) 'DEMO-LOT-ABCDEFGH-004' has 21 characters, maximum 20 (GS1: 20, set 82)
DEMO-LBL-005: UDI006 error: AI (10) 'DEMO-LOT#1005' has the bad character '#' (GS1: 20, set 82)
DEMO-LBL-006: LBL001 error: printed_expiry '11/30/2028' is not a real YYYY-MM-DD date (21 CFR 801.18)
DEMO-LBL-007: UDI008 error: 10 plain text 'DEMO-LOT-1007', payload 'DEMO-LOT-100721DEMO-SN-0007'; 21 in plain text only
DEMO-LBL-008: LBL003 error: printed_lot is printed, but the UDI has no lot element (21 CFR 801.40(b))
DEMO-LBL-009: UDI010 error: <FNC1> at payload position 42; only a leading <FNC1> is allowed
DEMO-LBL-010: UDI011 warning: AI 01 is element 2 of 4, not the first
DEMO-LBL-012: UDI012 error: 21 appears more than once
DEMO-LBL-014: HIB001 error: check character is 'X', expected '+'
DEMO-LBL-015: LBL002 error: printed_expiry 2028-12-31 differs from the encoded expiry 2028-11-30
DEMO-LBL-017: ICB001 error: &,1 LOT '00000DEMOLOT00017' must be 18 characters A-Z/0-9
DEMO-LBL-018: UDI005 error: => EXPIRY '028367' is not a real YYYJJJ date
18 label(s), 13 error(s), 1 warning(s)
```

Text lines have the form `LABEL-ID: RULE SEVERITY: message`. The last line is
`N label(s), E error(s), W warning(s)`.

The demo now ends with three more commands (Round 1 features). This part is the expected output from the
code and the tests in `tests/cli_extra.rs`; it is not yet copied from a CI run. The `rules` list is cut here.

```
$ udicheck hri ']d2010200000000001510DEMO(10)LOT<GS>21DEMO-SN-0001'
(01)02000000000015(10)DEMO\(10\)LOT(21)DEMO-SN-0001

$ udicheck check --expired-before 2028-12-01 samples/labels_extra.lbl
DEMO-XTR-001: LBL007 warning: encoded expiry 2028-11-30 is before 2028-12-01
DEMO-XTR-002: UDI001 error: bad escape at position 26
DEMO-XTR-004: HIB001 error: check character is '0', expected ' '
DEMO-XTR-005: LBL007 warning: encoded expiry 2028-11-30 is before 2028-12-01
6 label(s), 2 error(s), 2 warning(s)

$ udicheck rules
UDI001 error FDA UDI formats v1.4
UDI002 error GS1 GenSpecs R26.0
...
LBL007 warning GS1 GSCN 21-040 (day 00); FDA v1.4
```

## Label record format

A label record file (`.lbl`) is UTF-8 text. Lines that start with `#` are comments. Blank lines are ignored.
Keys are case sensitive. An unknown key gives exit code 2.

```
[label DEMO-LBL-001]
udi_hri = (01)02000000000015(17)281130(10)DEMO-LOT-1001(21)DEMO-SN-0001
udi_aidc = ]d201020000000000151728113010DEMO-LOT-1001<GS>21DEMO-SN-0001
printed_expiry = 2028-11-30
printed_lot = DEMO-LOT-1001
printed_serial = DEMO-SN-0001
```

| Key | Meaning |
|---|---|
| `udi_hri` | Plain-text UDI as printed under the barcode |
| `udi_aidc` | Barcode payload text (see "Payload notation") |
| `printed_expiry`, `printed_mfg` | Printed dates, `YYYY-MM-DD` |
| `printed_lot`, `printed_serial` | Printed lot and serial number |
| `agency` | Optional: `gs1`, `hibcc`, or `iccbba`. If it is not set, the tool detects the agency from the first characters |

Agency detection: `(`, `]d2`, or `<FNC1>` means GS1; `+` means HIBCC; `=` or `&` means ICCBBA.
Any other start gives UDI001 "unknown issuing agency format". The tool does not guess.

For HIBCC and ICCBBA, `udi_hri` and `udi_aidc` hold the same data string.
Spaces between ICCBBA elements in `udi_hri` are ignored.

### Quoted values

An unquoted value is trimmed at both ends. A value in double quotes keeps every character inside the quotes,
so a HIBCC check character that is a space is not lost:

```
udi_hri = "+A999DEMO10780 "
printed_lot = "DEMO\"LOT"
```

Inside quotes, `\"` is a double quote and `\\` is one backslash. A backslash before any other character stays
as it is, so `"(10)A\(B"` keeps the HRI escape `\(`. A value with an opening quote and no closing quote, or with
text after the closing quote, gives exit code 2 with the line number. A quote that is not the first character
of a value is data. Sample records: `samples/labels_extra.lbl` (DEMO-XTR-003, 004, 006).

### Parentheses in GS1 plain text

In GS1 `udi_hri` values and in GS1 `parse` and `aidc` input, `\(`, `\)`, and `\\` mean a literal `(`, `)`, and `\`.
A backslash before any other character gives UDI001 `bad escape at position N` (N counts from 0).
A `(` that is not escaped works as before: it is data unless 2 to 4 digits and `)` follow it.
`hri` escapes these three characters in its output, so `aidc` of the `hri` output gives the original payload:

```
$ udicheck hri "]d2010200000000001510A(10)B<GS>21SN1"
(01)02000000000015(10)A\(10\)B(21)SN1
```

The escapes are a notation of this tool for typed input, not a GS1 rule. The `text` field in `parse` and JSON
output shows the value without escapes. Payload text (`udi_aidc`, `parse --aidc`) has no escapes.

## GS1

Application identifiers (AIs) in scope:

| AI | Name | Format | Use |
|---|---|---|---|
| 01 | GTIN | N14 | Device identifier |
| 11 | PROD DATE | N6 (YYMMDD) | Production identifier |
| 17 | EXPIRY | N6 (YYMMDD) | Production identifier |
| 10 | LOT | X..20 | Production identifier |
| 21 | SERIAL | X..20 | Production identifier |
| 30 | VAR. COUNT | N..8 | Known, not a UDI part (UDI007) |
| 240 | ADDITIONAL ID | X..30 | Known, not a UDI part (UDI007) |

Worked example:

```
$ udicheck aidc "(01)02000000000015(17)281130(10)DEMO-LOT-1001(21)DEMO-SN-0001"
]d201020000000000151728113010DEMO-LOT-1001<GS>21DEMO-SN-0001
```

AI 01 and AI 17 have a fixed length, so they need no separator. AI 10 has a variable length and is not last,
so a GS follows it. AI 21 is last, so no GS follows it. `hri` does the reverse and puts AI 01 first.

Check digit: weights 3, 1, 3, 1 ... from the right over the first 13 digits; `check = (10 - sum mod 10) mod 10`.
For `0200000000001` the sum is 5, so the check digit is 5.

Century rule (GS1 General Specifications 7.12): `d = YY - (ref_year mod 100)`. If d is 51 to 99, the year is in
the previous century. If d is -99 to -50, the year is in the next century. Day `00` means "month only".

## HIBCC

Primary structure: `+` + LIC (4 characters: A-Z, then 3 A-Z/0-9) + PCN (1-18 A-Z/0-9) + unit of measure (1 digit).
A combined string is primary + `/` + secondary + optional supplements + one modulo 43 check character.

| Flag | Data after the flag |
|---|---|
| `$` | lot (backward compatibility only, HIB003) |
| `$$` | MMYY expiry (month only) + lot |
| `$$2` | MMDDYY + lot |
| `$$3` | YYMMDD + lot |
| `$$4` | YYMMDDHH + lot |
| `$$5` | YYJJJ + lot |
| `$$6` | YYJJJHH + lot |
| `$$7` | lot only |
| `$+`, `$$+`, `$$+2` to `$$+7` | the same forms with a serial number |
| `/S` | supplemental serial number |
| `/16D` | manufacturing date YYYYMMDD |
| `/14D` | expiry date YYYYMMDD |

Two-digit years mean 20YY. Modulo 43: each character has a value (0-9 = 0-9, A-Z = 10-35, `-` 36, `.` 37,
space 38, `$` 39, `/` 40, `+` 41, `%` 42). The check character is the character for (sum of all values before it) mod 43.

Worked example:

```
$ udicheck parse --aidc "+A999DEMO10010/$$3281130DEMOLOT1001/SDEMOSN0001T"
```

LIC `A999`, PCN `DEMO1001`, unit of measure `0`; `$$3` gives expiry 2028-11-30 and lot `DEMOLOT1001`;
`/S` gives serial `DEMOSN0001`; the check character is `T`. The public test vector `+A123BJC5D6E71` gives `G`.

## ICCBBA (ISBT 128 for medical devices)

| Data identifier | Content | Length |
|---|---|---|
| `=/` | DI (FIN + product code) | 16 A-Z/0-9 |
| `=,` | serial number | 6 |
| `=` + A-Z/0-9 | DIN | 15 |
| `=>` | expiry YYYJJJ | 6 digits |
| `=}` | manufacturing date YYYJJJ | 6 digits |
| `&,1` | lot | 18 |

YYYJJJ means year 2000 + YYY and day of year JJJ. The DI comes first.

Worked example: `=/A9999DEMO10T0001=,000001=>028334&,1000000DEMOLOT00001` has DI `A9999DEMO10T0001`,
serial `000001`, expiry day 334 of 2028 (2028-11-29, a leap year), and lot `000000DEMOLOT00001`.

## Rules

| ID | Severity | Fires when | Source |
|---|---|---|---|
| UDI001 | error | Plain-text UDI cannot be parsed (no known agency start, unknown AI or flag, empty value) | FDA UDI formats v1.4 |
| UDI002 | error | GS1 payload cannot be parsed (unknown AI, value too long for AI 30 or 240, truncated fixed field, empty value) | GS1 GenSpecs R26.0 |
| UDI003 | error | No device identifier (GS1 AI 01, HIBCC primary, ICCBBA `=/`) | 21 CFR 830.20 |
| UDI004 | error | GS1 AI 01 not 14 digits or wrong check digit (message gives the expected digit) | GS1 GenSpecs R26.0 |
| UDI005 | error | A date is not a real date (any agency; JJJ outside 1..365/366; hour over 23) | GS1 GenSpecs 7.12; FDA v1.4 |
| UDI006 | error | Lot or serial too long or with a bad character (GS1: 20, set 82; HIBCC: 18, A-Z/0-9) | GS1 GenSpecs 7.11; FDA v1.4 |
| UDI007 | warning | GS1 AI 30 or 240 in the UDI (not a production identifier) | GS1 GenSpecs R26.0 |
| UDI008 | error | Plain text and payload hold different elements or values (each difference is listed) | 21 CFR 801.40 |
| UDI009 | warning | GS1 payload: trailing GS, GS after a fixed-length value, or a symbology identifier other than `]d2` | GS1 GenSpecs R26.0 |
| UDI010 | error | GS1 payload: `<FNC1>` anywhere but first, or no symbology identifier and no leading `<FNC1>` | GS1 GenSpecs R26.0 |
| UDI011 | warning | The DI is not the first element (GS1 and ICCBBA) | GS1 GenSpecs R26.0; ICCBBA ST-011 |
| UDI012 | error | The same AI, flag, or data identifier appears twice | GS1 GenSpecs R26.0 |
| UDI013 | warning | GS1 GTIN in a restricted circulation range (digits 2-3 = `02`, or digit 2 = `2`). Off with `--allow-restricted` | GS1 GenSpecs R26.0 |
| HIB001 | error | HIBCC check character wrong (message gives the expected character) | ANSI/HIBC 2.5 Appendix B |
| HIB002 | error | HIBCC LIC first character not A-Z, PCN empty or over 18 (or a bad character), or unit of measure not a digit | ANSI/HIBC 2.6; FDA v1.4 |
| HIB003 | warning | HIBCC `$` or `$+` form (FDA format table v1.4 lists them for backward compatibility only) | FDA v1.4 |
| ICB001 | error | ICCBBA field shorter or longer than its fixed length, or a character outside A-Z/0-9 | FDA v1.4; ICCBBA ST-011 |
| ICB002 | error | ICCBBA string has text that is not a known data identifier (`=)` and `&)` are out of scope) | FDA v1.4 |
| LBL001 | error | A `printed_expiry` or `printed_mfg` value is not `YYYY-MM-DD` | 21 CFR 801.18 |
| LBL002 | error | Printed date differs from the encoded date. Month-only dates compare year and month | 21 CFR 801.18 |
| LBL003 | error | The label prints a lot, serial, expiry, or mfg date, but the UDI has no matching element | 21 CFR 801.40(b) |
| LBL004 | warning | The UDI has a lot, serial, mfg, or expiry element, but the label prints no matching field | 21 CFR 801.40(b) |
| LBL005 | error | Printed lot or serial differs from the encoded one | 21 CFR 801.40 |
| LBL006 | error | The record has no `udi_hri` or no `udi_aidc` | 21 CFR 801.40(a) |
| LBL007 | warning | Only with `check --expired-before DATE`: the encoded expiry is before DATE. A month-only expiry uses the last day of the month | GS1 GSCN 21-040 (day 00); FDA v1.4 |

`udicheck rules` prints this table as `ID SEVERITY source`, one line per rule, in the same order
(`--json` gives `{"rules":[{"id":...,"severity":...,"source":...}]}`). The list comes from one static table in
`src/common.rs`; a unit test checks that every rule ID in the source is in it, and a CLI test checks it against
this README table.

### Expiry against a date

`check --expired-before YYYY-MM-DD` adds LBL007 `encoded expiry YYYY-MM-DD is before YYYY-MM-DD` for each label
whose encoded expiry (AI 17, HIBCC expiry, ICCBBA `=>`) is before the given date. The same day does not fire.
A month-only expiry (GS1 day `00`, HIBCC `$$` MMYY) counts as the last day of the month. This follows the older
GS1 rule (day `00` is "interpreted as the last day of the noted month") that GSCN 21-040 changed for regulated
healthcare from 2025. The GSCN PDF itself was not readable here (HTTP 403); the rule text was confirmed from
GS1 Sweden and GS1 UK notices about the change. A date that is not a real
`YYYY-MM-DD` gives exit code 2. Without the option, LBL007 never fires, so old output does not change.

Element mapping for the LBL rules: expiry = AI 17, the HIBCC date in `$$`/`$$+` forms or `/14D`, ICCBBA `=>`;
mfg = AI 11, `/16D`, `=}`; lot = AI 10, HIBCC lot, `&,1`; serial = AI 21, HIBCC serial or `/S`, `=,`.
The DIN is not mapped.

## Payload notation

The payload is the data in the barcode, written as text:

- `]d2` is the GS1 DataMatrix symbology identifier. Another identifier (for example `]C1`) gives UDI009.
- `<FNC1>` is the FNC1 character. It is allowed only at the start.
- `<GS>` or the byte 0x1D is the group separator after a variable-length value.

## Out of scope

Image decoding, barcode drawing, and print grading; GUDID lookups; company prefix, LIC, or FIN ownership;
GS1 Digital Link URIs; HIBCC separate secondary symbols (link character), quantity, and other supplemental fields;
ISBT 128 blood bag structures (`=)`, `&)`), keyboard check characters (ISO 7064), and DIN content rules.

## Design notes

- Standard library only; `[dependencies]` is empty. One binary, five modules: `common`, `gs1`, `hibcc`, `iccbba`, `label`.
- Each text form is read into elements `{ai, value, pos}`. For HIBCC and ICCBBA, `ai` holds the flag or data identifier.
- Syntax findings belong to one text form (GS1 plain text or payload). Content findings come from one form only
  (the plain text, unless only the payload reads), so a problem is not reported two times. UDI008 compares the forms.
- If a form does not parse (UDI001, UDI002, ICB002, or an unreadable HIBCC segment), UDI008 and the LBL rules are skipped.
- A lot or serial over 20 characters in a GS1 payload is UDI006, not UDI002. A missing GS after a lot therefore
  shows as UDI008 (sample record 007).
- UDI010 for a missing start: any symbology identifier (`]` + 2 characters) counts as a start; a non-`]d2`
  identifier is a UDI009 warning.
- `parse` has no `--allow-restricted` option, so it reports UDI013 for restricted GTINs. `demo` uses the
  internal options `--ref-year 2026 --allow-restricted`.

## Limits

- HRI parentheses: an unescaped `(` in a value is read as data unless it is followed by 2 to 4 digits and `)`.
  Write `\(` to make it data in all cases (see "Parentheses in GS1 plain text").
- The `.lbl` reader trims each unquoted value. Put a value in double quotes to keep a trailing space.
- The tool checks format only. It does not verify that a GTIN, LIC, or FIN belongs to the labeler.
- The tool checks an expiry against a date only with `--expired-before`. It does not use today's date.
- GS1 GSCN 21-040 says that day `00` in AI 17 is not valid for regulated healthcare products from
  1 January 2025. The tool accepts day `00` as month only and does not flag it.

## No compliance claim

This tool does not make a label compliant and does not say that a label complies with any regulation.
It finds format and consistency problems for a human reviewer. A label review needs a qualified person and
your own quality system.

## References

- GS1 General Specifications, Release 26.0, January 2026: 3.4.1, 3.4.2, 3.4.7, 3.5.2, 7.8.4, 7.8.6, 7.11, 7.12, 2.1.1.8, 5.6.
- FDA "UDI Formats by FDA-Accredited Issuing Agency", Version 1.4, September 1, 2025: HIBCC and ICCBBA tables.
- ANSI/HIBC 2.6-2016; modulo 43 table and example from HIBCC "Mod-43 Check Character" (ANSI/HIBC 2.5-2015 Appendix B).
- ICCBBA ST-011 "Coding and Labeling of Medical Devices Using ISBT 128", Version 1.9.0, April 2024 (not read in full).
- GS1 GSCN 21-040 "Healthcare expiration date" (gs1.org/docs/barcodes/GSCN_21-040_HealthcareExpDate.pdf): day `00` history.
- 21 CFR 801.18, 801.40, 830.20 (eCFR as of 2026-11-25). FDA "Form and Content of the UDI", July 2021.
- ISO/IEC 16022 and ISO/IEC 15459: edition not verified.

## Data

All data in this repository is synthetic. GTINs use the restricted range `0200000000xxxx`, the HIBCC LIC is the
public example `A999`, and the ICCBBA FIN is the FDA example `A9999`. No real product, company, or person is named.

## License

MIT. See `LICENSE`.

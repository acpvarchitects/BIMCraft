//! A Shapefile's table (.dbf), dBASE III's layout as the Shapefile description refers to it: a header, a field's description in
//! 32 bytes each, and rows of one width, each beginning with whether it is deleted. Only what names layers is read: text,
//! numbers, dates and logicals. How the text is written is said by a .cpg beside it, else by the header's language byte; a
//! table that doesn't say is read as UTF-8 when all of it is, else as Windows-1252, and the reply says it was a guess. The
//! language bytes are those of the table "DBF File Structure" of the ASB Programmer's Guide, published with Shapelib's
//! documentation (codepage.html).

use encoding_rs::{Encoding, UTF_8, WINDOWS_1252};
use serde_json::Value;

use super::{MAX_NAME, clean};

/// A column: its name as the file has it, its type's letter, and where it is in a row.
pub struct Field<'a> {
    name: &'a [u8],
    kind: u8,
    at: usize,
    len: usize,
}

pub struct Table<'a> {
    pub fields: Vec<Field<'a>>,
    /// How many rows it has, the deleted too.
    pub count: usize,
    rows: &'a [u8],
    /// The bytes of a row.
    wide: usize,
    language: u8,
}

fn u16_at(b: &[u8], at: usize) -> Option<usize> {
    b.get(at..at + 2)?.try_into().ok().map(u16::from_le_bytes).map(usize::from)
}

/// `b` without the blanks and zeros a field is filled up with.
fn trimmed(b: &[u8]) -> &[u8] {
    let ink = |c: &u8| !matches!(c, 0 | b' ');
    let first = b.iter().position(ink).unwrap_or(b.len());
    let last = b.iter().rposition(ink).map_or(first, |i| i + 1);
    b.get(first..last).unwrap_or_default()
}

/// The table `bytes` are, its rows where they lie.
pub fn read(bytes: &[u8]) -> Result<Table<'_>, String> {
    let cut = || "its .dbf is cut short".to_string();
    let header = bytes.get(..32).ok_or_else(cut)?;
    if header.first().is_some_and(|v| v & 7 == 4) {
        return Err("its .dbf is a dBASE 7 table, which this doesn't read".into());
    }
    let count = header.get(4..8).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes).ok_or_else(cut)?;
    let (start, wide) = (u16_at(header, 8).ok_or_else(cut)?, u16_at(header, 10).ok_or_else(cut)?);
    let described = bytes.get(32..start).ok_or_else(cut)?;
    let mut fields: Vec<Field> = Vec::new();
    for f in described.chunks(32) {
        if f.first() == Some(&13) {
            break;
        }
        let Some(name) = f.get(..11) else { break };
        let name = name.split(|b| *b == 0).next().unwrap_or_default();
        let (kind, len) = f.get(11).zip(f.get(16)).ok_or_else(cut)?;
        // Long text has the rest of its length where a number has its decimals: known by the rows' width, below.
        fields.push(Field { name: name.trim_ascii_end(), kind: kind.to_ascii_uppercase(), at: 0, len: usize::from(*len) });
    }
    if fields.is_empty() {
        return Err("its .dbf describes no fields this reads".into());
    }
    let total = |fields: &[Field]| 1 + fields.iter().map(|f| f.len).sum::<usize>();
    if total(&fields) != wide {
        for (f, d) in fields.iter_mut().zip(described.chunks(32)).filter(|(f, _)| f.kind == b'C') {
            f.len += 256 * d.get(17).map_or(0, |n| usize::from(*n));
        }
    }
    if total(&fields) != wide {
        return Err("its .dbf has fields that don't add up to its rows".into());
    }
    let mut at = 1;
    for f in &mut fields {
        f.at = at;
        at += f.len;
    }
    let rows = bytes.get(start..).ok_or_else(cut)?;
    let holds = rows.len() / wide;
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    if count > holds {
        return Err(format!("its .dbf says it has {count} rows and holds {holds}"));
    }
    Ok(Table { fields, count, rows, wide, language: header.get(29).copied().unwrap_or(0) })
}

impl Table<'_> {
    fn row(&self, i: usize) -> Option<&[u8]> {
        self.rows.get(i.checked_mul(self.wide)?..)?.get(..self.wide)
    }

    pub fn deleted(&self, i: usize) -> bool {
        self.row(i).and_then(<[u8]>::first) == Some(&b'*')
    }

    /// What row `i` has in `field`, as a GeoJSON of the same table would say it: none when it is empty or can't be read.
    pub fn value(&self, i: usize, field: &Field, text: &mut Text) -> Option<String> {
        let bytes = trimmed(self.row(i)?.get(field.at..field.at + field.len)?);
        if field.kind == b'C' {
            return Some(clean(&text.read(bytes), MAX_NAME)).filter(|t| !t.is_empty());
        }
        let t = std::str::from_utf8(bytes).ok().filter(|t| !t.is_empty())?;
        match field.kind {
            b'D' => {
                let plain = t.len() == 8 && t.bytes().all(|b| b.is_ascii_digit()) && t != "00000000";
                plain.then(|| format!("{}-{}-{}", &t[..4], &t[4..6], &t[6..]))
            }
            b'L' => match t {
                "T" | "t" | "Y" | "y" => Some("true".into()),
                "F" | "f" | "N" | "n" => Some("false".into()),
                _ => None,
            },
            _ => match t.parse::<i64>() {
                Ok(n) => Some(n.to_string()),
                // One of stars was too wide for its field, and says nothing.
                Err(_) => t.parse::<f64>().ok().filter(|n| n.is_finite()).map(|n| Value::from(n).to_string()),
            },
        }
    }

    /// Whether `field`'s values name layers.
    pub fn names_layers(field: &Field) -> bool {
        matches!(field.kind, b'C' | b'N' | b'F' | b'D' | b'L')
    }

    /// How the table's text is written, by the .cpg beside it (`cpg`), its language byte, or a guess.
    pub fn text(&self, cpg: Option<&[u8]>) -> Text {
        let said = cpg
            .map(|c| String::from_utf8_lossy(c.get(..64).unwrap_or(c)).trim_matches(['\u{feff}', '\0', ' ', '\r', '\n', '\t']).to_string());
        let said = said.filter(|t| !t.is_empty());
        if let Some(enc) = said.as_deref().and_then(labelled) {
            return Text { enc, guess: None, accents: false, broken: false };
        }
        let page = language_page(self.language);
        let by_byte = page.and_then(encoding);
        let settles = "a .cpg file beside it with the encoding's name settles it";
        let again = "save the Shapefile again with its text in UTF-8 in a GIS program";
        let guess = match (&said, page, self.language) {
            (Some(t), ..) => Some((
                format!("its .cpg says `{}`, which this version can't read", clean(t, 40)),
                format!("correct it if it is wrong, or {again}"),
            )),
            (None, Some(_), _) if by_byte.is_some() => None,
            (None, Some(page), _) => Some((format!("its .dbf says code page {page}, which this version can't read"), again.into())),
            (None, None, 0) => Some(("its .dbf doesn't say how its text is written".into(), settles.into())),
            (None, None, OWN_PAGE) => {
                Some(("its .dbf says only that its text is in the code page of the computer that wrote it".into(), settles.into()))
            }
            (None, None, byte) => Some((format!("its .dbf's language byte {byte:#04x} isn't one this version knows"), settles.into())),
        };
        let enc = by_byte.unwrap_or_else(|| if self.all_utf8() { UTF_8 } else { WINDOWS_1252 });
        Text { enc, guess, accents: false, broken: false }
    }

    /// Whether every name and text of it is UTF-8, but for a letter cut in two at the end of a field it fills: Windows-1252's
    /// `Città` ends as such a letter begins, with room after it.
    fn all_utf8(&self) -> bool {
        let good = |b: &[u8], full: bool| std::str::from_utf8(b).map_or_else(|e| full && e.error_len().is_none(), |_| true);
        let texts: Vec<&Field> = self.fields.iter().filter(|f| f.kind == b'C').collect();
        self.fields.iter().all(|f| good(f.name, f.name.len() >= 10))
            && (0..self.count)
                .filter_map(|i| self.row(i))
                .all(|r| texts.iter().filter_map(|f| r.get(f.at..f.at + f.len)).all(|v| good(trimmed(v), trimmed(v).last() == v.last())))
    }
}

impl Field<'_> {
    pub fn name(&self, text: &mut Text) -> String {
        text.read(self.name)
    }
}

/// How a table's text is written, and what reading it met.
pub struct Text {
    enc: &'static Encoding,
    /// Why the encoding is a guess, when it is, and what would settle it.
    guess: Option<(String, String)>,
    /// Whether any text read was past plain ASCII, which is the same in all of them.
    accents: bool,
    /// Whether some of it wasn't in the encoding.
    broken: bool,
}

impl Text {
    fn read(&mut self, bytes: &[u8]) -> String {
        let cut = std::str::from_utf8(bytes).err().filter(|e| self.enc == UTF_8 && e.error_len().is_none());
        self.accents |= !bytes.is_ascii();
        let bytes = cut.and_then(|e| bytes.get(..e.valid_up_to())).unwrap_or(bytes);
        let (text, broken) = self.enc.decode_without_bom_handling(bytes);
        self.broken |= broken;
        text.into_owned()
    }

    /// What a reply says of it, if anything.
    pub fn note(&self) -> Option<String> {
        let enc = self.enc.name();
        match &self.guess {
            Some((why, fix)) if self.accents => Some(format!("{why}: its accents were read as {enc}, a guess; {fix}")),
            None if self.broken => {
                Some(format!("some of its .dbf's text isn't {enc}, as it says: a \u{fffd} stands for what couldn't be read"))
            }
            _ => None,
        }
    }
}

/// The encoding a .cpg's text names: a label of the web's (`UTF-8`, `ISO-8859-1`, `Big5`), or a code page's number, bare or after
/// `ANSI`, `CP` or `OEM`.
fn labelled(text: &str) -> Option<&'static Encoding> {
    let plain: String = text.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect();
    let number = ["ansi", "windows", "cp", "oem", "ibm", "ms", "dos"].iter().find_map(|p| plain.strip_prefix(p)).unwrap_or(&plain);
    Encoding::for_label(text.as_bytes())
        .or_else(|| Encoding::for_label(plain.as_bytes()))
        .or_else(|| number.parse().ok().and_then(encoding))
        // ESRI's numbers for ISO 8859's parts: 88591, 885915.
        .or_else(|| number.starts_with("8859").then(|| Encoding::for_label(format!("iso{number}").as_bytes())).flatten())
        // A table's layout is ASCII's: UTF-16 can't be in it.
        .filter(|e| e.is_ascii_compatible())
}

/// The encoding of Windows' code page `page`, where there is a decoder for it: the DOS pages have none but the Cyrillic.
fn encoding(page: u32) -> Option<&'static Encoding> {
    match page {
        866 => crate::dxf::page("DOS866"),
        10000 => crate::dxf::page("MACINTOSH"),
        n => crate::dxf::page(&format!("ANSI_{n}")),
    }
}

/// The language byte of a table in Windows' own code page where it was written, whichever that was.
const OWN_PAGE: u8 = 0x57;

/// The code page a header's language byte stands for, as dBASE's and FoxPro's language drivers are numbered.
fn language_page(byte: u8) -> Option<u32> {
    Some(match byte {
        0x01 | 0x09 | 0x0b | 0x0d | 0x0f | 0x11 | 0x15 | 0x18 | 0x19 | 0x1b => 437,
        0x02 | 0x0a | 0x0e | 0x10 | 0x12 | 0x14 | 0x16 | 0x1a | 0x1d | 0x25 | 0x37 => 850,
        0x1f | 0x22 | 0x23 | 0x40 | 0x64 => 852,
        0x03 | 0x58 | 0x59 => 1252,
        0x04 => 10000,
        0x08 | 0x17 | 0x66 => 865,
        0x26 | 0x65 => 866,
        0x13 | 0x7b => 932,
        0x4d | 0x7a => 936,
        0x4e | 0x79 => 949,
        0x4f | 0x78 => 950,
        0x50 | 0x7c => 874,
        0x7d => 1255,
        0x7e => 1256,
        0xc8 => 1250,
        0xc9 => 1251,
        0xca => 1254,
        0xcb => 1253,
        0xcc => 1257,
        _ => return None,
    })
}

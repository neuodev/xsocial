//! The text of the Word, PowerPoint and Excel files the user sends the agent (src/uploads.rs),
//! which Claude's Read can't open: the app takes it out as the file is kept, and writes it beside
//! it for Claude to read (state.rs, `write_files`). Each such file is a ZIP of XML parts (Office
//! Open XML); the text is what those parts hold, read in the order the file shows it:
//!
//! | file                | text                                                      |
//! | ------------------- | --------------------------------------------------------- |
//! | a document (.docx)  | its paragraphs, a line each, tables' cells too            |
//! | a deck (.pptx)      | each slide in the deck's order, "Slide 2" over its text    |
//! | a workbook (.xlsx)  | each sheet, "Sheet: Q3" over its rows, cells tab-separated |
//!
//! Left out: the pictures in them, a cell's formula (its value as last saved is read), and the
//! old binary formats (.doc, .ppt, .xls), which aren't ZIPs.
//!
//! Pure: bytes in, text out, so it is tested without a file or a window.

use std::io::{Cursor, Read};

use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use zip::ZipArchive;

/// The most bytes a part is read up to, unpacked: a part over it is refused, so a small file
/// that unpacks to gigabytes (a "zip bomb") can't fill the memory.
const MAX_PART: u64 = 64 * 1024 * 1024;

/// The most characters of text kept of a file; past it, the text is cut, saying so.
pub const MAX_TEXT: usize = 2_000_000;

/// What kind of Office file a file is, by its name's extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Office {
    Document,
    Deck,
    Workbook,
}

/// The kind of Office file `name` names, whatever its case; none for any other file.
///
///   "Q3 plan.DOCX" → Document; "deck.pptx" → Deck; "budget.xlsm" → Workbook;
///   "notes.pdf", "old.doc", "README" → none
pub fn kind_of(name: &str) -> Option<Office> {
    let (_, extension) = name.rsplit_once('.')?;
    match extension.to_ascii_lowercase().as_str() {
        "docx" | "docm" => Some(Office::Document),
        "pptx" | "pptm" => Some(Office::Deck),
        "xlsx" | "xlsm" => Some(Office::Workbook),
        _ => None,
    }
}

/// The text of an Office file of `kind`, from its bytes, cut past [`MAX_TEXT`] characters;
/// refused, saying why, for one that isn't a valid file of its kind.
pub fn text_of(kind: Office, bytes: &[u8]) -> Result<String, String> {
    let mut archive =
        ZipArchive::new(Cursor::new(bytes)).map_err(|_| "it isn't a valid Office file")?;
    let text = match kind {
        Office::Document => document_text(&part(&mut archive, "word/document.xml")?)?,
        Office::Deck => deck_text(&mut archive)?,
        Office::Workbook => workbook_text(&mut archive)?,
    };
    Ok(cut(text))
}

/// An Office file, opened.
type Archive<'a> = ZipArchive<Cursor<&'a [u8]>>;

// One part of the file, by its path in it, as text; refused when the file has none, or it
// unpacks to more than [`MAX_PART`].
fn part(archive: &mut Archive, name: &str) -> Result<String, String> {
    let entry = archive
        .by_name(name)
        .map_err(|_| format!("it has no {name}"))?;
    let mut text = String::new();
    entry
        .take(MAX_PART + 1)
        .read_to_string(&mut text)
        .map_err(|error| format!("its {name} could not be read: {error}"))?;
    if text.len() as u64 > MAX_PART {
        return Err(format!("its {name} unpacks to over 64 MB"));
    }
    Ok(text)
}

/// A document's text: each paragraph on a line, a tab and a line break where the text has one.
///
///   <w:p><w:r><w:t>Q3 plan</w:t></w:r></w:p><w:p><w:r><w:t>Hire</w:t><w:tab/><w:t>2</w:t></w:r></w:p>
///     → "Q3 plan\nHire\t2\n"
pub fn document_text(xml: &str) -> Result<String, String> {
    let mut text = String::new();
    let mut in_text = false;
    // A paragraph's tab stops (<w:tabs><w:tab …/></w:tabs>) aren't tabs in its text.
    let mut in_stops = false;
    walk(xml, |met| match met {
        Met::Open(tag) => match tag.local_name().as_ref() {
            "t" => in_text = true,
            "tabs" => in_stops = true,
            "tab" if !in_stops => text.push('\t'),
            "br" | "cr" => text.push('\n'),
            _ => {}
        },
        Met::Close(name) => match name {
            "t" => in_text = false,
            "tabs" => in_stops = false,
            "p" => text.push('\n'),
            _ => {}
        },
        Met::Text(words) if in_text => text.push_str(words),
        Met::Text(_) => {}
    })?;
    Ok(text)
}

// A deck's text: its slides in the deck's order (`ppt/presentation.xml`'s list), each "Slide N"
// over its text, a blank line between them.
fn deck_text(archive: &mut Archive) -> Result<String, String> {
    let slides = ordered(
        archive,
        "ppt/presentation.xml",
        "ppt/_rels/presentation.xml.rels",
        "sldId",
    )?;
    let mut text = Vec::new();
    for (number, (_, path)) in (1..).zip(slides) {
        text.push(format!(
            "Slide {number}\n{}",
            slide_text(&part(archive, &path)?)?
        ));
    }
    Ok(text.join("\n"))
}

/// A slide's text: each paragraph of its shapes on a line.
///
///   <a:p><a:r><a:t>Why we hire slowly</a:t></a:r></a:p> → "Why we hire slowly\n"
pub fn slide_text(xml: &str) -> Result<String, String> {
    let mut text = String::new();
    let mut in_text = false;
    walk(xml, |met| match met {
        Met::Open(tag) => match tag.local_name().as_ref() {
            "t" => in_text = true,
            "br" => text.push('\n'),
            _ => {}
        },
        Met::Close(name) => match name {
            "t" => in_text = false,
            "p" => text.push('\n'),
            _ => {}
        },
        Met::Text(words) if in_text => text.push_str(words),
        Met::Text(_) => {}
    })?;
    Ok(text)
}

// A workbook's text: its sheets in the workbook's order, each "Sheet: <name>" over its rows,
// a blank line between them; the texts its cells share read first (`xl/sharedStrings.xml`, none
// in a workbook of numbers only).
fn workbook_text(archive: &mut Archive) -> Result<String, String> {
    let has_shared = archive
        .file_names()
        .any(|name| name == "xl/sharedStrings.xml");
    let shared = if has_shared {
        shared_strings(&part(archive, "xl/sharedStrings.xml")?)?
    } else {
        Vec::new()
    };
    let sheets = ordered(
        archive,
        "xl/workbook.xml",
        "xl/_rels/workbook.xml.rels",
        "sheet",
    )?;
    let mut text = Vec::new();
    for (name, path) in sheets {
        let rows = sheet_text(&part(archive, &path)?, &shared)?;
        text.push(format!("Sheet: {name}\n{rows}"));
    }
    Ok(text.join("\n"))
}

/// The texts a workbook's cells share, in order, each its runs joined (its phonetic guide, a
/// reading aid for Japanese, left out).
///
///   <si><t>Region</t></si><si><r><t>Q3 </t></r><r><t>total</t></r></si> → ["Region", "Q3 total"]
pub fn shared_strings(xml: &str) -> Result<Vec<String>, String> {
    let mut strings = Vec::new();
    let mut current = String::new();
    let mut in_text = false;
    let mut in_guide = false;
    walk(xml, |met| match met {
        Met::Open(tag) => match tag.local_name().as_ref() {
            "t" => in_text = true,
            "rPh" => in_guide = true,
            _ => {}
        },
        Met::Close(name) => match name {
            "t" => in_text = false,
            "rPh" => in_guide = false,
            "si" => strings.push(std::mem::take(&mut current)),
            _ => {}
        },
        Met::Text(words) if in_text && !in_guide => current.push_str(words),
        Met::Text(_) => {}
    })?;
    Ok(strings)
}

/// A sheet's rows, a line each, its cells tab-separated in their columns (an empty cell between
/// two as an empty place), rows with nothing left out. A cell is its value as last saved: a
/// shared text by its place in `shared`, a text of its own, TRUE or FALSE, or a number as written.
///
///   <row><c r="A1" t="s"><v>0</v></c><c r="C1"><v>42</v></c></row>, shared ["Region"]
///     → "Region\t\t42\n"
pub fn sheet_text(xml: &str, shared: &[String]) -> Result<String, String> {
    let mut text = String::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell = Cell::default();
    // In a cell's value (<v>) or its own text (<is><t>), not its formula (<f>).
    let mut in_value = false;
    walk(xml, |met| match met {
        Met::Open(tag) => match tag.local_name().as_ref() {
            "c" => {
                cell = Cell {
                    column: attribute(tag, "r").and_then(|place| column_of(&place)),
                    kind: attribute(tag, "t"),
                    value: String::new(),
                };
            }
            "v" | "t" => in_value = true,
            _ => {}
        },
        Met::Close(name) => match name {
            "v" | "t" => in_value = false,
            "c" => place(&mut row, std::mem::take(&mut cell), shared),
            "row" => {
                let line = std::mem::take(&mut row).join("\t");
                if !line.trim().is_empty() {
                    text.push_str(line.trim_end_matches('\t'));
                    text.push('\n');
                }
            }
            _ => {}
        },
        Met::Text(words) if in_value => cell.value.push_str(words),
        Met::Text(_) => {}
    })?;
    Ok(text)
}

/// A cell being read: its column (0 for A), its type (`t`: "s" for a shared text, "b" for a
/// truth, "inlineStr" for a text of its own; none for a number), and what it holds so far.
#[derive(Default)]
struct Cell {
    column: Option<usize>,
    kind: Option<String>,
    value: String,
}

// Puts a cell read in its row, at its column (after the row's last for a cell that names none),
// the places between filled with nothing; as its value reads.
//
//   row ["Region"], cell C1 "42" → ["Region", "", "42"]
fn place(row: &mut Vec<String>, cell: Cell, shared: &[String]) {
    let at = cell.column.unwrap_or(row.len());
    if row.len() <= at {
        row.resize(at + 1, String::new());
    }
    let value = value_of(&cell, shared);
    if let Some(slot) = row.get_mut(at) {
        *slot = value;
    }
}

/// A cell's value as text.
///
/// | type      | value | shared        | text     |
/// | --------- | ----- | ------------- | -------- |
/// | s         | 1     | [Region, Q3]  | Q3       |
/// | s         | 9     | [Region, Q3]  | (empty)  |
/// | b         | 1     |               | TRUE     |
/// | inlineStr | Hi    |               | Hi       |
/// | none      | 42.5  |               | 42.5     |
fn value_of(cell: &Cell, shared: &[String]) -> String {
    match cell.kind.as_deref() {
        Some("s") => cell
            .value
            .trim()
            .parse::<usize>()
            .ok()
            .and_then(|at| shared.get(at))
            .cloned()
            .unwrap_or_default(),
        Some("b") if cell.value.trim() == "1" => "TRUE".to_string(),
        Some("b") => "FALSE".to_string(),
        _ => cell.value.clone(),
    }
}

/// A cell's column by its place's letters, from 0: "A1" → 0; "C7" → 2; "AA3" → 26 (1 × 26 + 1,
/// less 1); none for a place without letters.
pub fn column_of(place: &str) -> Option<usize> {
    let letters: Vec<u8> = place
        .bytes()
        .take_while(u8::is_ascii_alphabetic)
        .map(|letter| letter.to_ascii_uppercase())
        .collect();
    if letters.is_empty() {
        return None;
    }
    let number = letters.iter().fold(0usize, |number, letter| {
        number * 26 + usize::from(letter - b'A' + 1)
    });
    Some(number - 1)
}

// The parts the main part `main` lists by `element` (a deck's slides, `sldId`; a workbook's
// sheets, `sheet`), in its order, each its name (a sheet's; empty for a slide) and its path in
// the file: each names a relation (`r:id`) that the main part's relations (`rels`) give the
// path of.
//
//   <sheet name="Q3" r:id="rId2"/>, rId2 → "worksheets/sheet2.xml" → (Q3, xl/worksheets/sheet2.xml)
fn ordered(
    archive: &mut Archive,
    main: &str,
    rels: &str,
    element: &str,
) -> Result<Vec<(String, String)>, String> {
    let targets = relations(&part(archive, rels)?)?;
    let folder = main.rsplit_once('/').map_or("", |(folder, _)| folder);
    let mut listed: Vec<(String, String)> = Vec::new();
    walk(&part(archive, main)?, |met| {
        if let Met::Open(tag) = met
            && tag.local_name().as_ref() == element
            && let Some(id) = attribute(tag, "r:id")
            && let Some((_, target)) = targets.iter().find(|(each, _)| *each == id)
        {
            let name = attribute(tag, "name").unwrap_or_default();
            listed.push((name, resolved(folder, target)));
        }
    })?;
    Ok(listed)
}

/// A part's relations: each its id and its target.
///
///   <Relationship Id="rId2" Target="slides/slide1.xml"/> → [("rId2", "slides/slide1.xml")]
pub fn relations(xml: &str) -> Result<Vec<(String, String)>, String> {
    let mut found = Vec::new();
    walk(xml, |met| {
        if let Met::Open(tag) = met
            && tag.local_name().as_ref() == "Relationship"
            && let (Some(id), Some(target)) = (attribute(tag, "Id"), attribute(tag, "Target"))
        {
            found.push((id, target));
        }
    })?;
    Ok(found)
}

/// A relation's target as a path in the file: from the file's root when it starts with "/", else
/// from the folder of the part it relates, each "../" a folder up.
///
///   ("ppt", "slides/slide1.xml") → "ppt/slides/slide1.xml"
///   ("xl", "/xl/worksheets/sheet1.xml") → "xl/worksheets/sheet1.xml"
///   ("xl/worksheets", "../media/a.png") → "xl/media/a.png"
pub fn resolved(folder: &str, target: &str) -> String {
    if let Some(rooted) = target.strip_prefix('/') {
        return rooted.to_string();
    }
    let mut parts: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    for step in target.split('/') {
        match step {
            ".." => {
                parts.pop();
            }
            "." | "" => {}
            name => parts.push(name),
        }
    }
    parts.join("/")
}

/// What reading an XML part meets, as the readers above need it: a tag opening (an empty one,
/// `<w:br/>`, opens and closes at once), a tag closing by its name without its prefix (`p` for
/// `</w:p>`), or text, its entities read (`&amp;` as "&").
enum Met<'a> {
    Open(&'a BytesStart<'a>),
    Close(&'a str),
    Text(&'a str),
}

// Reads `xml` from its start to its end, telling `on` what it meets; refused, saying why, for
// XML that isn't well formed.
fn walk(xml: &str, mut on: impl FnMut(Met)) -> Result<(), String> {
    let mut reader = Reader::from_str(xml);
    loop {
        let event = reader
            .read_event()
            .map_err(|error| format!("its XML could not be read: {error}"))?;
        match event {
            Event::Start(tag) => on(Met::Open(&tag)),
            Event::Empty(tag) => {
                on(Met::Open(&tag));
                on(Met::Close(tag.local_name().as_ref()));
            }
            Event::End(tag) => on(Met::Close(tag.local_name().as_ref())),
            Event::Text(text) => on(Met::Text(&text.into_inner())),
            Event::GeneralRef(reference) => {
                if let Some(letter) = entity(reference) {
                    on(Met::Text(letter.encode_utf8(&mut [0; 4])));
                }
            }
            Event::Eof => return Ok(()),
            _ => {}
        }
    }
}

/// The letter an entity stands for: `&#x41;` or `&#65;` → 'A', `&amp;` → '&', … ; none for an
/// entity XML doesn't define.
fn entity(reference: BytesRef) -> Option<char> {
    if let Ok(Some(letter)) = reference.resolve_char_ref() {
        return Some(letter);
    }
    match reference.into_inner().as_ref() {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => None,
    }
}

/// A tag's attribute by its full name (`r:id`), its entities read; none when it has none.
fn attribute(tag: &BytesStart, name: &str) -> Option<String> {
    let found = tag.try_get_attribute(name).ok().flatten()?;
    found
        .normalized_value(XmlVersion::Implicit1_0)
        .ok()
        .map(|value| value.into_owned())
}

/// `text`, cut past [`MAX_TEXT`] characters, saying so at the cut.
///
///   3 million characters → the first 2 million, then "[Cut here: …]"
fn cut(mut text: String) -> String {
    if let Some((at, _)) = text.char_indices().nth(MAX_TEXT) {
        text.truncate(at);
        text.push_str(
            "\n\n[Cut here: the file's text goes on past its first 2 million characters.]",
        );
    }
    text
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use zip::write::{SimpleFileOptions, ZipWriter};

    use super::*;

    // An Office file of these parts, each its path and its XML, stored unpacked.
    fn file_of(parts: &[(&str, &str)]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (path, xml) in parts {
            writer.start_file(*path, options).unwrap();
            writer.write_all(xml.as_bytes()).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn knows_an_office_file_by_its_extension() {
        assert_eq!(kind_of("Q3 plan.DOCX"), Some(Office::Document));
        assert_eq!(kind_of("deck.pptx"), Some(Office::Deck));
        assert_eq!(kind_of("budget.xlsm"), Some(Office::Workbook));
        assert_eq!(kind_of("notes.pdf"), None);
        assert_eq!(kind_of("old.doc"), None);
        assert_eq!(kind_of("README"), None);
    }

    // A document's paragraphs, a line each, with their tabs and entities, its tab stops left out.
    #[test]
    fn reads_a_documents_paragraphs() {
        let xml = r#"<w:document xmlns:w="w"><w:body>
            <w:p><w:pPr><w:tabs><w:tab w:val="left"/></w:tabs></w:pPr><w:r><w:t>Q3 &amp; Q4</w:t></w:r></w:p>
            <w:p><w:r><w:t>Hire</w:t><w:tab/><w:t xml:space="preserve">2 </w:t><w:t>people</w:t></w:r></w:p>
        </w:body></w:document>"#;
        let file = file_of(&[("word/document.xml", xml)]);

        assert_eq!(
            text_of(Office::Document, &file),
            Ok("Q3 & Q4\nHire\t2 people\n".to_string())
        );
    }

    // A deck's slides in the deck's order, not their files' numbers.
    #[test]
    fn reads_a_decks_slides_in_its_order() {
        let file = file_of(&[
            (
                "ppt/presentation.xml",
                r#"<p:presentation xmlns:p="p" xmlns:r="r"><p:sldIdLst>
                    <p:sldId id="256" r:id="rId3"/><p:sldId id="257" r:id="rId2"/>
                </p:sldIdLst></p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                r#"<Relationships>
                    <Relationship Id="rId2" Target="slides/slide1.xml"/>
                    <Relationship Id="rId3" Target="slides/slide2.xml"/>
                </Relationships>"#,
            ),
            (
                "ppt/slides/slide1.xml",
                "<p:sld><a:p><a:r><a:t>Why we hire slowly</a:t></a:r></a:p></p:sld>",
            ),
            (
                "ppt/slides/slide2.xml",
                "<p:sld><a:p><a:r><a:t>Q3 plan</a:t></a:r></a:p></p:sld>",
            ),
        ]);

        assert_eq!(
            text_of(Office::Deck, &file),
            Ok("Slide 1\nQ3 plan\n\nSlide 2\nWhy we hire slowly\n".to_string())
        );
    }

    // A workbook's sheets by name, their cells in their columns, shared texts and truths read.
    #[test]
    fn reads_a_workbooks_sheets_cell_by_cell() {
        let file = file_of(&[
            (
                "xl/workbook.xml",
                r#"<workbook xmlns:r="r"><sheets><sheet name="Q3" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<Relationships><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#,
            ),
            (
                "xl/sharedStrings.xml",
                "<sst><si><t>Region</t></si><si><r><t>Cairo </t></r><r><t>office</t></r><rPh><t>x</t></rPh></si></sst>",
            ),
            (
                "xl/worksheets/sheet1.xml",
                r#"<worksheet><sheetData>
                    <row r="1"><c r="A1" t="s"><v>0</v></c><c r="C1"><v>42</v></c></row>
                    <row r="2"><c r="A2" t="s"><v>1</v></c><c r="B2" t="b"><v>1</v></c><c r="C2"><f>C1*2</f><v>84</v></c></row>
                    <row r="3"><c r="A3" t="inlineStr"><is><t>Note</t></is></c></row>
                    <row r="4"></row>
                </sheetData></worksheet>"#,
            ),
        ]);

        assert_eq!(
            text_of(Office::Workbook, &file),
            Ok("Sheet: Q3\nRegion\t\t42\nCairo office\tTRUE\t84\nNote\n".to_string())
        );
    }

    #[test]
    fn refuses_what_isnt_an_office_file() {
        assert!(text_of(Office::Document, b"%PDF-1.4").is_err());
        let empty = file_of(&[("other.xml", "<a/>")]);
        assert_eq!(
            text_of(Office::Document, &empty),
            Err("it has no word/document.xml".to_string())
        );
    }

    #[test]
    fn finds_a_cells_column_and_a_relations_path() {
        assert_eq!(column_of("A1"), Some(0));
        assert_eq!(column_of("C7"), Some(2));
        assert_eq!(column_of("AA3"), Some(26));
        assert_eq!(column_of("12"), None);
        assert_eq!(
            resolved("ppt", "slides/slide1.xml"),
            "ppt/slides/slide1.xml"
        );
        assert_eq!(
            resolved("xl", "/xl/worksheets/sheet1.xml"),
            "xl/worksheets/sheet1.xml"
        );
        assert_eq!(
            resolved("xl/worksheets", "../media/a.png"),
            "xl/media/a.png"
        );
    }

    #[test]
    fn cuts_a_text_past_its_most() {
        let long = "a".repeat(MAX_TEXT + 10);
        let kept = cut(long);
        assert!(kept.starts_with(&"a".repeat(MAX_TEXT)));
        assert!(kept.ends_with("2 million characters.]"));
        assert_eq!(cut("short".to_string()), "short");
    }
}

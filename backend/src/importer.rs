use std::{
    collections::HashMap,
    io::{Cursor, Read},
    path::Path,
};

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use pulldown_cmark::{Options, Parser, html};
use quick_xml::{Reader, events::Event};
use zip::ZipArchive;

use crate::{
    error::{AppError, AppResult},
    sanitize::{escape_html, resolve_general_ref, sanitize_html, sanitize_optional_html},
};

/// Maximum supported file upload size (15 MiB) to comfortably support real .docx files with embedded logos/figures.
pub const MAX_UPLOAD_BYTES: usize = 15 * 1024 * 1024;

/// Allowed extensions for importing into an editable document.
pub const IMPORTABLE_EXTENSIONS: &[&str] = &["txt", "md", "markdown", "docx"];

/// Allowed extensions for document attachments.
pub const ATTACHMENT_EXTENSIONS: &[&str] = &[
    "txt", "md", "markdown", "docx", "pdf", "png", "jpg", "jpeg", "webp", "csv", "json",
];

#[derive(Debug, Clone)]
pub struct ImportedDocument {
    pub suggested_title: String,
    pub header_html: String,
    pub content_html: String,
    pub footer_html: String,
    pub source_format: String,
}

/// Validates and parses an uploaded `.txt`, `.md`/`.markdown`, or `.docx` file
/// into sanitized rich-text HTML (plus optional header/footer HTML for `.docx`).
pub fn parse_import_file(filename: &str, bytes: &[u8]) -> AppResult<ImportedDocument> {
    if bytes.is_empty() {
        return Err(AppError::BadRequest("Uploaded file is empty.".into()));
    }
    if bytes.len() > MAX_UPLOAD_BYTES {
        return Err(AppError::PayloadTooLarge(format!(
            "File exceeds maximum allowed size of {} MB.",
            MAX_UPLOAD_BYTES / (1024 * 1024)
        )));
    }

    let ext = extract_extension(filename).ok_or_else(|| {
        AppError::BadRequest(
            "Unsupported file type. Please upload a .txt, .md, or .docx file.".into(),
        )
    })?;

    if !IMPORTABLE_EXTENSIONS.contains(&ext.as_str()) {
        return Err(AppError::BadRequest(format!(
            "Unsupported file extension '.{}'. Supported import formats: .txt, .md, .docx.",
            ext
        )));
    }

    let suggested_title = title_from_filename(filename);

    let (raw_header, raw_html, raw_footer) = match ext.as_str() {
        "txt" => (String::new(), parse_txt_to_html(bytes)?, String::new()),
        "md" | "markdown" => (String::new(), parse_markdown_to_html(bytes)?, String::new()),
        "docx" => parse_docx_to_parts(bytes)?,
        _ => unreachable!(),
    };

    Ok(ImportedDocument {
        suggested_title,
        header_html: sanitize_optional_html(&raw_header),
        content_html: sanitize_html(&raw_html),
        footer_html: sanitize_optional_html(&raw_footer),
        source_format: ext,
    })
}

/// Validates a file intended as a document attachment.
pub fn validate_attachment(filename: &str, bytes: &[u8]) -> AppResult<(String, String)> {
    if bytes.is_empty() {
        return Err(AppError::BadRequest("Attachment file is empty.".into()));
    }
    if bytes.len() > MAX_UPLOAD_BYTES {
        return Err(AppError::PayloadTooLarge(format!(
            "Attachment exceeds maximum allowed size of {} MB.",
            MAX_UPLOAD_BYTES / (1024 * 1024)
        )));
    }

    let safe_name = sanitize_filename(filename);
    let ext = extract_extension(&safe_name).ok_or_else(|| {
        AppError::BadRequest(format!(
            "Attachment must have a supported extension ({}).",
            ATTACHMENT_EXTENSIONS.join(", ")
        ))
    })?;

    if !ATTACHMENT_EXTENSIONS.contains(&ext.as_str()) {
        return Err(AppError::BadRequest(format!(
            "Unsupported attachment extension '.{}'. Allowed: {}.",
            ext,
            ATTACHMENT_EXTENSIONS.join(", ")
        )));
    }

    let content_type = match ext.as_str() {
        "txt" => "text/plain; charset=utf-8",
        "md" | "markdown" => "text/markdown; charset=utf-8",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "csv" => "text/csv; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        _ => "application/octet-stream",
    }
    .to_string();

    Ok((safe_name, content_type))
}

pub fn sanitize_filename(raw: &str) -> String {
    let base = Path::new(raw)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("attachment");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "attachment".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Sanitizes an arbitrary document title into a safe download filename stem
/// without treating '/' or '\' as directory separators (preserving the full title).
pub fn sanitize_export_stem(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut last_was_sep = false;
    for ch in title.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            last_was_sep = false;
        } else if matches!(ch, '-' | '_') || ch.is_whitespace() || !ch.is_ascii_control() {
            if !last_was_sep && !out.is_empty() {
                out.push('_');
                last_was_sep = true;
            }
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "document".to_string()
    } else {
        trimmed.chars().take(100).collect()
    }
}

fn extract_extension(filename: &str) -> Option<String> {
    Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
}

fn title_from_filename(filename: &str) -> String {
    let stem = Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported Document");
    let normalized = stem.replace(['_', '-'], " ");
    let trimmed = normalized.trim();
    if trimmed.is_empty() {
        "Imported Document".to_string()
    } else {
        trimmed.chars().take(120).collect()
    }
}

fn parse_txt_to_html(bytes: &[u8]) -> AppResult<String> {
    let text = String::from_utf8(bytes.to_vec())
        .map_err(|_| AppError::BadRequest("Text file must be valid UTF-8.".into()))?;
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");

    let mut out = String::new();
    for block in normalized.split("\n\n") {
        let trimmed = block.trim();
        if trimmed.is_empty() {
            continue;
        }
        let escaped_lines: Vec<String> = trimmed.lines().map(escape_html).collect();
        out.push_str("<p>");
        out.push_str(&escaped_lines.join("<br>"));
        out.push_str("</p>");
    }

    if out.is_empty() {
        Ok("<p></p>".to_string())
    } else {
        Ok(out)
    }
}

fn parse_markdown_to_html(bytes: &[u8]) -> AppResult<String> {
    let markdown = String::from_utf8(bytes.to_vec())
        .map_err(|_| AppError::BadRequest("Markdown file must be valid UTF-8.".into()))?;
    let mut options = Options::empty();
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_TASKLISTS);

    let parser = Parser::new_ext(&markdown, options);
    let mut html_out = String::new();
    html::push_html(&mut html_out, parser);
    Ok(html_out)
}

// ═══════════════════════════════════════════════════════════════════════
// High-Fidelity Pure-Rust OOXML (.docx) Parser
// Supports: Headers & Footers, Tables (colspan / rowspan / shading / borderless),
// Embedded Images (word/media/*), Paragraph Styles (outlineLvl + multi-language),
// Alignment, Font Size/Family/Color, Subscript/Superscript, Hyperlinks,
// Office Math (<m:oMath> fractions/sub/sup), Tabs, Lists, and Page Breaks.
// ═══════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DocxListType {
    Bullet,
    Ordered,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VertAlign {
    Baseline,
    Superscript,
    Subscript,
}

#[derive(Debug, Clone, Default)]
struct DocxStyleDef {
    heading_level: Option<u8>,
    alignment: Option<String>,
    bold: Option<bool>,
    italic: Option<bool>,
    font_size_pt: Option<f32>,
    font_family: Option<String>,
    color: Option<String>,
    list_type: Option<DocxListType>,
    page_break_before: Option<bool>,
    space_before_pt: Option<f32>,
    space_after_pt: Option<f32>,
    line_height: Option<f32>,
    first_line_indent_px: Option<i32>,
}

#[derive(Debug, Clone)]
struct DocxRunStyle {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    vert_align: VertAlign,
    font_size_pt: Option<f32>,
    font_family: Option<String>,
    color: Option<String>,
    highlight: Option<String>,
}

impl Default for DocxRunStyle {
    fn default() -> Self {
        Self {
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            vert_align: VertAlign::Baseline,
            font_size_pt: None,
            font_family: None,
            color: None,
            highlight: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
struct DocxParagraph {
    heading_level: Option<u8>,
    list_type: Option<DocxListType>,
    alignment: Option<String>,
    indent_px: Option<u32>,
    first_line_indent_px: Option<i32>,
    space_before_pt: Option<f32>,
    space_after_pt: Option<f32>,
    line_height: Option<f32>,
    page_break_before: bool,
    page_break_after: bool,
    inner_html: String,
    has_content: bool,
}

#[derive(Debug, Clone)]
struct DocxTableCell {
    colspan: usize,
    vmerge: Option<VMergeKind>,
    rowspan: usize,
    skip: bool,
    bg_color: Option<String>,
    blocks: Vec<DocxBlock>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VMergeKind {
    Restart,
    Continue,
}

#[derive(Debug, Clone)]
struct DocxTableRow {
    is_header: bool,
    cells: Vec<DocxTableCell>,
}

#[derive(Debug, Clone)]
struct DocxTable {
    borderless: bool,
    rows: Vec<DocxTableRow>,
}

#[derive(Debug, Clone)]
enum DocxBlock {
    Paragraph(DocxParagraph),
    Table(DocxTable),
    PageBreak,
}

#[derive(Debug, Clone)]
struct RelTarget {
    target: String,
    is_external: bool,
}

struct DocxPartContext {
    doc_defaults: DocxStyleDef,
    styles: HashMap<String, DocxStyleDef>,
    numbering: HashMap<String, DocxListType>,
    rels: HashMap<String, RelTarget>,
    media: HashMap<String, String>,
}

fn parse_docx_to_parts(bytes: &[u8]) -> AppResult<(String, String, String)> {
    let cursor = Cursor::new(bytes);
    let mut archive = ZipArchive::new(cursor).map_err(|_| {
        AppError::BadRequest("Invalid .docx file: could not open ZIP archive.".into())
    })?;

    let media = read_docx_media_data_uris(&mut archive);
    let (doc_defaults, styles) = read_docx_styles(&mut archive);
    let numbering = read_docx_numbering(&mut archive);
    let doc_rels = read_rels_file(&mut archive, "word/_rels/document.xml.rels");

    let document_xml = read_zip_string(&mut archive, "word/document.xml").ok_or_else(|| {
        AppError::BadRequest("Invalid .docx file: missing word/document.xml.".into())
    })?;

    // Discover referenced header & footer XML files from <w:sectPr> (falling back to header1/footer1)
    let (header_path, footer_path) = discover_header_footer_paths(&document_xml, &doc_rels, &mut archive);

    let doc_ctx = DocxPartContext {
        doc_defaults: doc_defaults.clone(),
        styles: styles.clone(),
        numbering: numbering.clone(),
        rels: doc_rels,
        media: media.clone(),
    };
    let body_blocks = parse_ooxml_blocks(&document_xml, &doc_ctx, true)?;
    let body_html = render_blocks(&body_blocks);

    let header_html = if let Some(hpath) = header_path {
        if let Some(hxml) = read_zip_string(&mut archive, &hpath) {
            let hrels = read_rels_file(&mut archive, &rels_path_for(&hpath));
            let hctx = DocxPartContext {
                doc_defaults: DocxStyleDef::default(),
                styles: styles.clone(),
                numbering: numbering.clone(),
                rels: hrels,
                media: media.clone(),
            };
            parse_ooxml_blocks(&hxml, &hctx, false)
                .map(|b| if b.is_empty() { String::new() } else { render_blocks(&b) })
                .unwrap_or_default()
        } else {
            String::new()
        }
    } else {
        String::new()
    };

    let footer_html = if let Some(fpath) = footer_path {
        if let Some(fxml) = read_zip_string(&mut archive, &fpath) {
            let frels = read_rels_file(&mut archive, &rels_path_for(&fpath));
            let fctx = DocxPartContext {
                doc_defaults: DocxStyleDef::default(),
                styles,
                numbering,
                rels: frels,
                media,
            };
            parse_ooxml_blocks(&fxml, &fctx, false)
                .map(|b| if b.is_empty() { String::new() } else { render_blocks(&b) })
                .unwrap_or_default()
        } else {
            String::new()
        }
    } else {
        String::new()
    };

    Ok((header_html, body_html, footer_html))
}

fn read_zip_string<R: Read + std::io::Seek>(archive: &mut ZipArchive<R>, name: &str) -> Option<String> {
    let mut file = archive.by_name(name).ok()?;
    let mut s = String::new();
    file.read_to_string(&mut s).ok()?;
    Some(s)
}

fn rels_path_for(part_path: &str) -> String {
    if let Some((dir, file)) = part_path.rsplit_once('/') {
        format!("{dir}/_rels/{file}.rels")
    } else {
        format!("_rels/{part_path}.rels")
    }
}

fn resolve_word_target(target: &str) -> String {
    let trimmed = target.trim_start_matches('/');
    if let Some(stripped) = trimmed.strip_prefix("../") {
        stripped.to_string()
    } else if trimmed.starts_with("word/") {
        trimmed.to_string()
    } else {
        format!("word/{trimmed}")
    }
}

fn read_docx_media_data_uris<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for idx in 0..archive.len() {
        let Ok(mut entry) = archive.by_index(idx) else {
            continue;
        };
        let Ok(name) = entry.name() else {
            continue;
        };
        let name = name.into_owned();
        if !name.starts_with("word/media/") {
            continue;
        }
        // Guard against single giant embedded images (> 4 MB)
        if entry.size() == 0 || entry.size() > 4 * 1024 * 1024 {
            continue;
        }
        let mime = match extract_extension(&name).as_deref() {
            Some("png") => "image/png",
            Some("jpg") | Some("jpeg") => "image/jpeg",
            Some("gif") => "image/gif",
            Some("webp") => "image/webp",
            _ => continue,
        };
        let mut buf = Vec::with_capacity(entry.size() as usize);
        if entry.read_to_end(&mut buf).is_ok() {
            let encoded = BASE64.encode(&buf);
            map.insert(name, format!("data:{mime};base64,{encoded}"));
        }
    }
    map
}

fn read_rels_file<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
    rels_path: &str,
) -> HashMap<String, RelTarget> {
    let mut map = HashMap::new();
    let Some(xml) = read_zip_string(archive, rels_path) else {
        return map;
    };

    let mut reader = Reader::from_str(&xml);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                if e.local_name().as_ref().as_bytes() == b"Relationship" {
                    if let (Some(id), Some(target)) = (attr_val(e, b"Id"), attr_val(e, b"Target")) {
                        let is_external = attr_val(e, b"TargetMode")
                            .map(|m| m.eq_ignore_ascii_case("External"))
                            .unwrap_or(false);
                        map.insert(id, RelTarget { target, is_external });
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    map
}

fn discover_header_footer_paths<R: Read + std::io::Seek>(
    document_xml: &str,
    rels: &HashMap<String, RelTarget>,
    archive: &mut ZipArchive<R>,
) -> (Option<String>, Option<String>) {
    let mut default_header: Option<String> = None;
    let mut any_header: Option<String> = None;
    let mut default_footer: Option<String> = None;
    let mut any_footer: Option<String> = None;

    let mut reader = Reader::from_str(document_xml);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => match e.local_name().as_ref().as_bytes() {
                b"headerReference" => {
                    if let Some(rid) = attr_val(e, b"id") {
                        if let Some(rel) = rels.get(&rid) {
                            let path = resolve_word_target(&rel.target);
                            let htype = attr_val(e, b"type").unwrap_or_default();
                            if htype == "default" || htype.is_empty() {
                                default_header.get_or_insert(path.clone());
                            }
                            any_header.get_or_insert(path);
                        }
                    }
                }
                b"footerReference" => {
                    if let Some(rid) = attr_val(e, b"id") {
                        if let Some(rel) = rels.get(&rid) {
                            let path = resolve_word_target(&rel.target);
                            let ftype = attr_val(e, b"type").unwrap_or_default();
                            if ftype == "default" || ftype.is_empty() {
                                default_footer.get_or_insert(path.clone());
                            }
                            any_footer.get_or_insert(path);
                        }
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    let mut header = default_header.or(any_header);
    let mut footer = default_footer.or(any_footer);

    if header.is_none() && archive.by_name("word/header1.xml").is_ok() {
        header = Some("word/header1.xml".into());
    }
    if footer.is_none() && archive.by_name("word/footer1.xml").is_ok() {
        footer = Some("word/footer1.xml".into());
    }

    (header, footer)
}

fn read_docx_styles<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
) -> (DocxStyleDef, HashMap<String, DocxStyleDef>) {
    let mut map = HashMap::new();
    let mut doc_defaults = DocxStyleDef::default();
    let Some(xml) = read_zip_string(archive, "word/styles.xml") else {
        return (doc_defaults, map);
    };

    let mut reader = Reader::from_str(&xml);
    let mut buf = Vec::new();
    let mut in_doc_defaults = false;
    let mut cur_id: Option<String> = None;
    let mut cur_def = DocxStyleDef::default();
    let mut in_ppr = false;
    let mut in_rpr = false;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.local_name().as_ref().as_bytes() {
                b"docDefaults" => {
                    in_doc_defaults = true;
                }
                b"style" => {
                    cur_id = attr_val(e, b"styleId");
                    cur_def = DocxStyleDef::default();
                }
                b"pPr" if in_doc_defaults || cur_id.is_some() => in_ppr = true,
                b"rPr" if in_doc_defaults || cur_id.is_some() => in_rpr = true,
                _ => {
                    if in_doc_defaults {
                        apply_style_elem(e, &mut doc_defaults, in_ppr, in_rpr);
                    } else if cur_id.is_some() {
                        apply_style_elem(e, &mut cur_def, in_ppr, in_rpr);
                    }
                }
            },
            Ok(Event::Empty(ref e)) => {
                if in_doc_defaults {
                    apply_style_elem(e, &mut doc_defaults, in_ppr, in_rpr);
                } else if cur_id.is_some() {
                    apply_style_elem(e, &mut cur_def, in_ppr, in_rpr);
                }
            }
            Ok(Event::End(ref e)) => match e.local_name().as_ref().as_bytes() {
                b"pPr" => in_ppr = false,
                b"rPr" => in_rpr = false,
                b"docDefaults" => {
                    in_doc_defaults = false;
                    in_ppr = false;
                    in_rpr = false;
                }
                b"style" => {
                    if let Some(id) = cur_id.take() {
                        map.insert(id, std::mem::take(&mut cur_def));
                    }
                    in_ppr = false;
                    in_rpr = false;
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    (doc_defaults, map)
}

fn parse_spacing_attrs(
    e: &quick_xml::events::BytesStart<'_>,
    space_before_pt: &mut Option<f32>,
    space_after_pt: &mut Option<f32>,
    line_height: &mut Option<f32>,
) {
    if let Some(before) = attr_val(e, b"before").and_then(|v| v.parse::<f32>().ok()) {
        *space_before_pt = Some((before / 20.0).clamp(0.0, 260.0));
    }
    if let Some(after) = attr_val(e, b"after").and_then(|v| v.parse::<f32>().ok()) {
        *space_after_pt = Some((after / 20.0).clamp(0.0, 260.0));
    }
    if let Some(line) = attr_val(e, b"line").and_then(|v| v.parse::<f32>().ok()) {
        if line > 0.0 {
            let rule = attr_val(e, b"lineRule").unwrap_or_else(|| "auto".into());
            let ratio = if rule.eq_ignore_ascii_case("auto") {
                line / 240.0
            } else {
                // exact / atLeast in twips relative to ~12pt baseline
                (line / 20.0) / 12.0
            };
            *line_height = Some(ratio.clamp(1.0, 2.8));
        }
    }
}

fn apply_style_elem(
    e: &quick_xml::events::BytesStart<'_>,
    def: &mut DocxStyleDef,
    in_ppr: bool,
    in_rpr: bool,
) {
    match e.local_name().as_ref().as_bytes() {
        b"name" => {
            if let Some(name) = attr_val(e, b"val") {
                if def.heading_level.is_none() {
                    def.heading_level = heading_from_style_name(&name);
                }
                let lower = name.to_ascii_lowercase();
                if lower.contains("list bullet") {
                    def.list_type = Some(DocxListType::Bullet);
                } else if lower.contains("list number") {
                    def.list_type = Some(DocxListType::Ordered);
                }
            }
        }
        b"outlineLvl" if in_ppr => {
            if let Some(v) = attr_val(e, b"val").and_then(|s| s.parse::<u8>().ok()) {
                if v <= 3 {
                    def.heading_level = Some(v + 1);
                }
            }
        }
        b"jc" if in_ppr => {
            if let Some(v) = attr_val(e, b"val") {
                def.alignment = map_alignment(&v);
            }
        }
        b"pageBreakBefore" if in_ppr => {
            def.page_break_before = Some(is_enabled_flag(e));
        }
        b"spacing" if in_ppr => {
            parse_spacing_attrs(
                e,
                &mut def.space_before_pt,
                &mut def.space_after_pt,
                &mut def.line_height,
            );
        }
        b"ind" if in_ppr => {
            if let Some(fl) = attr_val(e, b"firstLine").and_then(|v| v.parse::<i32>().ok()) {
                def.first_line_indent_px = Some((fl / 15).clamp(0, 140));
            } else if let Some(hang) = attr_val(e, b"hanging").and_then(|v| v.parse::<i32>().ok()) {
                if hang > 0 {
                    def.first_line_indent_px = Some(0);
                }
            }
        }
        b"b" if in_rpr => def.bold = Some(is_enabled_flag(e)),
        b"i" if in_rpr => def.italic = Some(is_enabled_flag(e)),
        b"sz" if in_rpr => {
            if let Some(hp) = attr_val(e, b"val").and_then(|s| s.parse::<f32>().ok()) {
                def.font_size_pt = Some(hp / 2.0);
            }
        }
        b"color" if in_rpr => {
            if let Some(hex) = attr_val(e, b"val").and_then(|v| normalize_hex_color(&v)) {
                def.color = Some(hex);
            }
        }
        b"rFonts" if in_rpr => {
            if let Some(font) = attr_val(e, b"ascii").or_else(|| attr_val(e, b"hAnsi")) {
                def.font_family = Some(font);
            }
        }
        _ => {}
    }
}

fn read_docx_numbering<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
) -> HashMap<String, DocxListType> {
    let Some(numbering_xml) = read_zip_string(archive, "word/numbering.xml") else {
        return HashMap::new();
    };

    let mut abstract_formats: HashMap<String, DocxListType> = HashMap::new();
    let mut num_to_abstract: HashMap<String, String> = HashMap::new();

    let mut reader = Reader::from_str(&numbering_xml);
    let mut buf = Vec::new();
    let mut current_abstract_id: Option<String> = None;
    let mut current_num_id: Option<String> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => match e.local_name().as_ref().as_bytes() {
                b"abstractNum" => {
                    current_abstract_id = attr_val(e, b"abstractNumId");
                }
                b"numFmt" => {
                    if let (Some(abs_id), Some(val)) = (&current_abstract_id, attr_val(e, b"val")) {
                        let list_type = match val.as_str() {
                            "decimal" | "lowerLetter" | "upperLetter" | "lowerRoman"
                            | "upperRoman" => DocxListType::Ordered,
                            _ => DocxListType::Bullet,
                        };
                        abstract_formats.entry(abs_id.clone()).or_insert(list_type);
                    }
                }
                b"num" => {
                    current_num_id = attr_val(e, b"numId");
                }
                b"abstractNumId" => {
                    if let (Some(num_id), Some(val)) = (&current_num_id, attr_val(e, b"val")) {
                        num_to_abstract.insert(num_id.clone(), val);
                    }
                }
                _ => {}
            },
            Ok(Event::End(ref e)) => match e.local_name().as_ref().as_bytes() {
                b"abstractNum" => current_abstract_id = None,
                b"num" => current_num_id = None,
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    let mut result = HashMap::new();
    for (num_id, abs_id) in num_to_abstract {
        if let Some(kind) = abstract_formats.get(&abs_id) {
            result.insert(num_id, *kind);
        }
    }
    result
}

/// Streaming recursive-container parser for OOXML (`word/document.xml`, `header*.xml`, `footer*.xml`).
fn parse_ooxml_blocks(
    xml: &str,
    ctx: &DocxPartContext,
    is_body: bool,
) -> AppResult<Vec<DocxBlock>> {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut top_blocks: Vec<DocxBlock> = Vec::new();
    let mut consecutive_blank_ps: usize = 0;

    // Support nested tables (including tables inside headers and body)
    let mut table_stack: Vec<TableBuildState> = Vec::new();

    struct TableBuildState {
        table: DocxTable,
        in_tbl_borders: bool,
        saw_visible_border: bool,
        saw_any_border: bool,
        current_row: Option<DocxTableRow>,
        current_cell: Option<DocxTableCell>,
        in_tcpr: bool,
    }

    let mut in_paragraph = false;
    let mut current_p = DocxParagraph::default();
    let mut p_default_run = DocxRunStyle::default();
    let mut in_ppr = false;
    let mut in_ppr_sectpr = false;
    let mut ppr_sectpr_is_continuous = false;
    let mut in_numpr = false;
    let mut in_run = false;
    let mut in_rpr = false;
    let mut in_text = false;
    let mut run_style = DocxRunStyle::default();
    let mut run_text = String::new();

    // Hyperlink state
    let mut active_link_href: Option<String> = None;
    let mut link_inner_html = String::new();

    // Drawing / Image state
    let mut in_drawing = false;
    let mut pending_img_width_px: Option<u32> = None;

    // Office Math (<m:oMath>) state
    let mut math_depth: usize = 0;
    let mut math_in_text = false;
    let mut math_stack: Vec<MathNode> = Vec::new();

    #[derive(Debug)]
    enum MathNode {
        Root(String),
        Fraction { num: String, den: String, in_den: bool },
        Sup { base: String, sup: String, in_sup: bool },
        Sub { base: String, sub: String, in_sub: bool },
    }

    fn push_math_str(stack: &mut [MathNode], s: &str) {
        if let Some(top) = stack.last_mut() {
            match top {
                MathNode::Root(buf) => buf.push_str(s),
                MathNode::Fraction { num, den, in_den } => {
                    if *in_den {
                        den.push_str(s);
                    } else {
                        num.push_str(s);
                    }
                }
                MathNode::Sup { base, sup, in_sup } => {
                    if *in_sup {
                        sup.push_str(s);
                    } else {
                        base.push_str(s);
                    }
                }
                MathNode::Sub { base, sub, in_sub } => {
                    if *in_sub {
                        sub.push_str(s);
                    } else {
                        base.push_str(s);
                    }
                }
            }
        }
    }

    fn push_block(top_blocks: &mut Vec<DocxBlock>, table_stack: &mut [TableBuildState], block: DocxBlock) {
        if let Some(tbl_state) = table_stack.last_mut() {
            if let Some(cell) = tbl_state.current_cell.as_mut() {
                cell.blocks.push(block);
                return;
            }
        }
        top_blocks.push(block);
    }

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let qname = e.name();
                let is_math_ns = qname.as_ref().starts_with("m:");
                let local = e.local_name();

                if is_math_ns {
                    match local.as_ref().as_bytes() {
                        b"oMath" => {
                            math_depth += 1;
                            if math_depth == 1 {
                                math_stack.clear();
                                math_stack.push(MathNode::Root(String::new()));
                            }
                        }
                        b"f" if math_depth > 0 => {
                            math_stack.push(MathNode::Fraction {
                                num: String::new(),
                                den: String::new(),
                                in_den: false,
                            });
                        }
                        b"den" if math_depth > 0 => {
                            if let Some(MathNode::Fraction { in_den, .. }) = math_stack.last_mut() {
                                *in_den = true;
                            }
                        }
                        b"sSup" if math_depth > 0 => {
                            math_stack.push(MathNode::Sup {
                                base: String::new(),
                                sup: String::new(),
                                in_sup: false,
                            });
                        }
                        b"sup" if math_depth > 0 => {
                            if let Some(MathNode::Sup { in_sup, .. }) = math_stack.last_mut() {
                                *in_sup = true;
                            }
                        }
                        b"sSub" if math_depth > 0 => {
                            math_stack.push(MathNode::Sub {
                                base: String::new(),
                                sub: String::new(),
                                in_sub: false,
                            });
                        }
                        b"sub" if math_depth > 0 => {
                            if let Some(MathNode::Sub { in_sub, .. }) = math_stack.last_mut() {
                                *in_sub = true;
                            }
                        }
                        b"t" if math_depth > 0 => {
                            math_in_text = true;
                        }
                        _ => {}
                    }
                    buf.clear();
                    continue;
                }

                match local.as_ref().as_bytes() {
                    b"tbl" => {
                        table_stack.push(TableBuildState {
                            table: DocxTable {
                                borderless: false,
                                rows: Vec::new(),
                            },
                            in_tbl_borders: false,
                            saw_visible_border: false,
                            saw_any_border: false,
                            current_row: None,
                            current_cell: None,
                            in_tcpr: false,
                        });
                    }
                    b"tblBorders" => {
                        if let Some(ts) = table_stack.last_mut() {
                            ts.in_tbl_borders = true;
                        }
                    }
                    b"top" | b"bottom" | b"left" | b"right" | b"insideH" | b"insideV"
                        if table_stack.last().map(|t| t.in_tbl_borders).unwrap_or(false) =>
                    {
                        if let Some(ts) = table_stack.last_mut() {
                            ts.saw_any_border = true;
                            if let Some(v) = attr_val(e, b"val") {
                                if !matches!(v.as_str(), "none" | "nil") {
                                    ts.saw_visible_border = true;
                                }
                            }
                        }
                    }
                    b"tr" => {
                        if let Some(ts) = table_stack.last_mut() {
                            ts.current_row = Some(DocxTableRow {
                                is_header: false,
                                cells: Vec::new(),
                            });
                        }
                    }
                    b"tblHeader" => {
                        if let Some(ts) = table_stack.last_mut() {
                            if let Some(row) = ts.current_row.as_mut() {
                                row.is_header = true;
                            }
                        }
                    }
                    b"tc" => {
                        if let Some(ts) = table_stack.last_mut() {
                            ts.current_cell = Some(DocxTableCell {
                                colspan: 1,
                                vmerge: None,
                                rowspan: 1,
                                skip: false,
                                bg_color: None,
                                blocks: Vec::new(),
                            });
                        }
                    }
                    b"tcPr" => {
                        if let Some(ts) = table_stack.last_mut() {
                            if ts.current_cell.is_some() {
                                ts.in_tcpr = true;
                            }
                        }
                    }
                    b"gridSpan" if table_stack.last().map(|t| t.in_tcpr).unwrap_or(false) => {
                        if let Some(ts) = table_stack.last_mut() {
                            if let (Some(cell), Some(val)) = (
                                ts.current_cell.as_mut(),
                                attr_val(e, b"val").and_then(|v| v.parse::<usize>().ok()),
                            ) {
                                cell.colspan = val.max(1);
                            }
                        }
                    }
                    b"vMerge" if table_stack.last().map(|t| t.in_tcpr).unwrap_or(false) => {
                        if let Some(ts) = table_stack.last_mut() {
                            if let Some(cell) = ts.current_cell.as_mut() {
                                let val = attr_val(e, b"val").unwrap_or_default();
                                cell.vmerge = Some(if val == "restart" {
                                    VMergeKind::Restart
                                } else {
                                    VMergeKind::Continue
                                });
                            }
                        }
                    }
                    b"shd" if table_stack.last().map(|t| t.in_tcpr).unwrap_or(false) => {
                        if let Some(ts) = table_stack.last_mut() {
                            if let (Some(cell), Some(fill)) = (
                                ts.current_cell.as_mut(),
                                attr_val(e, b"fill").and_then(|v| normalize_hex_color(&v)),
                            ) {
                                if fill != "#ffffff" && fill != "#FFFFFF" {
                                    cell.bg_color = Some(fill);
                                }
                            }
                        }
                    }
                    b"p" if math_depth == 0 => {
                        in_paragraph = true;
                        current_p = DocxParagraph::default();
                        p_default_run = DocxRunStyle::default();
                        if is_body && table_stack.is_empty() {
                            apply_style_def_to_paragraph(
                                &mut current_p,
                                &mut p_default_run,
                                &ctx.doc_defaults,
                            );
                        }
                    }
                    b"pPr" if in_paragraph && math_depth == 0 => {
                        in_ppr = true;
                        in_ppr_sectpr = false;
                        ppr_sectpr_is_continuous = false;
                    }
                    b"sectPr" if in_ppr => {
                        in_ppr_sectpr = true;
                        ppr_sectpr_is_continuous = false;
                    }
                    b"type" if in_ppr_sectpr => {
                        if let Some(val) = attr_val(e, b"val") {
                            if val.eq_ignore_ascii_case("continuous") {
                                ppr_sectpr_is_continuous = true;
                            }
                        }
                    }
                    b"numPr" if in_ppr && !in_ppr_sectpr => {
                        in_numpr = true;
                        if current_p.list_type.is_none() {
                            current_p.list_type = Some(DocxListType::Bullet);
                        }
                    }
                    b"pStyle" if in_ppr && !in_ppr_sectpr => {
                        if let Some(style_id) = attr_val(e, b"val") {
                            apply_paragraph_style_id(&mut current_p, &mut p_default_run, &style_id, &ctx.styles);
                        }
                    }
                    b"outlineLvl" if in_ppr && !in_ppr_sectpr => {
                        if let Some(v) = attr_val(e, b"val").and_then(|s| s.parse::<u8>().ok()) {
                            if v <= 3 {
                                current_p.heading_level = Some(v + 1);
                            }
                        }
                    }
                    b"jc" if in_ppr && !in_ppr_sectpr => {
                        if let Some(v) = attr_val(e, b"val") {
                            current_p.alignment = map_alignment(&v);
                        }
                    }
                    b"spacing" if in_ppr && !in_ppr_sectpr => {
                        parse_spacing_attrs(
                            e,
                            &mut current_p.space_before_pt,
                            &mut current_p.space_after_pt,
                            &mut current_p.line_height,
                        );
                    }
                    b"ind" if in_ppr && !in_ppr_sectpr => {
                        apply_ind_attrs(e, &mut current_p);
                    }
                    b"pageBreakBefore" if in_ppr && !in_ppr_sectpr => {
                        current_p.page_break_before = is_enabled_flag(e);
                    }
                    b"numId" if in_numpr => {
                        if let Some(num_id) = attr_val(e, b"val") {
                            if num_id != "0" {
                                current_p.list_type = Some(
                                    ctx.numbering
                                        .get(&num_id)
                                        .copied()
                                        .unwrap_or(DocxListType::Bullet),
                                );
                            }
                        }
                    }
                    b"hyperlink" if in_paragraph && math_depth == 0 => {
                        if let Some(rid) = attr_val(e, b"id") {
                            if let Some(rel) = ctx.rels.get(&rid) {
                                if rel.is_external
                                    && (rel.target.starts_with("http://")
                                        || rel.target.starts_with("https://")
                                        || rel.target.starts_with("mailto:"))
                                {
                                    active_link_href = Some(rel.target.clone());
                                    link_inner_html.clear();
                                }
                            }
                        }
                    }
                    b"r" if in_paragraph && math_depth == 0 => {
                        in_run = true;
                        run_style = p_default_run.clone();
                        run_text.clear();
                    }
                    b"rPr" if in_run => in_rpr = true,
                    b"drawing" | b"pict" if in_run => {
                        in_drawing = true;
                        pending_img_width_px = None;
                    }
                    b"extent" if in_drawing => {
                        if let Some(cx) = attr_val(e, b"cx").and_then(|v| v.parse::<u64>().ok()) {
                            let px = (cx / 9525) as u32;
                            if px > 12 {
                                pending_img_width_px = Some(px.min(640));
                            }
                        }
                    }
                    b"blip" if in_drawing => {
                        if let Some(rid) = attr_val(e, b"embed").or_else(|| attr_val(e, b"link")) {
                            embed_image_by_rid(
                                &rid,
                                pending_img_width_px,
                                ctx,
                                &mut current_p,
                                &mut active_link_href,
                                &mut link_inner_html,
                            );
                        }
                    }
                    b"imagedata" if in_drawing => {
                        if let Some(rid) = attr_val(e, b"id") {
                            embed_image_by_rid(
                                &rid,
                                pending_img_width_px,
                                ctx,
                                &mut current_p,
                                &mut active_link_href,
                                &mut link_inner_html,
                            );
                        }
                    }
                    b"b" if in_rpr => run_style.bold = is_enabled_flag(e),
                    b"i" if in_rpr => run_style.italic = is_enabled_flag(e),
                    b"u" if in_rpr => run_style.underline = is_underline_enabled(e),
                    b"strike" | b"dstrike" if in_rpr => run_style.strike = is_enabled_flag(e),
                    b"vertAlign" if in_rpr => {
                        if let Some(v) = attr_val(e, b"val") {
                            run_style.vert_align = match v.as_str() {
                                "superscript" => VertAlign::Superscript,
                                "subscript" => VertAlign::Subscript,
                                _ => VertAlign::Baseline,
                            };
                        }
                    }
                    b"sz" if in_rpr => {
                        if let Some(hp) = attr_val(e, b"val").and_then(|v| v.parse::<f32>().ok()) {
                            let pt = hp / 2.0;
                            if (6.0..=72.0).contains(&pt) {
                                run_style.font_size_pt = Some(pt);
                            }
                        }
                    }
                    b"color" if in_rpr => {
                        if let Some(hex) = attr_val(e, b"val").and_then(|v| normalize_hex_color(&v))
                        {
                            run_style.color = Some(hex);
                        }
                    }
                    b"highlight" if in_rpr => {
                        if let Some(val) = attr_val(e, b"val") {
                            run_style.highlight = map_highlight_color(&val);
                        }
                    }
                    b"rFonts" if in_rpr => {
                        if let Some(font) = attr_val(e, b"ascii").or_else(|| attr_val(e, b"hAnsi"))
                        {
                            run_style.font_family = Some(font);
                        }
                    }
                    b"t" if in_run => in_text = true,
                    b"br" if in_run => {
                        let br_type = attr_val(e, b"type").unwrap_or_default();
                        flush_run(
                            &mut current_p,
                            &run_style,
                            &mut run_text,
                            active_link_href.is_some(),
                            &mut link_inner_html,
                        );
                        if br_type == "page" {
                            if is_body && table_stack.is_empty() {
                                if !current_p.has_content {
                                    current_p.page_break_before = true;
                                } else {
                                    split_paragraph_for_page_break(
                                        &mut top_blocks,
                                        &mut current_p,
                                        &mut consecutive_blank_ps,
                                    );
                                }
                            }
                        } else if active_link_href.is_some() {
                            link_inner_html.push_str("<br>");
                            current_p.has_content = true;
                        } else {
                            current_p.inner_html.push_str("<br>");
                            current_p.has_content = true;
                        }
                    }
                    b"lastRenderedPageBreak" if in_run && is_body && table_stack.is_empty() => {
                        flush_run(
                            &mut current_p,
                            &run_style,
                            &mut run_text,
                            active_link_href.is_some(),
                            &mut link_inner_html,
                        );
                        if !current_p.has_content {
                            current_p.page_break_before = true;
                        } else {
                            split_paragraph_for_page_break(
                                &mut top_blocks,
                                &mut current_p,
                                &mut consecutive_blank_ps,
                            );
                        }
                    }
                    b"tab" if in_run => {
                        run_text.push('\t');
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => {
                let local = e.local_name();
                if math_depth > 0 {
                    buf.clear();
                    continue;
                }
                match local.as_ref().as_bytes() {
                    b"top" | b"bottom" | b"left" | b"right" | b"insideH" | b"insideV"
                        if table_stack.last().map(|t| t.in_tbl_borders).unwrap_or(false) =>
                    {
                        if let Some(ts) = table_stack.last_mut() {
                            ts.saw_any_border = true;
                            if let Some(v) = attr_val(e, b"val") {
                                if !matches!(v.as_str(), "none" | "nil") {
                                    ts.saw_visible_border = true;
                                }
                            }
                        }
                    }
                    b"tblHeader" => {
                        if let Some(ts) = table_stack.last_mut() {
                            if let Some(row) = ts.current_row.as_mut() {
                                row.is_header = true;
                            }
                        }
                    }
                    b"gridSpan" if table_stack.last().map(|t| t.in_tcpr).unwrap_or(false) => {
                        if let Some(ts) = table_stack.last_mut() {
                            if let (Some(cell), Some(val)) = (
                                ts.current_cell.as_mut(),
                                attr_val(e, b"val").and_then(|v| v.parse::<usize>().ok()),
                            ) {
                                cell.colspan = val.max(1);
                            }
                        }
                    }
                    b"vMerge" if table_stack.last().map(|t| t.in_tcpr).unwrap_or(false) => {
                        if let Some(ts) = table_stack.last_mut() {
                            if let Some(cell) = ts.current_cell.as_mut() {
                                let val = attr_val(e, b"val").unwrap_or_default();
                                cell.vmerge = Some(if val == "restart" {
                                    VMergeKind::Restart
                                } else {
                                    VMergeKind::Continue
                                });
                            }
                        }
                    }
                    b"shd" if table_stack.last().map(|t| t.in_tcpr).unwrap_or(false) => {
                        if let Some(ts) = table_stack.last_mut() {
                            if let (Some(cell), Some(fill)) = (
                                ts.current_cell.as_mut(),
                                attr_val(e, b"fill").and_then(|v| normalize_hex_color(&v)),
                            ) {
                                if fill != "#ffffff" && fill != "#FFFFFF" {
                                    cell.bg_color = Some(fill);
                                }
                            }
                        }
                    }
                    b"p" if math_depth == 0 => {
                        if table_stack.is_empty()
                            && is_body
                            && !top_blocks.is_empty()
                            && !matches!(top_blocks.last(), Some(DocxBlock::PageBreak))
                            && consecutive_blank_ps < 5
                        {
                            consecutive_blank_ps += 1;
                            let mut blank = DocxParagraph::default();
                            apply_style_def_to_paragraph(
                                &mut blank,
                                &mut DocxRunStyle::default(),
                                &ctx.doc_defaults,
                            );
                            blank.inner_html = "<br>".to_string();
                            blank.first_line_indent_px = None;
                            top_blocks.push(DocxBlock::Paragraph(blank));
                        }
                    }
                    b"sectPr" if in_ppr => {
                        current_p.page_break_after = true;
                    }
                    b"type" if in_ppr_sectpr => {
                        if let Some(val) = attr_val(e, b"val") {
                            if val.eq_ignore_ascii_case("continuous") {
                                ppr_sectpr_is_continuous = true;
                            }
                        }
                    }
                    b"pStyle" if in_ppr && !in_ppr_sectpr => {
                        if let Some(style_id) = attr_val(e, b"val") {
                            apply_paragraph_style_id(&mut current_p, &mut p_default_run, &style_id, &ctx.styles);
                        }
                    }
                    b"outlineLvl" if in_ppr && !in_ppr_sectpr => {
                        if let Some(v) = attr_val(e, b"val").and_then(|s| s.parse::<u8>().ok()) {
                            if v <= 3 {
                                current_p.heading_level = Some(v + 1);
                            }
                        }
                    }
                    b"jc" if in_ppr && !in_ppr_sectpr => {
                        if let Some(v) = attr_val(e, b"val") {
                            current_p.alignment = map_alignment(&v);
                        }
                    }
                    b"spacing" if in_ppr && !in_ppr_sectpr => {
                        parse_spacing_attrs(
                            e,
                            &mut current_p.space_before_pt,
                            &mut current_p.space_after_pt,
                            &mut current_p.line_height,
                        );
                    }
                    b"ind" if in_ppr && !in_ppr_sectpr => {
                        apply_ind_attrs(e, &mut current_p);
                    }
                    b"pageBreakBefore" if in_ppr && !in_ppr_sectpr => {
                        current_p.page_break_before = is_enabled_flag(e);
                    }
                    b"numPr" if in_ppr && !in_ppr_sectpr => {
                        if current_p.list_type.is_none() {
                            current_p.list_type = Some(DocxListType::Bullet);
                        }
                    }
                    b"numId" if in_numpr => {
                        if let Some(num_id) = attr_val(e, b"val") {
                            if num_id != "0" {
                                current_p.list_type = Some(
                                    ctx.numbering
                                        .get(&num_id)
                                        .copied()
                                        .unwrap_or(DocxListType::Bullet),
                                );
                            }
                        }
                    }
                    b"extent" if in_drawing => {
                        if let Some(cx) = attr_val(e, b"cx").and_then(|v| v.parse::<u64>().ok()) {
                            let px = (cx / 9525) as u32;
                            if px > 12 {
                                pending_img_width_px = Some(px.min(640));
                            }
                        }
                    }
                    b"blip" if in_drawing => {
                        if let Some(rid) = attr_val(e, b"embed").or_else(|| attr_val(e, b"link")) {
                            embed_image_by_rid(
                                &rid,
                                pending_img_width_px,
                                ctx,
                                &mut current_p,
                                &mut active_link_href,
                                &mut link_inner_html,
                            );
                        }
                    }
                    b"imagedata" if in_drawing => {
                        if let Some(rid) = attr_val(e, b"id") {
                            embed_image_by_rid(
                                &rid,
                                pending_img_width_px,
                                ctx,
                                &mut current_p,
                                &mut active_link_href,
                                &mut link_inner_html,
                            );
                        }
                    }
                    b"b" if in_rpr => run_style.bold = is_enabled_flag(e),
                    b"i" if in_rpr => run_style.italic = is_enabled_flag(e),
                    b"u" if in_rpr => run_style.underline = is_underline_enabled(e),
                    b"strike" | b"dstrike" if in_rpr => run_style.strike = is_enabled_flag(e),
                    b"vertAlign" if in_rpr => {
                        if let Some(v) = attr_val(e, b"val") {
                            run_style.vert_align = match v.as_str() {
                                "superscript" => VertAlign::Superscript,
                                "subscript" => VertAlign::Subscript,
                                _ => VertAlign::Baseline,
                            };
                        }
                    }
                    b"sz" if in_rpr => {
                        if let Some(hp) = attr_val(e, b"val").and_then(|v| v.parse::<f32>().ok()) {
                            let pt = hp / 2.0;
                            if (6.0..=72.0).contains(&pt) {
                                run_style.font_size_pt = Some(pt);
                            }
                        }
                    }
                    b"color" if in_rpr => {
                        if let Some(hex) = attr_val(e, b"val").and_then(|v| normalize_hex_color(&v))
                        {
                            run_style.color = Some(hex);
                        }
                    }
                    b"highlight" if in_rpr => {
                        if let Some(val) = attr_val(e, b"val") {
                            run_style.highlight = map_highlight_color(&val);
                        }
                    }
                    b"rFonts" if in_rpr => {
                        if let Some(font) = attr_val(e, b"ascii").or_else(|| attr_val(e, b"hAnsi"))
                        {
                            run_style.font_family = Some(font);
                        }
                    }
                    b"br" if in_run => {
                        let br_type = attr_val(e, b"type").unwrap_or_default();
                        flush_run(
                            &mut current_p,
                            &run_style,
                            &mut run_text,
                            active_link_href.is_some(),
                            &mut link_inner_html,
                        );
                        if br_type == "page" {
                            if is_body && table_stack.is_empty() {
                                if !current_p.has_content {
                                    current_p.page_break_before = true;
                                } else {
                                    split_paragraph_for_page_break(
                                        &mut top_blocks,
                                        &mut current_p,
                                        &mut consecutive_blank_ps,
                                    );
                                }
                            }
                        } else if active_link_href.is_some() {
                            link_inner_html.push_str("<br>");
                            current_p.has_content = true;
                        } else {
                            current_p.inner_html.push_str("<br>");
                            current_p.has_content = true;
                        }
                    }
                    b"lastRenderedPageBreak" if in_run && is_body && table_stack.is_empty() => {
                        flush_run(
                            &mut current_p,
                            &run_style,
                            &mut run_text,
                            active_link_href.is_some(),
                            &mut link_inner_html,
                        );
                        if !current_p.has_content {
                            current_p.page_break_before = true;
                        } else {
                            split_paragraph_for_page_break(
                                &mut top_blocks,
                                &mut current_p,
                                &mut consecutive_blank_ps,
                            );
                        }
                    }
                    b"tab" if in_run => {
                        run_text.push('\t');
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(ref e)) => {
                let decoded = e.xml10_content();
                if math_in_text {
                    push_math_str(&mut math_stack, &escape_html(&decoded));
                } else if in_text {
                    run_text.push_str(&decoded);
                }
            }
            Ok(Event::GeneralRef(ref e)) => {
                let decoded = resolve_general_ref(e);
                if math_in_text {
                    push_math_str(&mut math_stack, &escape_html(&decoded));
                } else if in_text {
                    run_text.push_str(&decoded);
                }
            }
            Ok(Event::End(ref e)) => {
                let qname = e.name();
                let is_math_ns = qname.as_ref().starts_with("m:");
                let local = e.local_name();

                if is_math_ns {
                    match local.as_ref().as_bytes() {
                        b"t" => math_in_text = false,
                        b"f" if math_depth > 0 => {
                            if let Some(MathNode::Fraction { num, den, .. }) = math_stack.pop() {
                                let rendered = format!("({num}) / ({den})");
                                push_math_str(&mut math_stack, &rendered);
                            }
                        }
                        b"sSup" if math_depth > 0 => {
                            if let Some(MathNode::Sup { base, sup, .. }) = math_stack.pop() {
                                let rendered = format!("{base}<sup>{sup}</sup>");
                                push_math_str(&mut math_stack, &rendered);
                            }
                        }
                        b"sSub" if math_depth > 0 => {
                            if let Some(MathNode::Sub { base, sub, .. }) = math_stack.pop() {
                                let rendered = format!("{base}<sub>{sub}</sub>");
                                push_math_str(&mut math_stack, &rendered);
                            }
                        }
                        b"oMath" => {
                            if math_depth == 1 {
                                if let Some(MathNode::Root(math_html)) = math_stack.pop() {
                                    if !math_html.trim().is_empty() {
                                        current_p.has_content = true;
                                        current_p.inner_html.push_str("<em>");
                                        current_p.inner_html.push_str(&math_html);
                                        current_p.inner_html.push_str("</em>");
                                    }
                                }
                            }
                            math_depth = math_depth.saturating_sub(1);
                        }
                        _ => {}
                    }
                    buf.clear();
                    continue;
                }

                match local.as_ref().as_bytes() {
                    b"t" => in_text = false,
                    b"drawing" | b"pict" => {
                        in_drawing = false;
                        pending_img_width_px = None;
                    }
                    b"rPr" => in_rpr = false,
                    b"r" if in_run => {
                        flush_run(
                            &mut current_p,
                            &run_style,
                            &mut run_text,
                            active_link_href.is_some(),
                            &mut link_inner_html,
                        );
                        in_run = false;
                    }
                    b"hyperlink" if active_link_href.is_some() => {
                        if let Some(href) = active_link_href.take() {
                            if !link_inner_html.is_empty() {
                                current_p.has_content = true;
                                current_p.inner_html.push_str(&format!(
                                    r#"<a href="{}" target="_blank">{}</a>"#,
                                    escape_html(&href),
                                    link_inner_html
                                ));
                                link_inner_html.clear();
                            }
                        }
                    }
                    b"numPr" => in_numpr = false,
                    b"sectPr" if in_ppr_sectpr => {
                        if !ppr_sectpr_is_continuous {
                            current_p.page_break_after = true;
                        }
                        in_ppr_sectpr = false;
                    }
                    b"pPr" => {
                        in_ppr = false;
                        in_ppr_sectpr = false;
                    }
                    b"p" if in_paragraph => {
                        let mut p = std::mem::take(&mut current_p);
                        in_paragraph = false;
                        let break_before = p.page_break_before;
                        let break_after = p.page_break_after;

                        if table_stack.is_empty() {
                            if break_before && is_body {
                                push_page_break_dedup(&mut top_blocks, &mut consecutive_blank_ps);
                            }
                            if p.has_content {
                                consecutive_blank_ps = 0;
                                top_blocks.push(DocxBlock::Paragraph(p));
                            } else if is_body
                                && !break_before
                                && !break_after
                                && !top_blocks.is_empty()
                                && !matches!(top_blocks.last(), Some(DocxBlock::PageBreak))
                                && consecutive_blank_ps < 5
                            {
                                consecutive_blank_ps += 1;
                                p.inner_html = "<br>".to_string();
                                p.first_line_indent_px = None;
                                top_blocks.push(DocxBlock::Paragraph(p));
                            }
                            if break_after && is_body {
                                push_page_break_dedup(&mut top_blocks, &mut consecutive_blank_ps);
                            }
                        } else if p.has_content {
                            push_block(&mut top_blocks, &mut table_stack, DocxBlock::Paragraph(p));
                        }
                    }
                    b"tcPr" => {
                        if let Some(ts) = table_stack.last_mut() {
                            ts.in_tcpr = false;
                        }
                    }
                    b"tc" => {
                        if let Some(ts) = table_stack.last_mut() {
                            if let Some(cell) = ts.current_cell.take() {
                                if let Some(row) = ts.current_row.as_mut() {
                                    row.cells.push(cell);
                                }
                            }
                        }
                    }
                    b"tr" => {
                        if let Some(ts) = table_stack.last_mut() {
                            if let Some(row) = ts.current_row.take() {
                                if !row.cells.is_empty() {
                                    ts.table.rows.push(row);
                                }
                            }
                        }
                    }
                    b"tblBorders" => {
                        if let Some(ts) = table_stack.last_mut() {
                            ts.in_tbl_borders = false;
                        }
                    }
                    b"tbl" => {
                        if let Some(mut ts) = table_stack.pop() {
                            ts.table.borderless = ts.saw_any_border && !ts.saw_visible_border;
                            resolve_table_vmerges(&mut ts.table);
                            if !ts.table.rows.is_empty() {
                                if table_stack.is_empty() {
                                    consecutive_blank_ps = 0;
                                }
                                push_block(
                                    &mut top_blocks,
                                    &mut table_stack,
                                    DocxBlock::Table(ts.table),
                                );
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(err) => {
                return Err(AppError::BadRequest(format!(
                    "Malformed .docx XML content: {}",
                    err
                )));
            }
            _ => {}
        }
        buf.clear();
    }

    // Trim trailing page breaks and trailing blank spacer lines
    while let Some(last) = top_blocks.last() {
        match last {
            DocxBlock::PageBreak => {
                top_blocks.pop();
            }
            DocxBlock::Paragraph(p) if !p.has_content && p.inner_html == "<br>" => {
                top_blocks.pop();
            }
            _ => break,
        }
    }

    Ok(top_blocks)
}

fn push_page_break_dedup(top_blocks: &mut Vec<DocxBlock>, consecutive_blank_ps: &mut usize) {
    if top_blocks.is_empty() || matches!(top_blocks.last(), Some(DocxBlock::PageBreak)) {
        return;
    }
    *consecutive_blank_ps = 0;
    top_blocks.push(DocxBlock::PageBreak);
}

fn split_paragraph_for_page_break(
    top_blocks: &mut Vec<DocxBlock>,
    current_p: &mut DocxParagraph,
    consecutive_blank_ps: &mut usize,
) {
    if current_p.page_break_before {
        push_page_break_dedup(top_blocks, consecutive_blank_ps);
    }
    let finished = DocxParagraph {
        heading_level: current_p.heading_level,
        list_type: current_p.list_type,
        alignment: current_p.alignment.clone(),
        indent_px: current_p.indent_px,
        first_line_indent_px: current_p.first_line_indent_px,
        space_before_pt: current_p.space_before_pt,
        space_after_pt: current_p.space_after_pt,
        line_height: current_p.line_height,
        page_break_before: false,
        page_break_after: false,
        inner_html: std::mem::take(&mut current_p.inner_html),
        has_content: true,
    };
    *consecutive_blank_ps = 0;
    top_blocks.push(DocxBlock::Paragraph(finished));
    push_page_break_dedup(top_blocks, consecutive_blank_ps);

    current_p.has_content = false;
    current_p.page_break_before = false;
    current_p.page_break_after = false;
    current_p.first_line_indent_px = Some(0);
}

fn apply_ind_attrs(e: &quick_xml::events::BytesStart<'_>, current_p: &mut DocxParagraph) {
    if let Some(left) = attr_val(e, b"left").and_then(|v| v.parse::<i32>().ok()) {
        if left > 200 {
            // 20 twips = 1 pt ≈ 1.33 px -> left / 15
            current_p.indent_px = Some(((left / 15) as u32).min(180));
        } else if left <= 0 {
            current_p.indent_px = None;
        }
    }
    if let Some(fl) = attr_val(e, b"firstLine").and_then(|v| v.parse::<i32>().ok()) {
        current_p.first_line_indent_px = Some((fl / 15).clamp(0, 140));
    } else if let Some(hang) = attr_val(e, b"hanging").and_then(|v| v.parse::<i32>().ok()) {
        if hang > 0 {
            current_p.first_line_indent_px = Some(0);
        }
    }
}

fn embed_image_by_rid(
    rid: &str,
    width_px: Option<u32>,
    ctx: &DocxPartContext,
    current_p: &mut DocxParagraph,
    active_link_href: &mut Option<String>,
    link_inner_html: &mut String,
) {
    let Some(rel) = ctx.rels.get(rid) else {
        return;
    };
    if rel.is_external {
        return;
    }
    let path = resolve_word_target(&rel.target);
    let Some(data_uri) = ctx.media.get(&path) else {
        return;
    };
    let width_attr = width_px
        .map(|w| format!(r#" width="{}""#, w))
        .unwrap_or_default();
    let img_tag = format!(r#"<img src="{}" alt="Embedded image"{}>"#, data_uri, width_attr);
    current_p.has_content = true;
    if active_link_href.is_some() {
        link_inner_html.push_str(&img_tag);
    } else {
        current_p.inner_html.push_str(&img_tag);
    }
}

fn resolve_table_vmerges(table: &mut DocxTable) {
    let num_rows = table.rows.len();
    for r in 0..num_rows {
        let num_cells = table.rows[r].cells.len();
        for c in 0..num_cells {
            if table.rows[r].cells[c].vmerge == Some(VMergeKind::Restart) {
                let mut span = 1usize;
                for nr in (r + 1)..num_rows {
                    if let Some(below) = table.rows[nr].cells.get_mut(c) {
                        if below.vmerge == Some(VMergeKind::Continue) {
                            below.skip = true;
                            span += 1;
                        } else {
                            break;
                        }
                    } else {
                        break;
                    }
                }
                table.rows[r].cells[c].rowspan = span;
            }
        }
    }
}

fn apply_style_def_to_paragraph(
    p: &mut DocxParagraph,
    p_default_run: &mut DocxRunStyle,
    def: &DocxStyleDef,
) {
    if let Some(lvl) = def.heading_level {
        p.heading_level = Some(lvl);
    }
    if let Some(ref align) = def.alignment {
        p.alignment = Some(align.clone());
    }
    if let Some(lt) = def.list_type {
        p.list_type = Some(lt);
    }
    if let Some(pbb) = def.page_break_before {
        p.page_break_before = pbb;
    }
    if let Some(before) = def.space_before_pt {
        p.space_before_pt = Some(before);
    }
    if let Some(after) = def.space_after_pt {
        p.space_after_pt = Some(after);
    }
    if let Some(lh) = def.line_height {
        p.line_height = Some(lh);
    }
    if let Some(fl) = def.first_line_indent_px {
        p.first_line_indent_px = Some(fl);
    }
    if let Some(b) = def.bold {
        p_default_run.bold = b;
    }
    if let Some(i) = def.italic {
        p_default_run.italic = i;
    }
    if def.heading_level.is_none() {
        if let Some(sz) = def.font_size_pt {
            p_default_run.font_size_pt = Some(sz);
        }
    }
    if let Some(ref c) = def.color {
        p_default_run.color = Some(c.clone());
    }
    if let Some(ref ff) = def.font_family {
        p_default_run.font_family = Some(ff.clone());
    }
}

fn apply_paragraph_style_id(
    p: &mut DocxParagraph,
    p_default_run: &mut DocxRunStyle,
    style_id: &str,
    styles: &HashMap<String, DocxStyleDef>,
) {
    if let Some(level) = heading_from_style_name(style_id) {
        p.heading_level = Some(level);
    }
    let lower = style_id.to_ascii_lowercase();
    if lower.contains("listbullet") {
        p.list_type = Some(DocxListType::Bullet);
    } else if lower.contains("listnumber") {
        p.list_type = Some(DocxListType::Ordered);
    }

    if let Some(def) = styles.get(style_id) {
        apply_style_def_to_paragraph(p, p_default_run, def);
    }
}

fn heading_from_style_name(style: &str) -> Option<u8> {
    let lower = style.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "title" | "titulo" | "título" | "heading1" | "heading 1" | "ttulo1" | "titulo1" | "título 1"
    ) {
        Some(1)
    } else if matches!(
        lower.as_str(),
        "subtitle"
            | "subtitulo"
            | "subtítulo"
            | "heading2"
            | "heading 2"
            | "ttulo2"
            | "titulo2"
            | "título 2"
    ) {
        Some(2)
    } else if matches!(
        lower.as_str(),
        "heading3" | "heading 3" | "ttulo3" | "titulo3" | "título 3"
    ) {
        Some(3)
    } else if matches!(
        lower.as_str(),
        "heading4" | "heading 4" | "ttulo4" | "titulo4" | "título 4"
    ) {
        Some(4)
    } else {
        None
    }
}

fn preserve_docx_spaces(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\t' {
            // Preserve Word tab stops cleanly across HTML & ProseMirror DOMParser
            out.push_str("\u{00A0}\u{00A0}\u{00A0}\u{00A0}");
        } else if ch == ' ' {
            let mut count = 1usize;
            while matches!(chars.peek(), Some(' ')) {
                chars.next();
                count += 1;
            }
            if count == 1 {
                out.push(' ');
            } else {
                // Multi-space runs: alternate NBSP and space, ending on NBSP so
                // ProseMirror DOMParser preserves exact spacing without collapsing.
                for i in 0..count {
                    if i == count - 1 || i % 2 == 0 {
                        out.push('\u{00A0}');
                    } else {
                        out.push(' ');
                    }
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn flush_run(
    p: &mut DocxParagraph,
    style: &DocxRunStyle,
    run_text: &mut String,
    in_link: bool,
    link_inner_html: &mut String,
) {
    if run_text.is_empty() {
        return;
    }
    if !run_text.trim().is_empty() || run_text.contains('\t') {
        p.has_content = true;
    }
    let preserved = preserve_docx_spaces(run_text);
    let mut fragment = escape_html(&preserved);

    let mut span_styles: Vec<String> = Vec::new();
    if let Some(pt) = style.font_size_pt {
        // Skip default 11pt/12pt normal size noise unless explicitly distinct
        if (pt - 11.0).abs() > 0.6 {
            span_styles.push(format!("font-size: {:.0}pt", pt));
        }
    }
    if let Some(ref color) = style.color {
        span_styles.push(format!("color: {color}"));
    }
    if let Some(ref bg) = style.highlight {
        span_styles.push(format!("background-color: {bg}"));
    }
    if let Some(ref ff) = style.font_family {
        let clean_ff: String = ff
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-'))
            .collect();
        if !clean_ff.is_empty() {
            span_styles.push(format!("font-family: {clean_ff}"));
        }
    }

    if !span_styles.is_empty() {
        fragment = format!(r#"<span style="{}">{}</span>"#, span_styles.join("; "), fragment);
    }
    match style.vert_align {
        VertAlign::Superscript => fragment = format!("<sup>{fragment}</sup>"),
        VertAlign::Subscript => fragment = format!("<sub>{fragment}</sub>"),
        VertAlign::Baseline => {}
    }
    if style.strike {
        fragment = format!("<s>{fragment}</s>");
    }
    if style.underline {
        fragment = format!("<u>{fragment}</u>");
    }
    if style.italic {
        fragment = format!("<em>{fragment}</em>");
    }
    if style.bold {
        fragment = format!("<strong>{fragment}</strong>");
    }

    if in_link {
        link_inner_html.push_str(&fragment);
    } else {
        p.inner_html.push_str(&fragment);
    }
    run_text.clear();
}

fn render_blocks(blocks: &[DocxBlock]) -> String {
    if blocks.is_empty() {
        return "<p></p>".to_string();
    }

    let mut out = String::new();
    let mut open_list: Option<DocxListType> = None;

    for block in blocks {
        match block {
            DocxBlock::PageBreak => {
                close_list(&mut out, &mut open_list);
                out.push_str(r#"<hr class="doc-page-break">"#);
            }
            DocxBlock::Table(table) => {
                close_list(&mut out, &mut open_list);
                out.push_str(&render_table(table));
            }
            DocxBlock::Paragraph(p) => match p.list_type {
                Some(list_kind) => {
                    if open_list != Some(list_kind) {
                        close_list(&mut out, &mut open_list);
                        match list_kind {
                            DocxListType::Bullet => out.push_str("<ul>"),
                            DocxListType::Ordered => out.push_str("<ol>"),
                        }
                        open_list = Some(list_kind);
                    }
                    out.push_str("<li>");
                    out.push_str(&render_paragraph_tag("p", p));
                    out.push_str("</li>");
                }
                None => {
                    close_list(&mut out, &mut open_list);
                    let tag = match p.heading_level {
                        Some(1) => "h1",
                        Some(2) => "h2",
                        Some(3) => "h3",
                        Some(4) => "h4",
                        _ => "p",
                    };
                    out.push_str(&render_paragraph_tag(tag, p));
                }
            },
        }
    }

    close_list(&mut out, &mut open_list);
    out
}

fn render_paragraph_tag(tag: &str, p: &DocxParagraph) -> String {
    let mut styles = Vec::new();
    if let Some(ref align) = p.alignment {
        styles.push(format!("text-align: {align}"));
    }
    if let Some(indent) = p.indent_px {
        styles.push(format!("padding-left: {indent}px"));
    }
    if let Some(fl) = p.first_line_indent_px {
        if fl > 0
            && p.list_type.is_none()
            && p.heading_level.is_none()
            && p.alignment.as_deref() != Some("center")
        {
            styles.push(format!("text-indent: {fl}px"));
        }
    }
    if let Some(before) = p.space_before_pt {
        if before > 0.0 || p.heading_level.is_some() {
            styles.push(format!("margin-top: {:.1}pt", before));
        }
    }
    if let Some(after) = p.space_after_pt {
        styles.push(format!("margin-bottom: {:.1}pt", after));
    }
    if let Some(lh) = p.line_height {
        if (lh - 1.15).abs() > 0.05 {
            styles.push(format!("line-height: {:.2}", lh));
        }
    }
    let style_attr = if styles.is_empty() {
        String::new()
    } else {
        format!(r#" style="{}""#, styles.join("; "))
    };
    format!("<{tag}{style_attr}>{}</{tag}>", p.inner_html)
}

fn render_table(table: &DocxTable) -> String {
    let class_attr = if table.borderless {
        r#" class="doc-table-borderless""#
    } else {
        r#" class="doc-table-grid""#
    };
    let mut out = format!("<table{class_attr}><tbody>");
    for (row_idx, row) in table.rows.iter().enumerate() {
        out.push_str("<tr>");
        let use_th = !table.borderless && (row.is_header || (row_idx == 0 && table.rows.len() > 1));
        for cell in &row.cells {
            if cell.skip {
                continue;
            }
            let tag = if use_th { "th" } else { "td" };
            let mut attrs = String::new();
            if cell.colspan > 1 {
                attrs.push_str(&format!(r#" colspan="{}""#, cell.colspan));
            }
            if cell.rowspan > 1 {
                attrs.push_str(&format!(r#" rowspan="{}""#, cell.rowspan));
            }
            if let Some(ref bg) = cell.bg_color {
                attrs.push_str(&format!(r#" style="background-color: {bg}""#));
            }
            let cell_html = if cell.blocks.is_empty() {
                "<p></p>".to_string()
            } else {
                render_blocks(&cell.blocks)
            };
            out.push_str(&format!("<{tag}{attrs}>{cell_html}</{tag}>"));
        }
        out.push_str("</tr>");
    }
    out.push_str("</tbody></table>");
    out
}

fn close_list(out: &mut String, open_list: &mut Option<DocxListType>) {
    if let Some(kind) = open_list.take() {
        match kind {
            DocxListType::Bullet => out.push_str("</ul>"),
            DocxListType::Ordered => out.push_str("</ol>"),
        }
    }
}

fn map_alignment(val: &str) -> Option<String> {
    match val.to_ascii_lowercase().as_str() {
        "center" => Some("center".into()),
        "right" | "end" => Some("right".into()),
        "both" | "distribute" => Some("justify".into()),
        "left" | "start" => Some("left".into()),
        _ => None,
    }
}

fn normalize_hex_color(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_start_matches('#');
    if trimmed.eq_ignore_ascii_case("auto") || trimmed.len() != 6 {
        return None;
    }
    if trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        // Ignore pure black default so normal text adapts cleanly
        if trimmed.eq_ignore_ascii_case("000000") {
            return None;
        }
        Some(format!("#{trimmed}"))
    } else {
        None
    }
}

fn map_highlight_color(val: &str) -> Option<String> {
    match val.to_ascii_lowercase().as_str() {
        "yellow" => Some("#fef08a".into()),
        "green" => Some("#bbf7d0".into()),
        "cyan" => Some("#a5f3fc".into()),
        "magenta" => Some("#f5d0fe".into()),
        "red" => Some("#fecaca".into()),
        "blue" => Some("#bfdbfe".into()),
        "lightgray" | "lightGray" => Some("#e5e7eb".into()),
        _ => None,
    }
}

fn attr_val(e: &quick_xml::events::BytesStart<'_>, target_local: &[u8]) -> Option<String> {
    for attr in e.attributes().flatten() {
        if attr.key.local_name().as_ref().as_bytes() == target_local {
            if let Ok(v) = attr.normalized_value(quick_xml::XmlVersion::default()) {
                return Some(v.into_owned());
            }
        }
    }
    None
}

fn is_enabled_flag(e: &quick_xml::events::BytesStart<'_>) -> bool {
    match attr_val(e, b"val") {
        Some(v) => !matches!(v.to_ascii_lowercase().as_str(), "0" | "false" | "off"),
        None => true,
    }
}

fn is_underline_enabled(e: &quick_xml::events::BytesStart<'_>) -> bool {
    match attr_val(e, b"val") {
        Some(v) => !matches!(v.to_ascii_lowercase().as_str(), "none" | "0" | "false"),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn build_test_docx(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut cursor);
            let options = SimpleFileOptions::default();
            for (name, data) in entries {
                zip.start_file(*name, options).unwrap();
                zip.write_all(data).unwrap();
            }
            zip.finish().unwrap();
        }
        cursor.into_inner()
    }

    #[test]
    fn imports_txt_file_with_paragraphs_and_escaping() {
        let content = b"Hello <script>world</script>\nSecond line\n\nSecond paragraph";
        let imported = parse_import_file("meeting_notes.txt", content).unwrap();
        assert_eq!(imported.suggested_title, "meeting notes");
        assert_eq!(imported.source_format, "txt");
        assert!(imported.content_html.contains("&lt;script&gt;"));
        assert!(imported.content_html.contains("<br>"));
        assert!(imported.content_html.contains("<p>Second paragraph</p>"));
    }

    #[test]
    fn imports_markdown_with_headings_lists_and_sanitization() {
        let md = b"# Roadmap\n\n- **Rust** core\n- *Tiptap* editor\n\n<script>evil()</script>";
        let imported = parse_import_file("product-roadmap.md", md).unwrap();
        assert_eq!(imported.suggested_title, "product roadmap");
        assert!(imported.content_html.contains("<h1>Roadmap</h1>"));
        assert!(imported.content_html.contains("<strong>Rust</strong>"));
        assert!(imported.content_html.contains("<em>Tiptap</em>"));
        assert!(!imported.content_html.contains("script"));
    }

    #[test]
    fn imports_complex_academic_docx_with_header_footer_table_colspan_image_math_and_lists() {
        let doc_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
        <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
                    xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
                    xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math">
          <w:body>
            <w:p>
              <w:pPr><w:pStyle w:val="Heading1"/><w:jc w:val="center"/></w:pPr>
              <w:r><w:t>Design Spec</w:t></w:r>
            </w:p>
            <w:p>
              <w:r><w:rPr><w:b/></w:rPr><w:t>Bold</w:t></w:r>
              <w:r><w:tab/></w:r>
              <w:r><w:rPr><w:i/><w:u w:val="single"/><w:vertAlign w:val="superscript"/></w:rPr><w:t>2</w:t></w:r>
            </w:p>
            <w:p>
              <m:oMath>
                <m:sSub><m:e><m:t>GDP</m:t></m:e><m:sub><m:t>e</m:t></m:sub></m:sSub>
                <m:t>=</m:t>
                <m:f><m:num><m:t>Cd</m:t></m:num><m:den><m:t>Pv</m:t></m:den></m:f>
              </m:oMath>
            </w:p>
            <w:tbl>
              <w:tr>
                <w:tc><w:p><w:r><w:t>Param</w:t></w:r></w:p></w:tc>
                <w:tc><w:p><w:r><w:t>Score</w:t></w:r></w:p></w:tc>
              </w:tr>
              <w:tr>
                <w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Total Row</w:t></w:r></w:p></w:tc>
              </w:tr>
            </w:tbl>
            <w:p>
              <w:pPr><w:numPr><w:numId w:val="2"/></w:numPr></w:pPr>
              <w:r><w:t>Step One</w:t></w:r>
            </w:p>
            <w:p>
              <w:pPr><w:numPr><w:numId w:val="2"/></w:numPr></w:pPr>
              <w:r><w:t>Step Two</w:t></w:r>
            </w:p>
            <w:sectPr>
              <w:headerReference w:type="default" r:id="rIdHdr1"/>
              <w:footerReference w:type="default" r:id="rIdFtr1"/>
            </w:sectPr>
          </w:body>
        </w:document>"#;

        let doc_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
          <Relationship Id="rIdHdr1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>
          <Relationship Id="rIdFtr1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>
        </Relationships>"#;

        let header_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
        <w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
               xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
               xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
               xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing">
          <w:tbl>
            <w:tblPr><w:tblBorders><w:top w:val="none"/><w:bottom w:val="none"/></w:tblBorders></w:tblPr>
            <w:tr>
              <w:tc><w:p><w:r><w:drawing><wp:extent cx="952500" cy="952500"/><a:blip r:embed="rIdImg1"/></w:drawing></w:r></w:p></w:tc>
              <w:tc><w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t>UNIVERSIDAD NACIONAL DE ITAPUA</w:t></w:r></w:p></w:tc>
            </w:tr>
          </w:tbl>
        </w:hdr>"#;

        let header_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
          <Relationship Id="rIdImg1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/logo.png"/>
        </Relationships>"#;

        let footer_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
        <w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
          <w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:t>www.fiuni.edu.py</w:t></w:r></w:p>
        </w:ftr>"#;

        let num_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
        <w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
          <w:abstractNum w:abstractNumId="10">
            <w:lvl w:ilvl="0"><w:numFmt w:val="decimal"/></w:lvl>
          </w:abstractNum>
          <w:num w:numId="2">
            <w:abstractNumId w:val="10"/>
          </w:num>
        </w:numbering>"#;

        // 1x1 transparent PNG bytes
        let png_bytes: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89,
        ];

        let docx_bytes = build_test_docx(&[
            ("word/document.xml", doc_xml.as_bytes()),
            ("word/_rels/document.xml.rels", doc_rels.as_bytes()),
            ("word/header1.xml", header_xml.as_bytes()),
            ("word/_rels/header1.xml.rels", header_rels.as_bytes()),
            ("word/footer1.xml", footer_xml.as_bytes()),
            ("word/numbering.xml", num_xml.as_bytes()),
            ("word/media/logo.png", png_bytes),
        ]);

        let imported = parse_import_file("Tesis_UNI.docx", &docx_bytes).unwrap();
        assert_eq!(imported.suggested_title, "Tesis UNI");
        // Header with embedded PNG + university banner
        assert!(imported.header_html.contains("data:image/png;base64,"));
        assert!(imported.header_html.contains("UNIVERSIDAD NACIONAL DE ITAPUA"));
        assert!(imported.header_html.contains("doc-table-borderless"));
        // Footer
        assert!(imported.footer_html.contains("www.fiuni.edu.py"));
        // Body: centered H1, superscript, Office Math equation, table with colspan, ordered list
        assert!(imported.content_html.contains("Design Spec"));
        assert!(imported.content_html.contains("text-align:center") || imported.content_html.contains("text-align: center"));
        assert!(imported.content_html.contains("<sup>2</sup>"));
        assert!(imported.content_html.contains("GDP<sub>e</sub>"));
        assert!(imported.content_html.contains("(Cd) / (Pv)"));
        assert!(imported.content_html.contains(r#"colspan="2""#));
        assert!(imported.content_html.contains("Total Row"));
        assert!(imported.content_html.contains("<ol><li><p>Step One</p></li><li><p>Step Two</p></li></ol>"));
    }

    #[test]
    fn imports_docx_spaces_tabs_blank_lines_spacing_and_all_page_breaks() {
        let styles_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
        <w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
          <w:docDefaults>
            <w:pPrDefault>
              <w:pPr>
                <w:spacing w:after="120" w:line="360" w:lineRule="auto"/>
                <w:ind w:firstLine="709"/>
                <w:jc w:val="both"/>
              </w:pPr>
            </w:pPrDefault>
          </w:docDefaults>
          <w:style w:type="paragraph" w:styleId="ChapterHead">
            <w:name w:val="Heading 1"/>
            <w:pPr>
              <w:pageBreakBefore/>
              <w:ind w:firstLine="0"/>
              <w:jc w:val="left"/>
            </w:pPr>
          </w:style>
        </w:styles>"#;

        let doc_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
        <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
          <w:body>
            <w:p>
              <w:pPr><w:pageBreakBefore w:val="0"/><w:ind w:firstLine="0"/><w:jc w:val="center"/></w:pPr>
              <w:r><w:t xml:space="preserve">www.fiuni.edu.py        ingenieria@fiuni.edu.py</w:t></w:r>
            </w:p>
            <w:p>
              <w:pPr><w:spacing w:before="1800" w:after="1700"/><w:ind w:firstLine="0"/><w:jc w:val="center"/></w:pPr>
              <w:r><w:t>Cover Title</w:t></w:r>
            </w:p>
            <w:p>
              <w:pPr><w:ind w:firstLine="0"/><w:sectPr><w:type w:val="nextPage"/></w:sectPr></w:pPr>
              <w:r><w:t>Noviembre, 2026</w:t></w:r>
            </w:p>
            <w:p>
              <w:pPr><w:ind w:firstLine="0"/></w:pPr>
              <w:r><w:t>Nombre:</w:t><w:tab/><w:t>Nicolas</w:t></w:r>
            </w:p>
            <w:p/>
            <w:p>
              <w:r><w:t>Body paragraph with docDefaults indent</w:t></w:r>
            </w:p>
            <w:p>
              <w:pPr><w:sectPr><w:type w:val="continuous"/></w:sectPr></w:pPr>
              <w:r><w:t>Same page continuous section</w:t></w:r>
            </w:p>
            <w:p>
              <w:r><w:t>End of page 2</w:t><w:lastRenderedPageBreak/><w:t>Start of page 3</w:t></w:r>
            </w:p>
            <w:p>
              <w:pPr><w:pStyle w:val="ChapterHead"/></w:pPr>
              <w:r><w:t>Page 4 Chapter</w:t></w:r>
            </w:p>
            <w:p>
              <w:r><w:t>Before explicit break</w:t><w:br w:type="page"/><w:t>Page 5 content</w:t></w:r>
            </w:p>
          </w:body>
        </w:document>"#;

        let docx_bytes = build_test_docx(&[
            ("word/styles.xml", styles_xml.as_bytes()),
            ("word/document.xml", doc_xml.as_bytes()),
        ]);

        let imported = parse_import_file("Thesis_Pages.docx", &docx_bytes).unwrap();
        let html = &imported.content_html;

        // Multi-space run and tab preserved using &nbsp; (serialized by ammonia from \u{00A0})
        assert!(html.contains("&nbsp;"), "Expected &nbsp; for multi-spaces/tabs: {html}");
        assert!(html.contains("www.fiuni.edu.py&nbsp; &nbsp; &nbsp; &nbsp;&nbsp;ingenieria@fiuni.edu.py"), "Multi-space mismatch: {html}");
        assert!(html.contains("Nombre:&nbsp;&nbsp;&nbsp;&nbsp;Nicolas"), "Tab spacing mismatch: {html}");

        // Empty self-closing <w:p/> spacer paragraph preserved as blank line
        assert!(html.contains("<br></p>"), "Expected blank spacer paragraph: {html}");

        // Paragraph spacing & docDefaults first-line indent preserved
        assert!(html.contains("margin-top:90.0pt") || html.contains("margin-top: 90.0pt"), "Missing margin-top: {html}");
        assert!(html.contains("margin-bottom:85.0pt") || html.contains("margin-bottom: 85.0pt"), "Missing margin-bottom: {html}");
        assert!(html.contains("text-indent:47px") || html.contains("text-indent: 47px"), "Missing docDefaults text-indent: {html}");
        assert!(html.contains("line-height:1.5") || html.contains("line-height: 1.5"), "Missing docDefaults line-height: {html}");

        // Exact 4 page breaks -> 5 pages:
        // 1) nextPage sectPr after Noviembre, 2026
        // (continuous sectPr must NOT add a break!)
        // 2) lastRenderedPageBreak mid-paragraph
        // 3) style-inherited pageBreakBefore on ChapterHead
        // 4) explicit w:br type="page" mid-paragraph
        let page_breaks = html.matches("<hr").count();
        assert_eq!(page_breaks, 4, "Expected exactly 4 page breaks (5 pages), got {page_breaks}: {html}");
    }

    #[test]
    fn rejects_unsupported_extension_and_oversized_files() {
        let err = parse_import_file("malware.exe", b"hello").unwrap_err();
        assert!(err.to_string().contains("Unsupported file extension"));

        let huge = vec![b'a'; MAX_UPLOAD_BYTES + 1];
        let err_size = parse_import_file("huge.txt", &huge).unwrap_err();
        assert!(err_size.to_string().contains("maximum allowed size"));
    }

    #[test]
    fn sanitize_export_stem_preserves_segments_across_slashes_and_punctuation() {
        assert_eq!(
            sanitize_export_stem(r#"Q4 "Plan" / 2026: Final?"#),
            "Q4_Plan_2026_Final"
        );
        assert_eq!(sanitize_export_stem("   ///   "), "document");
    }
}

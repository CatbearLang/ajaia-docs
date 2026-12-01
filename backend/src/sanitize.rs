use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
};

use ammonia::Builder;
use quick_xml::{Reader, events::Event};

use crate::models::DocumentStats;

const ALLOWED_RASTER_DATA_PREFIXES: &[&str] = &[
    "data:image/png;base64,",
    "data:image/jpeg;base64,",
    "data:image/jpg;base64,",
    "data:image/gif;base64,",
    "data:image/webp;base64,",
];

fn build_sanitizer<'a>() -> Builder<'a> {
    let tags: HashSet<&str> = HashSet::from([
        "p",
        "br",
        "hr",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "strong",
        "b",
        "em",
        "i",
        "u",
        "s",
        "del",
        "sup",
        "sub",
        "ul",
        "ol",
        "li",
        "blockquote",
        "pre",
        "code",
        "a",
        "span",
        "mark",
        "div",
        "table",
        "thead",
        "tbody",
        "tfoot",
        "tr",
        "th",
        "td",
        "colgroup",
        "col",
        "img",
    ]);

    let mut tag_attributes: HashMap<&str, HashSet<&str>> = HashMap::new();
    tag_attributes.insert("a", HashSet::from(["href", "title", "target"]));
    tag_attributes.insert(
        "img",
        HashSet::from(["src", "alt", "width", "height", "style"]),
    );
    tag_attributes.insert(
        "td",
        HashSet::from(["colspan", "rowspan", "style", "colwidth"]),
    );
    tag_attributes.insert(
        "th",
        HashSet::from(["colspan", "rowspan", "style", "colwidth"]),
    );
    tag_attributes.insert("table", HashSet::from(["class", "style"]));
    tag_attributes.insert("hr", HashSet::from(["class"]));

    let generic_attributes = HashSet::from(["style"]);

    let style_properties = HashSet::from([
        "text-align",
        "font-size",
        "font-family",
        "color",
        "background-color",
        "width",
        "max-width",
        "height",
        "margin-top",
        "margin-bottom",
        "margin-left",
        "padding-left",
        "line-height",
        "text-indent",
        "vertical-align",
        "border",
        "border-collapse",
    ]);

    let mut builder = Builder::default();
    builder
        .tags(tags)
        .tag_attributes(tag_attributes)
        .generic_attributes(generic_attributes)
        .filter_style_properties(style_properties)
        .url_schemes(HashSet::from(["http", "https", "mailto", "data"]))
        .attribute_filter(|element, attribute, value| {
            let trimmed = value.trim();
            if attribute == "href" {
                let lower = trimmed.to_ascii_lowercase();
                if lower.starts_with("data:") || lower.starts_with("javascript:") {
                    return None;
                }
            }
            if element == "img" && attribute == "src" {
                let lower = trimmed.to_ascii_lowercase();
                if lower.starts_with("data:") {
                    let ok = ALLOWED_RASTER_DATA_PREFIXES
                        .iter()
                        .any(|p| lower.starts_with(p));
                    if !ok {
                        return None;
                    }
                }
            }
            if attribute == "class" {
                let allowed_classes: Vec<&str> = trimmed
                    .split_whitespace()
                    .filter(|c| {
                        matches!(
                            *c,
                            "doc-table-borderless" | "doc-table-grid" | "doc-page-break"
                        )
                    })
                    .collect();
                if allowed_classes.is_empty() {
                    return None;
                }
                return Some(Cow::Owned(allowed_classes.join(" ")));
            }
            Some(Cow::Borrowed(value))
        });
    builder
}

/// Sanitizes rich-text HTML using Ammonia (Servo html5ever + cssparser) to prevent XSS
/// while preserving Google Docs-grade formatting: tables, merged cells, safe raster images,
/// font sizes/families/colors, text alignment, superscript/subscript, headings, and lists.
pub fn sanitize_html(input: &str) -> String {
    let cleaned = build_sanitizer().clean(input).to_string();
    if cleaned.trim().is_empty() {
        "<p></p>".to_string()
    } else {
        cleaned
    }
}

/// Sanitizes optional HTML (such as document header/footer), returning an empty string
/// when no visible text or image content remains.
pub fn sanitize_optional_html(input: &str) -> String {
    let cleaned = build_sanitizer().clean(input).to_string();
    if cleaned.contains("<img") || !html_to_plain_text(&cleaned).trim().is_empty() {
        cleaned
    } else {
        String::new()
    }
}

/// Escapes plain text for safe insertion into HTML text nodes.
pub fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

pub(crate) fn resolve_general_ref(e: &quick_xml::events::BytesRef<'_>) -> String {
    if let Ok(Some(ch)) = e.resolve_char_ref() {
        return ch.to_string();
    }
    match e.as_ref() {
        "amp" => "&".into(),
        "lt" => "<".into(),
        "gt" => ">".into(),
        "quot" => "\"".into(),
        "apos" => "'".into(),
        "nbsp" => "\u{00A0}".into(),
        other => format!("&{other};"),
    }
}

/// Extracts readable plain text from sanitized HTML for search, excerpts, and stats.
pub fn html_to_plain_text(html: &str) -> String {
    let mut reader = Reader::from_str(html);
    reader.config_mut().check_end_names = false;

    let mut out = String::new();
    let mut needs_space = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                let name = e.name();
                let tag = name.as_ref().as_bytes();
                if matches!(
                    tag,
                    b"p" | b"h1"
                        | b"h2"
                        | b"h3"
                        | b"h4"
                        | b"h5"
                        | b"h6"
                        | b"li"
                        | b"tr"
                        | b"blockquote"
                        | b"pre"
                        | b"br"
                        | b"hr"
                        | b"div"
                ) && !out.is_empty()
                    && !out.ends_with('\n')
                {
                    out.push('\n');
                    needs_space = false;
                } else if matches!(tag, b"td" | b"th") && !out.is_empty() && !out.ends_with('\n') {
                    out.push(' ');
                    needs_space = false;
                }
            }
            Ok(Event::Text(e)) => {
                let text = e.xml10_content();
                if !text.is_empty() {
                    if needs_space && !out.ends_with([' ', '\n']) && !text.starts_with([' ', '\n'])
                    {
                        out.push(' ');
                    }
                    out.push_str(&text);
                    needs_space = false;
                }
            }
            Ok(Event::GeneralRef(e)) => {
                let text = resolve_general_ref(&e);
                if !text.is_empty() {
                    if needs_space && !out.ends_with([' ', '\n']) && !text.starts_with([' ', '\n'])
                    {
                        out.push(' ');
                    }
                    out.push_str(&text);
                    needs_space = false;
                }
            }
            Ok(Event::End(e)) => {
                let name = e.name();
                let tag = name.as_ref().as_bytes();
                if matches!(
                    tag,
                    b"p" | b"h1"
                        | b"h2"
                        | b"h3"
                        | b"h4"
                        | b"h5"
                        | b"h6"
                        | b"li"
                        | b"tr"
                        | b"blockquote"
                        | b"pre"
                        | b"div"
                ) && !out.ends_with('\n')
                {
                    out.push('\n');
                    needs_space = false;
                } else if matches!(tag, b"td" | b"th") {
                    needs_space = true;
                } else {
                    needs_space = false;
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => {
                return strip_tags_fallback(html);
            }
            _ => {}
        }
    }

    out.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn strip_tags_fallback(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => {
                in_tag = true;
                if !out.ends_with(' ') {
                    out.push(' ');
                }
            }
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Computes word count, character count, and estimated reading time in minutes.
pub fn compute_stats(html: &str) -> DocumentStats {
    let plain = html_to_plain_text(html);
    let word_count = plain.split_whitespace().count();
    let char_count = plain.chars().filter(|c| *c != '\n' && *c != '\r').count();
    let reading_time_min = if word_count == 0 {
        0
    } else {
        word_count.div_ceil(200)
    };
    DocumentStats {
        word_count,
        char_count,
        reading_time_min,
    }
}

/// Builds a short single-line excerpt for document cards.
pub fn make_excerpt(html: &str, max_chars: usize) -> String {
    let plain = html_to_plain_text(html);
    let collapsed = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= max_chars {
        collapsed
    } else {
        let truncated: String = collapsed.chars().take(max_chars).collect();
        format!("{}...", truncated.trim_end())
    }
}

/// Converts sanitized rich-text HTML into clean Markdown (including GFM tables) for export.
pub fn html_to_markdown(html: &str) -> String {
    let mut reader = Reader::from_str(html);
    reader.config_mut().check_end_names = false;

    let mut out = String::new();
    let mut list_stack: Vec<ListKind> = Vec::new();
    let mut in_pre = false;
    let mut in_blockquote = false;
    let mut in_table = false;
    let mut table_row_idx = 0usize;
    let mut current_row_cells: Vec<String> = Vec::new();
    let mut current_cell: Option<String> = None;

    #[derive(Clone, Copy)]
    enum ListKind {
        Bullet,
        Ordered(usize),
    }

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = e.name();
                match name.as_ref().as_bytes() {
                    b"table" => {
                        ensure_blank_line(&mut out);
                        in_table = true;
                        table_row_idx = 0;
                    }
                    b"tr" if in_table => {
                        current_row_cells.clear();
                    }
                    b"td" | b"th" if in_table => {
                        current_cell = Some(String::new());
                    }
                    b"h1" if !in_table => {
                        ensure_blank_line(&mut out);
                        out.push_str("# ");
                    }
                    b"h2" if !in_table => {
                        ensure_blank_line(&mut out);
                        out.push_str("## ");
                    }
                    b"h3" if !in_table => {
                        ensure_blank_line(&mut out);
                        out.push_str("### ");
                    }
                    b"h4" if !in_table => {
                        ensure_blank_line(&mut out);
                        out.push_str("#### ");
                    }
                    b"p" if !in_table => {
                        if list_stack.is_empty() {
                            ensure_blank_line(&mut out);
                            if in_blockquote {
                                out.push_str("> ");
                            }
                        }
                    }
                    b"strong" | b"b" => push_target(&mut out, &mut current_cell, "**"),
                    b"em" | b"i" => push_target(&mut out, &mut current_cell, "*"),
                    b"u" => push_target(&mut out, &mut current_cell, "<u>"),
                    b"sup" => push_target(&mut out, &mut current_cell, "<sup>"),
                    b"sub" => push_target(&mut out, &mut current_cell, "<sub>"),
                    b"s" | b"del" => push_target(&mut out, &mut current_cell, "~~"),
                    b"code" if !in_pre => push_target(&mut out, &mut current_cell, "`"),
                    b"pre" if !in_table => {
                        ensure_blank_line(&mut out);
                        out.push_str("```\n");
                        in_pre = true;
                    }
                    b"blockquote" if !in_table => {
                        in_blockquote = true;
                    }
                    b"ul" if !in_table => {
                        if list_stack.is_empty() {
                            ensure_blank_line(&mut out);
                        }
                        list_stack.push(ListKind::Bullet);
                    }
                    b"ol" if !in_table => {
                        if list_stack.is_empty() {
                            ensure_blank_line(&mut out);
                        }
                        list_stack.push(ListKind::Ordered(1));
                    }
                    b"li" if !in_table => {
                        if !out.is_empty() && !out.ends_with('\n') {
                            out.push('\n');
                        }
                        let indent = "  ".repeat(list_stack.len().saturating_sub(1));
                        out.push_str(&indent);
                        if let Some(top) = list_stack.last_mut() {
                            match top {
                                ListKind::Bullet => out.push_str("- "),
                                ListKind::Ordered(n) => {
                                    out.push_str(&format!("{}. ", *n));
                                    *n += 1;
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let name = e.name();
                match name.as_ref().as_bytes() {
                    b"br" => {
                        if in_table {
                            push_target(&mut out, &mut current_cell, " ");
                        } else {
                            out.push_str("  \n");
                        }
                    }
                    b"hr" if !in_table => {
                        ensure_blank_line(&mut out);
                        out.push_str("---\n");
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                let text = e.xml10_content();
                push_target(&mut out, &mut current_cell, &text);
            }
            Ok(Event::GeneralRef(e)) => {
                let text = resolve_general_ref(&e);
                push_target(&mut out, &mut current_cell, &text);
            }
            Ok(Event::End(e)) => {
                let name = e.name();
                match name.as_ref().as_bytes() {
                    b"td" | b"th" if in_table => {
                        if let Some(cell) = current_cell.take() {
                            let clean = cell
                                .replace('\n', " ")
                                .replace('|', "\\|")
                                .split_whitespace()
                                .collect::<Vec<_>>()
                                .join(" ");
                            current_row_cells.push(clean);
                        }
                    }
                    b"tr" if in_table => {
                        if !current_row_cells.is_empty() {
                            out.push_str("| ");
                            out.push_str(&current_row_cells.join(" | "));
                            out.push_str(" |\n");
                            if table_row_idx == 0 {
                                let seps = vec!["---"; current_row_cells.len()];
                                out.push_str("| ");
                                out.push_str(&seps.join(" | "));
                                out.push_str(" |\n");
                            }
                            table_row_idx += 1;
                        }
                    }
                    b"table" => {
                        in_table = false;
                        out.push('\n');
                    }
                    b"h1" | b"h2" | b"h3" | b"h4" if !in_table => {
                        if !out.ends_with('\n') {
                            out.push('\n');
                        }
                    }
                    b"p" if !in_table => {
                        if !out.ends_with('\n') {
                            out.push('\n');
                        }
                    }
                    b"p" if in_table => {
                        push_target(&mut out, &mut current_cell, " ");
                    }
                    b"strong" | b"b" => push_target(&mut out, &mut current_cell, "**"),
                    b"em" | b"i" => push_target(&mut out, &mut current_cell, "*"),
                    b"u" => push_target(&mut out, &mut current_cell, "</u>"),
                    b"sup" => push_target(&mut out, &mut current_cell, "</sup>"),
                    b"sub" => push_target(&mut out, &mut current_cell, "</sub>"),
                    b"s" | b"del" => push_target(&mut out, &mut current_cell, "~~"),
                    b"code" if !in_pre => push_target(&mut out, &mut current_cell, "`"),
                    b"pre" if !in_table => {
                        if !out.ends_with('\n') {
                            out.push('\n');
                        }
                        out.push_str("```\n");
                        in_pre = false;
                    }
                    b"blockquote" if !in_table => {
                        in_blockquote = false;
                    }
                    b"ul" | b"ol" if !in_table => {
                        list_stack.pop();
                        if list_stack.is_empty() && !out.ends_with('\n') {
                            out.push('\n');
                        }
                    }
                    b"li" if !in_table => {
                        if !out.ends_with('\n') {
                            out.push('\n');
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => return html_to_plain_text(html),
            _ => {}
        }
    }

    out.trim().to_string()
}

fn push_target(out: &mut String, current_cell: &mut Option<String>, text: &str) {
    if let Some(cell) = current_cell.as_mut() {
        cell.push_str(text);
    } else {
        out.push_str(text);
    }
}

fn ensure_blank_line(out: &mut String) {
    if out.is_empty() || out.ends_with("\n\n") {
        return;
    }
    if out.ends_with('\n') {
        out.push('\n');
    } else {
        out.push_str("\n\n");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_strips_xss_but_keeps_rich_formatting_tables_and_safe_images() {
        let dirty = concat!(
            r#"<h1 style="text-align: center; position: fixed;">Title</h1>"#,
            r#"<p><strong style="color: #1a73e8; background-image: url(evil.png);">Bold</strong> "#,
            r#"<em>Italic</em> <u>Under</u> <sup>2</sup> <sub>e</sub>"#,
            r#"<script>alert(1)</script><img src="data:image/svg+xml;base64,PHN2Zz4=" onerror="alert(2)">"#,
            r#"<img src="data:image/png;base64,iVBORw0KGgo=" width="120"></p>"#,
            r#"<table><tbody><tr><td colspan="2">Merged</td></tr></tbody></table>"#
        );
        let clean = sanitize_html(dirty);
        assert!(clean.contains("text-align:center") || clean.contains("text-align: center"));
        assert!(!clean.contains("position:fixed") && !clean.contains("position: fixed"));
        assert!(!clean.contains("background-image"));
        assert!(clean.contains("<strong>Bold</strong>") || clean.contains("color:#1a73e8") || clean.contains("color: #1a73e8"));
        assert!(clean.contains("<sup>2</sup>"));
        assert!(clean.contains("<sub>e</sub>"));
        assert!(clean.contains("data:image/png;base64,iVBORw0KGgo="));
        assert!(!clean.contains("image/svg+xml"));
        assert!(!clean.contains("script"));
        assert!(!clean.contains("onerror"));
        assert!(clean.contains(r#"colspan="2""#));
    }

    #[test]
    fn sanitize_empty_returns_empty_paragraph() {
        assert_eq!(sanitize_html("   <script>bad()</script>  "), "<p></p>");
        assert_eq!(sanitize_optional_html("   <p></p>  "), "");
    }

    #[test]
    fn compute_stats_counts_words_and_reading_time() {
        let html = "<h1>Hello World</h1><p>This is <strong>Ajaia</strong> Docs in Rust.</p>";
        let stats = compute_stats(html);
        assert_eq!(stats.word_count, 8);
        assert_eq!(stats.reading_time_min, 1);
        assert!(stats.char_count > 30);
    }

    #[test]
    fn html_to_markdown_preserves_structure_and_tables() {
        let html = "<h1>Launch Plan</h1><p>We ship <strong>fast</strong> and <em>safe</em>.</p><ul><li>Rust backend</li><li>Tiptap UI</li></ul><table><tbody><tr><th>Model</th><th>Score</th></tr><tr><td>Gompertz</td><td>0.95</td></tr></tbody></table>";
        let md = html_to_markdown(html);
        assert!(md.contains("# Launch Plan"));
        assert!(md.contains("We ship **fast** and *safe*."));
        assert!(md.contains("- Rust backend"));
        assert!(md.contains("| Model | Score |"));
        assert!(md.contains("| Gompertz | 0.95 |"));
    }
}

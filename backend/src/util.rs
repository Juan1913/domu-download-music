use std::sync::LazyLock;

use regex::Regex;

static SCRIPT_STYLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<(script|style|noscript)\b.*?</(script|style|noscript)>").unwrap());
static BLOCK_TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<br\s*/?>|</(p|div|li|h[1-6]|tr|td|blockquote)>").unwrap());
static ANY_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<[^>]*>").unwrap());
static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t\u{a0}]+").unwrap());
static NEWLINES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*\n\s*").unwrap());

/// Converts HTML into plain text, keeping line breaks where block elements end.
pub fn html_to_text(html: &str) -> String {
    let s = SCRIPT_STYLE.replace_all(html, " ");
    let s = BLOCK_TAG.replace_all(&s, "\n");
    let s = ANY_TAG.replace_all(&s, " ");
    let s = html_escape::decode_html_entities(&s);
    let s = SPACES.replace_all(&s, " ");
    NEWLINES.replace_all(&s, "\n").trim().to_string()
}

/// Slices `s` to `[start, end)` after snapping both ends to char boundaries.
pub fn slice_chars(s: &str, start: usize, end: usize) -> &str {
    let mut a = start.min(s.len());
    while !s.is_char_boundary(a) {
        a -= 1;
    }
    let mut b = end.min(s.len());
    while !s.is_char_boundary(b) {
        b += 1;
    }
    if a >= b { "" } else { &s[a..b] }
}

pub fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max).collect();
    out.push('…');
    out
}

/// Makes a string safe to use as a single path component.
pub fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').trim().to_string();
    if cleaned.is_empty() { "descarga".to_string() } else { truncate(&cleaned, 180).replace('…', "") }
}

/// Lowercases and strips diacritics so "Pólvora" matches "polvora".
pub fn normalize(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' | 'æ' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' | 'ø' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

pub fn tokens(q: &str) -> Vec<String> {
    normalize(q).split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()).map(str::to_string).collect()
}

/// True when every token of the query appears in the text.
pub fn matches_all(text_normalized: &str, toks: &[String]) -> bool {
    !toks.is_empty() && toks.iter().all(|t| text_normalized.contains(t.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_html() {
        let t = html_to_text("<p>Hola&nbsp;<b>mundo</b></p><script>x()</script><div>FLAC</div>");
        assert_eq!(t, "Hola mundo\nFLAC");
    }

    #[test]
    fn slice_tolerates_inverted_range() {
        assert_eq!(slice_chars("abcdef", 4, 2), "");
        assert_eq!(slice_chars("añb", 2, 3), "ñ");
    }

    #[test]
    fn sanitizes() {
        assert_eq!(sanitize_filename("AC/DC: Live?"), "AC_DC_ Live_");
        assert_eq!(sanitize_filename(".."), "descarga");
    }

    #[test]
    fn matching_ignores_accents() {
        let toks = tokens("Pólvora Ramones");
        assert!(matches_all(&normalize("los RAMONES y la polvora"), &toks));
    }
}

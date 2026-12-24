//! A health report as one self-contained HTML page, to read, keep or print to PDF. Whoever builds it chooses the
//! words; everything is escaped here, so a name read from the Mac can never become markup.
//!
//! It is meant to be handed to someone else, so it carries no serial numbers, paths, addresses or account names: only
//! add what would be fine to send.

use serde::{Deserialize, Serialize};

/// Far more than a report needs; a request beyond it is refused.
const MAX_SECTIONS: usize = 30;
const MAX_ROWS: usize = 200;
const MAX_TEXT: usize = 600;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Section {
    pub title: String,
    /// What it is and what it reads.
    #[serde(default)]
    pub rows: Vec<(String, String)>,
    #[serde(default)]
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Report {
    /// The language of the words, such as `en` or `pt-BR`.
    pub lang: String,
    pub title: String,
    pub subtitle: String,
    pub sections: Vec<Section>,
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().take(MAX_TEXT) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

const STYLE: &str = "\
body{font:14px/1.5 -apple-system,'Helvetica Neue',sans-serif;color:#12161f;max-width:720px;margin:32px auto;padding:0 20px}\
h1{font-size:24px;margin:0}h2{font-size:12px;letter-spacing:.06em;text-transform:uppercase;color:#636b80;margin:26px 0 6px}\
p{margin:4px 0}.sub{color:#475068}table{width:100%;border-collapse:collapse}\
td{padding:5px 0;border-top:1px solid #e3e6ee;vertical-align:top}td+td{text-align:right;padding-left:16px}\
section{break-inside:avoid}@media print{body{margin:0;max-width:none}}";

impl Report {
    /// The page, or why it cannot be made.
    pub fn to_html(&self) -> Result<String, String> {
        if self.sections.len() > MAX_SECTIONS || self.sections.iter().any(|s| s.rows.len() + s.notes.len() > MAX_ROWS) {
            return Err("The report is too large.".into());
        }
        let lang: String = self.lang.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(10).collect();
        // Nothing in the page may load or run anything.
        let mut html = format!(
            "<!doctype html>\n<html lang=\"{lang}\">\n<head>\n<meta charset=\"utf-8\">\n\
             <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">\n\
             <title>{title}</title>\n<style>{STYLE}</style>\n</head>\n<body>\n<h1>{title}</h1>\n<p class=\"sub\">{subtitle}</p>\n",
            title = escape(&self.title),
            subtitle = escape(&self.subtitle),
        );
        for section in &self.sections {
            html.push_str(&format!("<section>\n<h2>{}</h2>\n", escape(&section.title)));
            if !section.rows.is_empty() {
                html.push_str("<table>\n");
                for (name, value) in &section.rows {
                    html.push_str(&format!("<tr><td>{}</td><td>{}</td></tr>\n", escape(name), escape(value)));
                }
                html.push_str("</table>\n");
            }
            for note in &section.notes {
                html.push_str(&format!("<p>{}</p>\n", escape(note)));
            }
            html.push_str("</section>\n");
        }
        html.push_str("</body>\n</html>\n");
        Ok(html)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_from_the_mac_never_becomes_markup() {
        let nasty = "<script>alert('x')</script> & \"friends\"";
        let report = Report {
            lang: "en\"><script>".into(),
            title: nasty.into(),
            subtitle: nasty.into(),
            sections: vec![Section {
                title: nasty.into(),
                rows: vec![(nasty.into(), nasty.into())],
                notes: vec![nasty.into()],
            }],
        };
        let html = report.to_html().unwrap();
        assert!(!html.contains("<script"), "{html}");
        assert!(html.contains("&lt;script&gt;alert(&#39;x&#39;)&lt;/script&gt; &amp; &quot;friends&quot;"));
        assert!(html.contains("default-src 'none'"));
        assert!(html.contains("lang=\"enscript\""));
    }

    #[test]
    fn refuses_one_far_too_large() {
        let report = Report { sections: vec![Section::default(); MAX_SECTIONS + 1], ..Default::default() };
        assert!(report.to_html().is_err());
    }
}

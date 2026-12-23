//! The libvips option-string convention: `name.jpg[Q=90,strip]` on filenames and suffixes, and
//! `"shrink=2"` strings for buffer loaders. Value parsing follows what the reference CLI was
//! measured to accept (integers must start with digits; booleans other than true/yes/on/1 are
//! false; numbers that do not parse are 0).
use super::Failed;
use crate::errbuf;

/// One `key=value` (or bare `key`) item, key canonicalised (`_` → `-`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Item {
    pub key: String,
    pub value: Option<String>,
}

/// Splits `path[options]` into the path and the option text. Only a trailing `[...]` counts;
/// anything else is part of the path.
pub(crate) fn split_name(name: &str) -> (&str, &str) {
    if let (true, Some(open)) = (name.ends_with(']'), name.rfind('[')) {
        (&name[..open], &name[open + 1..name.len() - 1])
    } else {
        (name, "")
    }
}

/// Parses `a=1,b,c=x` (optionally wrapped in brackets) into items.
pub(crate) fn parse(text: &str) -> Vec<Item> {
    let text = text.trim();
    let text = text
        .strip_prefix('[')
        .and_then(|t| t.strip_suffix(']'))
        .unwrap_or(text);
    text.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| match s.split_once('=') {
            Some((k, v)) => Item {
                key: canon(k),
                value: Some(v.trim().to_string()),
            },
            None => Item {
                key: canon(s),
                value: None,
            },
        })
        .collect()
}

fn canon(key: &str) -> String {
    key.trim().replace('_', "-")
}

/// Reports `<domain>: no property named `<key>'`.
pub(crate) fn unknown(domain: &str, item: &Item) -> Failed {
    errbuf::push(domain, &format!("no property named `{}'", item.key));
    Failed
}

/// Typed readers for one item's value, failing with the reference's texts.
pub(crate) struct Value<'a> {
    pub domain: &'a str,
    pub item: &'a Item,
}

impl Value<'_> {
    fn text(&self) -> &str {
        self.item.value.as_deref().unwrap_or("")
    }

    /// An integer: a leading sign and digits; trailing text is ignored, as measured.
    pub fn int(&self) -> Result<i32, Failed> {
        let t = self.text();
        let end = t
            .char_indices()
            .find(|&(i, c)| !(c.is_ascii_digit() || (i == 0 && (c == '-' || c == '+'))))
            .map_or(t.len(), |(i, _)| i);
        t[..end].parse().map_err(|_| {
            errbuf::push(self.domain, &format!("'{t}' is not an integer"));
            Failed
        })
    }

    /// A boolean: a bare key, `true`, `yes`, `on` or `1` (any case) is true; anything else false.
    pub fn bool(&self) -> bool {
        match &self.item.value {
            None => true,
            Some(v) => matches!(v.to_ascii_lowercase().as_str(), "true" | "yes" | "on" | "1"),
        }
    }

    /// A number; text that does not parse reads as 0, as measured.
    pub fn double(&self) -> f64 {
        self.text().parse().unwrap_or(0.0)
    }

    /// Space-separated numbers.
    pub fn doubles(&self) -> Vec<f64> {
        self.text()
            .split_whitespace()
            .map(|s| s.parse().unwrap_or(0.0))
            .collect()
    }

    /// The text itself.
    pub fn string(&self) -> String {
        self.text().to_string()
    }

    /// One of `names` (index into it), else the reference's enum message.
    pub fn choice(&self, type_name: &str, names: &[&str]) -> Result<usize, Failed> {
        let t = self.text();
        names
            .iter()
            .position(|n| n.eq_ignore_ascii_case(t))
            .ok_or_else(|| {
                let msg = format!(
                    "enum '{type_name}' has no member '{t}', should be one of: {}",
                    names.join(", ")
                );
                errbuf::push(self.domain, &msg);
                Failed
            })
    }

    /// One flag of `names` (index into it), else the reference's flags message.
    pub fn flag(&self, type_name: &str, names: &[&str]) -> Result<usize, Failed> {
        let t = self.text();
        names
            .iter()
            .position(|n| n.eq_ignore_ascii_case(t))
            .ok_or_else(|| {
                errbuf::push(
                    self.domain,
                    &format!("flags '{type_name}' has no member '{t}'"),
                );
                Failed
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_split_only_on_a_trailing_bracket() {
        assert_eq!(split_name("a.jpg[Q=90]"), ("a.jpg", "Q=90"));
        assert_eq!(split_name("a.jpg"), ("a.jpg", ""));
        assert_eq!(split_name("b.jpg[shrink=2"), ("b.jpg[shrink=2", ""));
        assert_eq!(split_name("b.jpg[shrink=2]x"), ("b.jpg[shrink=2]x", ""));
    }

    #[test]
    fn items_parse_with_spaces_bare_keys_and_trailing_commas() {
        let items = parse("[ Q = 90 ,strip,fail_on=none,]");
        let keys: Vec<_> = items.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(keys, ["Q", "strip", "fail-on"]);
        assert_eq!(items[0].value.as_deref(), Some("90"));
        assert_eq!(items[1].value, None);
    }

    #[test]
    fn integers_need_leading_digits() {
        let item = Item {
            key: "Q".into(),
            value: Some("1.5".into()),
        };
        assert_eq!(
            Value {
                domain: "d",
                item: &item
            }
            .int()
            .ok(),
            Some(1)
        );
        let item = Item {
            key: "Q".into(),
            value: Some("abc".into()),
        };
        assert!(Value {
            domain: "d",
            item: &item
        }
        .int()
        .is_err());
    }
}

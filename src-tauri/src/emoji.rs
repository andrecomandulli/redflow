//! Emoji shortcodes for templates: typing `:thumbs_up:` puts in 👍. The names come from the
//! emojilib list (MIT licence, the npm package `emojilib`), each emoji's first, official
//! name, with spaces and dashes as underscores. The page shows the same list.

use std::collections::HashMap;
use std::sync::OnceLock;

const LIST: &str = include_str!("../../node_modules/emojilib/dist/emoji-en-US.json");
/// Longer than any emoji name.
const LONGEST: usize = 60;

/// A name as it's typed: lower case, with underscores for spaces and dashes.
pub fn shortcode(name: &str) -> String {
    name.trim().to_lowercase().replace([' ', '-'], "_")
}

fn table() -> &'static HashMap<String, String> {
    static TABLE: OnceLock<HashMap<String, String>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let list: serde_json::Map<String, serde_json::Value> = serde_json::from_str(LIST).unwrap_or_default();
        let mut table = HashMap::new();
        for (emoji, names) in list {
            if let Some(name) = names.get(0).and_then(|n| n.as_str()) {
                // The first emoji with a name keeps it.
                table.entry(shortcode(name)).or_insert(emoji);
            }
        }
        table
    })
}

/// The emoji for a name, if there is one.
pub fn lookup(name: &str) -> Option<&'static str> {
    table().get(name).map(String::as_str)
}

/// When what was typed ends with a shortcode (`left` name `right`), the whole shortcode as
/// typed and its emoji.
pub fn find(typed: &str, left: &str, right: &str, lookup: impl Fn(&str) -> Option<&'static str>) -> Option<(String, &'static str)> {
    if left.is_empty() || right.is_empty() {
        return None;
    }
    let before = typed.strip_suffix(right)?;
    let start = before.rfind(left)?;
    let name = &before[start + left.len()..];
    if name.is_empty()
        || name.chars().count() > LONGEST
        || !name.chars().all(|c| c.is_alphanumeric() || c == '_')
    {
        return None;
    }
    let emoji = lookup(&name.to_lowercase())?;
    Some((format!("{left}{name}{right}"), emoji))
}

/// Swaps every shortcode in a template's text for its emoji, so `Thanks :thumbs_up:` goes
/// in as `Thanks 👍` (a real emoji character, which chat apps like Zoom show as one).
/// Anything that isn't a known name stays as written.
pub fn replace_all(text: &str, left: &str, right: &str, lookup: impl Fn(&str) -> Option<&'static str>) -> String {
    if left.is_empty() || right.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(left) {
        out.push_str(&rest[..start]);
        let after = &rest[start + left.len()..];
        let swapped = after.find(right).and_then(|end| {
            let name = &after[..end];
            let fits = !name.is_empty()
                && name.chars().count() <= LONGEST
                && name.chars().all(|c| c.is_alphanumeric() || c == '_');
            fits.then(|| lookup(&name.to_lowercase())).flatten().map(|emoji| (emoji, end))
        });
        match swapped {
            Some((emoji, end)) => {
                out.push_str(emoji);
                rest = &after[end + right.len()..];
            }
            None => {
                // Not a shortcode here; its closing symbol may start the next one.
                out.push_str(left);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake(name: &str) -> Option<&'static str> {
        match name {
            "thumbs_up" => Some("👍"),
            "smile" => Some("😄"),
            _ => None,
        }
    }

    #[test]
    fn finds_a_shortcode_at_the_end() {
        assert_eq!(find("great :thumbs_up:", ":", ":", fake), Some((":thumbs_up:".into(), "👍")));
        assert_eq!(find("ok:smile:", ":", ":", fake), Some((":smile:".into(), "😄")));
        assert_eq!(find("ok :Smile:", ":", ":", fake), Some((":Smile:".into(), "😄")));
    }

    #[test]
    fn ignores_what_is_not_a_known_shortcode() {
        assert_eq!(find("at 10:30:", ":", ":", fake), None);
        assert_eq!(find(":thumbs up:", ":", ":", fake), None);
        assert_eq!(find("::", ":", ":", fake), None);
        assert_eq!(find(":thumbs_up", ":", ":", fake), None);
        assert_eq!(find(":nothing:", ":", ":", fake), None);
    }

    #[test]
    fn other_delimiters_work() {
        assert_eq!(find("x [[smile]]", "[[", "]]", fake), Some(("[[smile]]".into(), "😄")));
        assert_eq!(find("x :smile:", "", ":", fake), None);
    }

    #[test]
    fn shortcodes_in_a_template_become_emoji() {
        let swap = |t: &str| replace_all(t, ":", ":", fake);
        assert_eq!(swap("Thanks :thumbs_up: and :Smile:!"), "Thanks 👍 and 😄!");
        assert_eq!(swap("at 10:30:smile: ok"), "at 10:30😄 ok");
        assert_eq!(swap("<p>Hi <b>:smile:</b></p>"), "<p>Hi <b>😄</b></p>");
        assert_eq!(swap("#{input:Name?} :nothing: : :"), "#{input:Name?} :nothing: : :");
        assert_eq!(swap("no shortcodes"), "no shortcodes");
        assert_eq!(replace_all("[[smile]] ok", "[[", "]]", fake), "😄 ok");
        assert_eq!(replace_all(":smile:", "", ":", fake), ":smile:");
    }

    #[test]
    fn the_real_list_loads() {
        assert_eq!(lookup("thumbs_up"), Some("👍"));
        assert_eq!(lookup("grinning_face"), Some("😀"));
        assert_eq!(lookup("bubble_tea"), Some("🧋"));
        assert!(table().len() > 1800);
    }
}

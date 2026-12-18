//! Cleaning and checking what people (and extensions, and AIs) send in.

use url::Url;

use crate::ShelfError;

/// Longest URL the shelf stores, in bytes.
pub const MAX_URL_LEN: usize = 4096;
/// Titles longer than this many characters are cut.
pub const MAX_TITLE_CHARS: usize = 500;
/// Longest folder name, in characters.
pub const MAX_FOLDER_NAME_CHARS: usize = 120;
/// Longest tag, in characters.
pub const MAX_TAG_CHARS: usize = 48;
/// Most tags one folder can carry.
pub const MAX_TAGS_PER_FOLDER: usize = 32;

/// Parses and normalises a link URL. Only `http` and `https` are accepted,
/// which also keeps `javascript:` and `data:` URLs out of rendered `href`s.
pub fn normalize_url(raw: &str) -> Result<String, ShelfError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ShelfError::Empty { field: "url" });
    }
    if trimmed.len() > MAX_URL_LEN {
        return Err(ShelfError::TooLong {
            field: "url",
            max: MAX_URL_LEN,
        });
    }
    let parsed = Url::parse(trimmed).map_err(|e| ShelfError::InvalidUrl(e.to_string()))?;
    match parsed.scheme() {
        "http" | "https" => Ok(parsed.into()),
        other => Err(ShelfError::UnsupportedScheme(other.to_owned())),
    }
}

/// Collapses whitespace and cuts the title to [`MAX_TITLE_CHARS`].
/// An empty title falls back to the URL.
pub fn clean_title(raw: &str, url: &str) -> String {
    let collapsed = collapse_whitespace(raw);
    if collapsed.is_empty() {
        return url.to_owned();
    }
    collapsed.chars().take(MAX_TITLE_CHARS).collect()
}

/// Collapses whitespace and checks the folder name is present and not too long.
pub fn clean_folder_name(raw: &str) -> Result<String, ShelfError> {
    let name = collapse_whitespace(raw);
    if name.is_empty() {
        return Err(ShelfError::Empty {
            field: "folder name",
        });
    }
    if name.chars().count() > MAX_FOLDER_NAME_CHARS {
        return Err(ShelfError::TooLong {
            field: "folder name",
            max: MAX_FOLDER_NAME_CHARS,
        });
    }
    Ok(name)
}

/// Splits a tag list typed by hand ("reading, Recipes talks" or "#videos") into
/// normalised tags: lowercased, leading `#` dropped, deduplicated, sorted.
/// Commas and whitespace both separate tags; use `-` inside a tag.
pub fn parse_tags(raw: &str) -> Result<Vec<String>, ShelfError> {
    let mut tags = raw
        .split(|c: char| c == ',' || c.is_whitespace())
        .map(|t| t.trim_start_matches('#').to_lowercase())
        .filter(|t| !t.is_empty())
        .map(|t| check_tag_len(&t).map(|()| t))
        .collect::<Result<Vec<_>, _>>()?;
    tags.sort();
    tags.dedup();
    if tags.len() > MAX_TAGS_PER_FOLDER {
        return Err(ShelfError::TooLong {
            field: "tag list",
            max: MAX_TAGS_PER_FOLDER,
        });
    }
    Ok(tags)
}

/// Most links one move may carry.
pub const MAX_LINKS_PER_MOVE: usize = 500;

/// Checks a client-made or stored id: 1 to 64 characters of `A-Z a-z 0-9 - _`.
pub fn check_id(raw: &str, field: &'static str) -> Result<String, ShelfError> {
    let ok = (1..=64).contains(&raw.len())
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    ok.then(|| raw.to_owned())
        .ok_or(ShelfError::BadId { field })
}

/// Link ids from a form's checkboxes, in the order sent, without repeats.
pub fn parse_link_ids(raw: &[String]) -> Result<Vec<String>, ShelfError> {
    if raw.len() > MAX_LINKS_PER_MOVE {
        return Err(ShelfError::TooLong {
            field: "links",
            max: MAX_LINKS_PER_MOVE,
        });
    }
    let mut ids: Vec<String> = Vec::with_capacity(raw.len());
    for id in raw {
        let id = check_id(id, "link")?;
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    if ids.is_empty() {
        return Err(ShelfError::Empty { field: "links" });
    }
    Ok(ids)
}

/// The host part of a URL for display, without a leading `www.`.
/// Falls back to the whole string if it does not parse.
pub fn display_domain(url: &str) -> String {
    Url::parse(url)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|h| h.trim_start_matches("www.").to_owned())
        })
        .unwrap_or_else(|| url.to_owned())
}

fn check_tag_len(tag: &str) -> Result<(), ShelfError> {
    if tag.chars().count() > MAX_TAG_CHARS {
        return Err(ShelfError::TooLong {
            field: "tag",
            max: MAX_TAG_CHARS,
        });
    }
    Ok(())
}

fn collapse_whitespace(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_ids_are_checked_and_deduplicated() {
        let raw = |ids: &[&str]| ids.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            parse_link_ids(&raw(&["01AB", "01CD", "01AB"])).unwrap(),
            ["01AB", "01CD"]
        );
        assert!(parse_link_ids(&raw(&[])).is_err());
        assert!(parse_link_ids(&raw(&["ok", "not ok"])).is_err());
        assert!(parse_link_ids(&raw(&["x"; 501])).is_err());
    }

    #[test]
    fn accepts_http_and_https() {
        assert_eq!(
            normalize_url("  https://Example.com/a b ").as_deref(),
            Ok("https://example.com/a%20b")
        );
        assert_eq!(
            normalize_url("http://example.com").as_deref(),
            Ok("http://example.com/")
        );
    }

    #[test]
    fn refuses_other_schemes() {
        for raw in [
            "javascript:alert(1)",
            "data:text/html,hi",
            "file:///etc/passwd",
            "chrome://settings",
        ] {
            assert!(
                matches!(normalize_url(raw), Err(ShelfError::UnsupportedScheme(_))),
                "{raw} should be refused"
            );
        }
    }

    #[test]
    fn refuses_empty_garbage_and_huge() {
        assert_eq!(
            normalize_url("   "),
            Err(ShelfError::Empty { field: "url" })
        );
        assert!(matches!(
            normalize_url("not a url"),
            Err(ShelfError::InvalidUrl(_))
        ));
        let huge = format!("https://example.com/{}", "a".repeat(MAX_URL_LEN));
        assert!(matches!(
            normalize_url(&huge),
            Err(ShelfError::TooLong { .. })
        ));
    }

    #[test]
    fn cleans_titles() {
        assert_eq!(clean_title("  A \n  title\t", "u"), "A title");
        assert_eq!(clean_title("   ", "https://x.org/"), "https://x.org/");
        let long = "é".repeat(MAX_TITLE_CHARS + 10);
        assert_eq!(clean_title(&long, "u").chars().count(), MAX_TITLE_CHARS);
    }

    #[test]
    fn parses_tags() {
        assert_eq!(
            parse_tags("Reading, #Recipes  talks,reading,,").unwrap(),
            vec!["reading", "recipes", "talks"]
        );
        assert_eq!(
            parse_tags("watch-later Café").unwrap(),
            vec!["café", "watch-later"]
        );
        assert!(parse_tags("").unwrap().is_empty());
        assert!(parse_tags(&"x".repeat(MAX_TAG_CHARS + 1)).is_err());
    }

    #[test]
    fn checks_folder_names() {
        assert_eq!(
            clean_folder_name("  watch   later ").unwrap(),
            "watch later"
        );
        assert!(clean_folder_name(" \t").is_err());
        assert!(clean_folder_name(&"n".repeat(MAX_FOLDER_NAME_CHARS + 1)).is_err());
    }

    #[test]
    fn shows_domains() {
        assert_eq!(
            display_domain("https://www.example.org/papers"),
            "example.org"
        );
        assert_eq!(display_domain("nonsense"), "nonsense");
    }
}

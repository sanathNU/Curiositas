//! Grouping links the way they were stashed: one group per stash, newest
//! stash first, and inside a group the links in the order they were stashed.
//!
//! The extension gives every link of one stash the same `stashed_at` and
//! `stashed_from`, so that pair names the stash: its *stash key*. Links added
//! by hand on the shelf (`stashed_from` = [`FROM_WEB`]) are keyed by day
//! instead, so a few pasted links don't each become a group of one. Stash
//! tags hang off the key, so moving some of a stash's links into a folder
//! keeps the tags on both parts.
//!
//! A link moved into another stash stores that stash's key in `stash_key`
//! and keeps its own `stashed_at`; [`link_stash_key`] gives the key a link
//! groups under either way. A group's time and device come from its key, so
//! a session doesn't jump when a newer link joins it.

use std::collections::HashMap;

use crate::model::{Link, StashTag};
use crate::time::is_iso_millis;

/// The `stashed_from` of links added by hand on the shelf's own pages.
pub const FROM_WEB: &str = "web";
/// Longest stash key accepted back from a form: a timestamp, `|`, and a
/// device label of at most 40 characters (up to 4 bytes each).
pub const MAX_STASH_KEY_BYTES: usize = 200;

/// Links that were stashed together.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkGroup {
    /// See [`stash_key`].
    pub key: String,
    /// A short, pronounceable name for the stash, derived from the key.
    pub id: String,
    /// When the stash was made: the time in its key. For links added by hand
    /// (keyed by day), the newest `stashed_at` among them.
    pub stashed_at: String,
    /// The device in its key.
    pub stashed_from: Option<String>,
    /// Sorted. Filled in by [`attach_tags`].
    pub tags: Vec<String>,
    /// In shelf order.
    pub links: Vec<Link>,
}

/// The key naming the stash a link belongs to: `2026-11-25T21:58:00.000Z|chrome`,
/// or `2026-12-16|web` for links added by hand that day.
pub fn stash_key(stashed_at: &str, stashed_from: Option<&str>) -> String {
    let time = match stashed_from {
        Some(FROM_WEB) => stashed_at.get(..10).unwrap_or(stashed_at),
        _ => stashed_at,
    };
    format!("{time}|{}", stashed_from.unwrap_or_default())
}

/// The key of the stash a link is in: the one it was moved into, or else
/// the one it arrived with.
pub fn link_stash_key(link: &Link) -> String {
    link.stash_key
        .clone()
        .unwrap_or_else(|| stash_key(&link.stashed_at, link.stashed_from.as_deref()))
}

/// A key's time (a full timestamp, or a day for links added by hand) and its
/// device, if any. Splits at the first `|`; a device label may contain one.
fn split_key(key: &str) -> (&str, Option<&str>) {
    match key.split_once('|') {
        Some((time, device)) => (time, Some(device).filter(|d| !d.is_empty())),
        None => (key, None),
    }
}

/// A stash key sent back by a form, if it has a key's shape.
pub fn parse_stash_key(raw: &str) -> Option<&str> {
    let ok = (1..=MAX_STASH_KEY_BYTES).contains(&raw.len())
        && raw.contains('|')
        && !raw.chars().any(char::is_control);
    ok.then_some(raw)
}

/// A six-letter, pronounceable name for a stash (`mokari`), the same every
/// time for the same key. Three consonant-vowel syllables from a 64-bit
/// FNV-1a hash of the key: 512,000 names, plenty for telling cards apart.
pub fn short_id(key: &str) -> String {
    const CONSONANTS: &[u8; 16] = b"bdfghjklmnprstvz";
    const VOWELS: &[u8; 5] = b"aeiou";
    // FNV-1a, 64-bit: http://www.isthe.com/chongo/tech/comp/fnv/
    let mut hash = key.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    let mut id = String::with_capacity(6);
    for _ in 0..3 {
        id.push(char::from(CONSONANTS[(hash % 16) as usize]));
        hash /= 16;
        id.push(char::from(VOWELS[(hash % 5) as usize]));
        hash /= 5;
    }
    id
}

/// Groups links by stash. Takes the links in any order.
pub fn group_links(links: Vec<Link>) -> Vec<LinkGroup> {
    let mut groups: Vec<LinkGroup> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for link in links {
        let key = link_stash_key(&link);
        let i = *index.entry(key).or_insert_with_key(|key| {
            let (time, device) = split_key(key);
            groups.push(LinkGroup {
                id: short_id(key),
                key: key.clone(),
                stashed_at: if is_iso_millis(time) {
                    time.to_owned()
                } else {
                    link.stashed_at.clone()
                },
                stashed_from: device.map(str::to_owned),
                tags: Vec::new(),
                links: Vec::new(),
            });
            groups.len() - 1
        });
        let group = &mut groups[i];
        // Day groups (links added by hand) show their newest link's time.
        if !is_iso_millis(split_key(&group.key).0) && link.stashed_at > group.stashed_at {
            group.stashed_at.clone_from(&link.stashed_at);
        }
        group.links.push(link);
    }
    for group in &mut groups {
        group
            .links
            .sort_by(|a, b| a.position.total_cmp(&b.position));
    }
    groups.sort_by(|a, b| b.stashed_at.cmp(&a.stashed_at));
    groups
}

/// The stash keys of `groups`, for loading their tags.
pub fn keys(groups: &[LinkGroup]) -> Vec<&str> {
    groups.iter().map(|g| g.key.as_str()).collect()
}

/// Puts each tag on the group with its stash key.
pub fn attach_tags(groups: &mut [LinkGroup], tags: Vec<StashTag>) {
    let index: HashMap<&str, usize> = groups
        .iter()
        .enumerate()
        .map(|(i, g)| (g.key.as_str(), i))
        .collect();
    let mut found: Vec<(usize, String)> = tags
        .into_iter()
        .filter_map(|t| index.get(t.stash_key.as_str()).map(|&i| (i, t.tag)))
        .collect();
    found.sort();
    for (i, tag) in found {
        groups[i].tags.push(tag);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(id: &str, position: f64, stashed_at: &str, from: Option<&str>) -> Link {
        Link {
            id: id.to_owned(),
            folder_id: None,
            url: format!("https://example.org/{id}"),
            title: id.to_owned(),
            position,
            stashed_at: stashed_at.to_owned(),
            stashed_from: from.map(str::to_owned),
            stash_key: None,
            archived_at: None,
            last_visited_at: None,
            version: 1,
        }
    }

    fn ids(group: &LinkGroup) -> Vec<&str> {
        group.links.iter().map(|l| l.id.as_str()).collect()
    }

    const MORNING: &str = "2026-12-16T09:00:00.000Z";
    const NOON: &str = "2026-12-16T12:00:00.000Z";
    const EVENING: &str = "2026-12-16T18:00:00.000Z";

    #[test]
    fn one_group_per_stash_newest_first() {
        let groups = group_links(vec![
            link("c", 3.0, NOON, Some("chrome")),
            link("b", 2.0, MORNING, Some("chrome")),
            link("d", 4.0, NOON, Some("chrome")),
            link("a", 1.0, MORNING, Some("chrome")),
        ]);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].stashed_at, NOON);
        assert_eq!(groups[0].key, format!("{NOON}|chrome"));
        assert_eq!(ids(&groups[0]), ["c", "d"]);
        assert_eq!(ids(&groups[1]), ["a", "b"], "shelf order inside a group");
    }

    #[test]
    fn same_time_from_two_devices_is_two_stashes() {
        let groups = group_links(vec![
            link("a", 1.0, NOON, Some("chrome")),
            link("b", 2.0, NOON, Some("phone")),
        ]);
        assert_eq!(groups.len(), 2);
    }

    #[test]
    fn links_added_by_hand_group_by_day() {
        let groups = group_links(vec![
            link("a", 1.0, MORNING, Some(FROM_WEB)),
            link("s", 2.0, NOON, Some("chrome")),
            link("b", 3.0, EVENING, Some(FROM_WEB)),
            link("old", 0.5, "2026-12-15T23:00:00.000Z", Some(FROM_WEB)),
        ]);
        assert_eq!(groups.len(), 3);
        assert_eq!(ids(&groups[0]), ["a", "b"]);
        assert_eq!(groups[0].key, "2026-12-16|web");
        assert_eq!(
            groups[0].stashed_at, EVENING,
            "a day's group sorts by its newest link"
        );
        assert_eq!(ids(&groups[1]), ["s"]);
        assert_eq!(ids(&groups[2]), ["old"]);
    }

    #[test]
    fn a_moved_link_joins_its_new_stash_without_moving_it() {
        let target = format!("{MORNING}|chrome");
        let mut moved = link("m", 9.0, EVENING, Some("phone"));
        moved.stash_key = Some(target.clone());
        let groups = group_links(vec![
            link("a", 1.0, MORNING, Some("chrome")),
            moved,
            link("e", 5.0, EVENING, Some("phone")),
        ]);
        assert_eq!(groups.len(), 2);
        assert_eq!(ids(&groups[1]), ["a", "m"], "appended by position");
        assert_eq!(groups[1].key, target);
        assert_eq!(
            groups[1].stashed_at, MORNING,
            "the stash keeps its own time"
        );
        assert_eq!(groups[1].stashed_from.as_deref(), Some("chrome"));
        assert_eq!(
            groups[1].links[1].stashed_at, EVENING,
            "the link keeps its date"
        );
        assert_eq!(ids(&groups[0]), ["e"]);
    }

    #[test]
    fn device_labels_may_contain_the_separator() {
        let key = stash_key(NOON, Some("laptop|work"));
        assert_eq!(split_key(&key), (NOON, Some("laptop|work")));
        assert_eq!(split_key("2026-12-16|"), ("2026-12-16", None));
    }

    #[test]
    fn no_links_no_groups() {
        assert!(group_links(Vec::new()).is_empty());
    }

    #[test]
    fn short_ids_are_stable_pronounceable_and_spread() {
        let key = format!("{NOON}|chrome");
        let id = short_id(&key);
        assert_eq!(id, short_id(&key));
        assert_eq!(id.len(), 6);
        let consonant = |c: u8| b"bdfghjklmnprstvz".contains(&c);
        let vowel = |c: u8| b"aeiou".contains(&c);
        assert!(id.bytes().step_by(2).all(consonant), "{id}");
        assert!(id.bytes().skip(1).step_by(2).all(vowel), "{id}");
        let distinct: std::collections::HashSet<String> = (0..200)
            .map(|ms| short_id(&format!("2026-12-16T12:00:00.{ms:03}Z|chrome")))
            .collect();
        assert!(distinct.len() > 190, "only {} distinct", distinct.len());
    }

    #[test]
    fn tags_land_on_their_stash() {
        let mut groups = group_links(vec![
            link("a", 1.0, MORNING, Some("chrome")),
            link("b", 2.0, NOON, Some("chrome")),
        ]);
        let tag = |key: &str, tag: &str| StashTag {
            stash_key: key.to_owned(),
            tag: tag.to_owned(),
        };
        let morning = format!("{MORNING}|chrome");
        attach_tags(
            &mut groups,
            vec![
                tag(&morning, "zeta"),
                tag(&morning, "alpha"),
                tag("2020-01-01T00:00:00.000Z|gone", "x"),
            ],
        );
        assert!(groups[0].tags.is_empty());
        assert_eq!(groups[1].tags, ["alpha", "zeta"]);
    }

    #[test]
    fn stash_keys_from_forms_are_shape_checked() {
        assert!(parse_stash_key("2026-12-16|web").is_some());
        assert!(parse_stash_key("no-separator").is_none());
        assert!(parse_stash_key("").is_none());
        assert!(parse_stash_key("a|b\n").is_none());
        assert!(parse_stash_key(&"x|".repeat(200)).is_none());
    }
}

//! How the shelf's links split between the Inbox and the top-level folders
//! (each counting the folders inside it), for the pie chart at the bottom of
//! every page.
//!
//! Colour follows the folder, not its size: slices run Inbox first, then
//! folders in the order they were made (ULIDs sort by creation time), and
//! take colour slots in that order. At most [`MAX_NAMED_SLICES`] are named;
//! past that the smallest fold into one grey "Other", which then always sits
//! between slot 6 and slot 1 (a pair checked to stay distinguishable, like
//! every pair of neighbouring slots).

use crate::tree::FolderTree;

/// Most slices shown by name; the rest fold into "Other".
pub const MAX_NAMED_SLICES: usize = 6;

/// What a slice stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SliceOf {
    Inbox,
    /// A top-level folder, by id.
    Folder(String),
    /// This many smaller folders, folded together.
    Other(usize),
}

/// One slice of the pie.
#[derive(Debug, Clone, PartialEq)]
pub struct Slice {
    pub of: SliceOf,
    pub label: String,
    pub links: i64,
    /// Colour slot, 1 to [`MAX_NAMED_SLICES`]; `None` for "Other".
    pub slot: Option<usize>,
    /// Where the slice starts and ends, as fractions of the whole (0 to 1).
    pub start: f64,
    pub end: f64,
}

/// The slices, in drawing order. Empty folders (and an empty Inbox) get
/// none; no links at all gives no slices.
pub fn shares(inbox: i64, tree: &FolderTree<'_>) -> Vec<Slice> {
    let mut parts: Vec<(SliceOf, String, i64)> = Vec::new();
    if inbox > 0 {
        parts.push((SliceOf::Inbox, "Inbox".to_owned(), inbox));
    }
    let mut tops: Vec<_> = tree
        .children_of(None)
        .into_iter()
        .filter(|n| n.total > 0)
        .collect();
    tops.sort_by(|a, b| a.folder.id.cmp(&b.folder.id));
    parts.extend(tops.iter().map(|n| {
        (
            SliceOf::Folder(n.folder.id.clone()),
            n.folder.name.clone(),
            n.total,
        )
    }));

    let other = fold_smallest(&mut parts);
    let whole: i64 = parts.iter().map(|p| p.2).sum::<i64>() + other.map_or(0, |o| o.1);
    if whole <= 0 {
        return Vec::new();
    }

    let mut slices = Vec::with_capacity(parts.len() + 1);
    let mut at = 0.0;
    let mut push = |of, label, links: i64, slot| {
        let end = at + links as f64 / whole as f64;
        slices.push(Slice {
            of,
            label,
            links,
            slot,
            start: at,
            end,
        });
        at = end;
    };
    for (slot, (of, label, links)) in parts.into_iter().enumerate() {
        push(of, label, links, Some(slot + 1));
    }
    if let Some((folded, links)) = other {
        let label = format!("Other ({folded} folders)");
        push(SliceOf::Other(folded), label, links, None);
    }
    slices
}

/// Keeps the [`MAX_NAMED_SLICES`] biggest parts, in their original order, and
/// returns how many were folded away and their links.
fn fold_smallest(parts: &mut Vec<(SliceOf, String, i64)>) -> Option<(usize, i64)> {
    if parts.len() <= MAX_NAMED_SLICES {
        return None;
    }
    let mut by_size: Vec<usize> = (0..parts.len()).collect();
    // Biggest first; ties keep the earlier part.
    by_size.sort_by(|&a, &b| parts[b].2.cmp(&parts[a].2).then(a.cmp(&b)));
    let mut keep = vec![false; parts.len()];
    for &i in by_size.iter().take(MAX_NAMED_SLICES) {
        keep[i] = true;
    }
    let mut folded = (0, 0);
    let mut i = 0;
    parts.retain(|part| {
        let kept = keep[i];
        i += 1;
        if !kept {
            folded.0 += 1;
            folded.1 += part.2;
        }
        kept
    });
    Some(folded)
}

/// An SVG path for the slice from `start` to `end` (fractions of a turn,
/// clockwise from twelve o'clock) of a circle at (`cx`, `cy`) with radius `r`.
/// A slice that is the whole circle is drawn as a circle.
pub fn slice_path(start: f64, end: f64, cx: f64, cy: f64, r: f64) -> String {
    let point = |turn: f64| {
        let angle = turn * std::f64::consts::TAU;
        (cx + r * angle.sin(), cy - r * angle.cos())
    };
    if end - start >= 0.999_999 {
        let (top, bottom) = (cy - r, cy + r);
        return format!(
            "M{cx:.2},{top:.2} A{r:.2},{r:.2} 0 1 1 {cx:.2},{bottom:.2} \
             A{r:.2},{r:.2} 0 1 1 {cx:.2},{top:.2} Z"
        );
    }
    let (x1, y1) = point(start);
    let (x2, y2) = point(end);
    let large = u8::from(end - start > 0.5);
    format!("M{cx:.2},{cy:.2} L{x1:.2},{y1:.2} A{r:.2},{r:.2} 0 {large} 1 {x2:.2},{y2:.2} Z")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::FolderSummary;

    fn folder(id: &str, name: &str, parent: Option<&str>, links: i64) -> FolderSummary {
        FolderSummary {
            id: id.to_owned(),
            name: name.to_owned(),
            parent_id: parent.map(str::to_owned),
            note: None,
            tags: Vec::new(),
            link_count: links,
            last_stashed_at: None,
            archived_at: None,
            version: 1,
        }
    }

    fn labels(slices: &[Slice]) -> Vec<(&str, i64, Option<usize>)> {
        slices
            .iter()
            .map(|s| (s.label.as_str(), s.links, s.slot))
            .collect()
    }

    #[test]
    fn inbox_first_then_folders_by_age_with_nested_counts() {
        let folders = vec![
            folder("02", "Recipes", None, 2),
            folder("01", "Reading", None, 1),
            folder("03", "Papers", Some("01"), 4),
            folder("04", "Empty", None, 0),
        ];
        let tree = FolderTree::new(&folders);
        let slices = shares(3, &tree);
        assert_eq!(
            labels(&slices),
            [
                ("Inbox", 3, Some(1)),
                ("Reading", 5, Some(2)),
                ("Recipes", 2, Some(3))
            ]
        );
        assert_eq!(slices[0].start, 0.0);
        assert!(
            (slices[2].end - 1.0).abs() < 1e-9,
            "the slices close the circle"
        );
        assert!((slices[1].start - 0.3).abs() < 1e-9);
    }

    #[test]
    fn past_six_the_smallest_fold_into_other() {
        let folders: Vec<FolderSummary> = (1..=8)
            .map(|i| folder(&format!("{i:02}"), &format!("F{i}"), None, i))
            .collect();
        let tree = FolderTree::new(&folders);
        let slices = shares(0, &tree);
        assert_eq!(slices.len(), MAX_NAMED_SLICES + 1);
        // F1 and F2 are smallest; the rest keep their order and slots.
        assert_eq!(slices[0].label, "F3");
        assert_eq!(slices[0].slot, Some(1));
        let last = slices.last().unwrap();
        assert_eq!(last.of, SliceOf::Other(2));
        assert_eq!(last.links, 1 + 2);
        assert_eq!(last.slot, None);
        assert_eq!(
            slices[MAX_NAMED_SLICES - 1].slot,
            Some(6),
            "Other sits after slot 6"
        );
    }

    #[test]
    fn nothing_to_share_gives_no_slices() {
        let folders = vec![folder("01", "Empty", None, 0)];
        assert!(shares(0, &FolderTree::new(&folders)).is_empty());
    }

    #[test]
    fn slice_paths() {
        assert_eq!(
            slice_path(0.0, 0.25, 100.0, 100.0, 90.0),
            "M100.00,100.00 L100.00,10.00 A90.00,90.00 0 0 1 190.00,100.00 Z"
        );
        assert!(
            slice_path(0.0, 0.75, 100.0, 100.0, 90.0).contains(" 0 1 1 "),
            "large arc"
        );
        assert!(slice_path(0.0, 1.0, 100.0, 100.0, 90.0).starts_with("M100.00,10.00 A"));
    }
}

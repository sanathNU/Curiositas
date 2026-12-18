//! Folders as a tree: a folder can sit inside another, like bookmark folders.
//!
//! Built from the flat folder list the database returns. Siblings sort by
//! name. A folder whose parent isn't in the list (archived, say) shows at the
//! top level, and so does any folder caught in a loop, so bad data can
//! neither hide a folder nor hang the page.

use std::collections::{HashMap, HashSet};

use crate::model::FolderSummary;

/// Between names in a folder's path, as menus show it: `Reading › Papers`.
pub const PATH_SEPARATOR: &str = " › ";

/// One folder, placed in the tree.
#[derive(Debug, Clone, PartialEq)]
pub struct FolderNode<'a> {
    pub folder: &'a FolderSummary,
    /// The node index of the folder it sits in; `None` at the top level.
    pub parent: Option<usize>,
    /// 0 at the top level.
    pub depth: usize,
    /// Active links here and in every folder inside it.
    pub total: i64,
    /// Folders directly inside this one.
    pub children: usize,
    /// Names from the top level down to this folder.
    pub path: String,
}

/// Every folder in tree order: depth first, siblings by name.
#[derive(Debug, Clone)]
pub struct FolderTree<'a> {
    nodes: Vec<FolderNode<'a>>,
    index: HashMap<&'a str, usize>,
}

impl<'a> FolderTree<'a> {
    /// Places `folders` in a tree.
    pub fn new(folders: &'a [FolderSummary]) -> Self {
        let known: HashSet<&str> = folders.iter().map(|f| f.id.as_str()).collect();
        let mut by_parent: HashMap<Option<&str>, Vec<&FolderSummary>> = HashMap::new();
        for folder in folders {
            let parent = folder
                .parent_id
                .as_deref()
                .filter(|p| known.contains(p) && *p != folder.id);
            by_parent.entry(parent).or_default().push(folder);
        }
        for siblings in by_parent.values_mut() {
            siblings.sort_by(|a, b| {
                (a.name.to_lowercase(), &a.id).cmp(&(b.name.to_lowercase(), &b.id))
            });
        }

        let mut tree = FolderTree {
            nodes: Vec::with_capacity(folders.len()),
            index: HashMap::with_capacity(folders.len()),
        };
        let roots = by_parent.get(&None).cloned().unwrap_or_default();
        for root in roots {
            tree.place(root, None, &by_parent);
        }
        // Anything not reached hangs off a loop; show it at the top level.
        for folder in folders {
            if !tree.index.contains_key(folder.id.as_str()) {
                tree.place(folder, None, &by_parent);
            }
        }
        tree.add_up_totals();
        tree
    }

    /// Adds `folder` and, depth first, everything inside it.
    fn place(
        &mut self,
        folder: &'a FolderSummary,
        parent: Option<usize>,
        by_parent: &HashMap<Option<&'a str>, Vec<&'a FolderSummary>>,
    ) {
        if self.index.contains_key(folder.id.as_str()) {
            return;
        }
        let (depth, path) = match parent.map(|p| &self.nodes[p]) {
            Some(up) => (
                up.depth + 1,
                format!("{}{PATH_SEPARATOR}{}", up.path, folder.name),
            ),
            None => (0, folder.name.clone()),
        };
        let at = self.nodes.len();
        self.nodes.push(FolderNode {
            folder,
            parent,
            depth,
            total: folder.link_count,
            children: 0,
            path,
        });
        self.index.insert(folder.id.as_str(), at);
        if let Some(p) = parent {
            self.nodes[p].children += 1;
        }
        let inside = by_parent
            .get(&Some(folder.id.as_str()))
            .cloned()
            .unwrap_or_default();
        for child in inside {
            self.place(child, Some(at), by_parent);
        }
    }

    /// Children come after their parent, so one backwards pass sums them up.
    fn add_up_totals(&mut self) {
        for i in (0..self.nodes.len()).rev() {
            if let Some(p) = self.nodes[i].parent {
                self.nodes[p].total += self.nodes[i].total;
            }
        }
    }

    /// Every folder, in tree order.
    pub fn nodes(&self) -> &[FolderNode<'a>] {
        &self.nodes
    }

    /// One folder by id.
    pub fn get(&self, id: &str) -> Option<&FolderNode<'a>> {
        self.index.get(id).map(|&i| &self.nodes[i])
    }

    /// The folders directly inside `parent` (`None`: the top level), by name.
    pub fn children_of(&self, parent: Option<&str>) -> Vec<&FolderNode<'a>> {
        let parent = parent.and_then(|id| self.index.get(id).copied());
        self.nodes.iter().filter(|n| n.parent == parent).collect()
    }

    /// The folders around `id`, from the top level down, not counting `id`.
    pub fn ancestors(&self, id: &str) -> Vec<&FolderNode<'a>> {
        let mut chain = Vec::new();
        let mut at = self.index.get(id).and_then(|&i| self.nodes[i].parent);
        while let Some(i) = at {
            chain.push(&self.nodes[i]);
            at = self.nodes[i].parent;
        }
        chain.reverse();
        chain
    }

    /// True if `id` is `ancestor` or sits anywhere inside it. Moving
    /// `ancestor` into such a folder would make a loop.
    pub fn contains(&self, ancestor: &str, id: &str) -> bool {
        let mut at = self.index.get(id).copied();
        while let Some(i) = at {
            if self.nodes[i].folder.id == ancestor {
                return true;
            }
            at = self.nodes[i].parent;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn shelf() -> Vec<FolderSummary> {
        vec![
            folder("rec", "recipes", None, 2),
            folder("map", "Maps", Some("pap"), 5),
            folder("rea", "Reading", None, 1),
            folder("pap", "Papers", Some("rea"), 3),
            folder("tlk", "Talks", Some("rea"), 0),
        ]
    }

    fn order<'a>(tree: &'a FolderTree<'_>) -> Vec<(&'a str, usize)> {
        tree.nodes()
            .iter()
            .map(|n| (n.folder.id.as_str(), n.depth))
            .collect()
    }

    #[test]
    fn depth_first_with_siblings_by_name() {
        let folders = shelf();
        let tree = FolderTree::new(&folders);
        assert_eq!(
            order(&tree),
            [("rea", 0), ("pap", 1), ("map", 2), ("tlk", 1), ("rec", 0)]
        );
        assert_eq!(tree.get("map").unwrap().path, "Reading › Papers › Maps");
    }

    #[test]
    fn totals_include_everything_inside() {
        let folders = shelf();
        let tree = FolderTree::new(&folders);
        assert_eq!(tree.get("rea").unwrap().total, 1 + 3 + 5);
        assert_eq!(tree.get("pap").unwrap().total, 3 + 5);
        assert_eq!(tree.get("rec").unwrap().total, 2);
        assert_eq!(tree.get("rea").unwrap().children, 2);
    }

    #[test]
    fn walks_up_and_down() {
        let folders = shelf();
        let tree = FolderTree::new(&folders);
        let names = |nodes: Vec<&FolderNode<'_>>| {
            nodes
                .iter()
                .map(|n| n.folder.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(tree.ancestors("map")), ["Reading", "Papers"]);
        assert!(tree.ancestors("rea").is_empty());
        assert_eq!(names(tree.children_of(None)), ["Reading", "recipes"]);
        assert_eq!(names(tree.children_of(Some("rea"))), ["Papers", "Talks"]);
        assert!(tree.contains("rea", "map"));
        assert!(tree.contains("rea", "rea"));
        assert!(!tree.contains("pap", "tlk"));
    }

    #[test]
    fn orphans_and_loops_show_at_the_top_level() {
        let folders = vec![
            folder("a", "A", Some("archived-parent"), 1),
            folder("x", "X", Some("y"), 1),
            folder("y", "Y", Some("x"), 1),
            folder("self", "Self", Some("self"), 1),
        ];
        let tree = FolderTree::new(&folders);
        assert_eq!(tree.nodes().len(), 4, "nobody goes missing");
        assert_eq!(tree.get("a").unwrap().depth, 0);
        assert_eq!(tree.get("self").unwrap().depth, 0);
        let x = tree.get("x").unwrap();
        let y = tree.get("y").unwrap();
        assert_eq!(x.depth.min(y.depth), 0, "the loop is cut somewhere");
    }
}

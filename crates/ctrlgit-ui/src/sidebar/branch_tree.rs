//! Branch names shown as a tree of folders, one per `/`, as GitKraken shows them: `fix/ui/a` is
//! branch `a` in folder `ui` in folder `fix`, and every branch starting with `fix/` is in the
//! same `fix` folder.

/// A folder or a branch of the sidebar's tree.
pub enum Node<'a, T> {
    Folder {
        name: &'a str,
        /// The folder's path from the tree's root, `fix/ui`: what keeps it open or closed.
        path: String,
        children: Vec<Node<'a, T>>,
    },
    Branch {
        /// The last part of the branch's name, the one shown.
        label: &'a str,
        item: &'a T,
    },
}

impl<'a, T> Node<'a, T> {
    /// Every branch in this node, at any depth.
    pub fn branches(&self) -> Vec<&'a T> {
        let mut found = Vec::new();
        self.collect(&mut found);
        found
    }

    /// How many branches this node holds, at any depth.
    pub fn branch_count(&self) -> usize {
        match self {
            Node::Folder { children, .. } => children.iter().map(Node::branch_count).sum(),
            Node::Branch { .. } => 1,
        }
    }

    fn collect(&self, found: &mut Vec<&'a T>) {
        match self {
            Node::Folder { children, .. } => children.iter().for_each(|child| child.collect(found)),
            Node::Branch { item, .. } => found.push(item),
        }
    }
}

/// The tree of `items`, each named by `name`. Folders and branches keep the order of the
/// items: a folder stands where its first branch is, so names sorted by git stay sorted.
pub fn build<'a, T>(
    items: impl IntoIterator<Item = &'a T>,
    name: impl Fn(&'a T) -> &'a str,
) -> Vec<Node<'a, T>> {
    let mut roots = Vec::new();
    for item in items {
        let full = name(item);
        // An empty part (`a//b`, a trailing `/`) makes no folder of its own.
        let mut parts: Vec<&str> = full.split('/').filter(|part| !part.is_empty()).collect();
        let label = parts.pop().unwrap_or(full);
        let mut level = &mut roots;
        let mut path = String::new();
        for part in parts {
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str(part);
            let is_part =
                |node: &Node<'a, T>| matches!(node, Node::Folder { name, .. } if *name == part);
            // Git lists names sorted, so the folder is almost always the last node: looking
            // there first keeps building a folder of thousands of branches linear.
            let index = (level.last().is_some_and(is_part))
                .then(|| level.len() - 1)
                .or_else(|| level.iter().position(is_part))
                .unwrap_or_else(|| {
                    level.push(Node::Folder {
                        name: part,
                        path: path.clone(),
                        children: Vec::new(),
                    });
                    level.len() - 1
                });
            let Node::Folder { children, .. } = &mut level[index] else {
                unreachable!()
            };
            level = children;
        }
        level.push(Node::Branch { label, item });
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tree drawn as text: folders with a trailing `/`, children indented.
    fn outline(nodes: &[Node<'_, &str>], depth: usize, out: &mut Vec<String>) {
        for node in nodes {
            match node {
                Node::Folder {
                    name,
                    path,
                    children,
                } => {
                    out.push(format!(
                        "{}{name}/ ({path}, {})",
                        "  ".repeat(depth),
                        node.branches().len()
                    ));
                    outline(children, depth + 1, out);
                }
                Node::Branch { label, item } => {
                    out.push(format!("{}{label} = {item}", "  ".repeat(depth)))
                }
            }
        }
    }

    #[test]
    fn every_slash_is_a_folder_and_the_same_parts_share_it() {
        let names = [
            "feature/a",
            "feature/ui/b",
            "feature/ui/c",
            "fix/x",
            "main",
            "zeta/deep/er/y",
        ];
        let tree = build(names.iter(), |n| *n);
        let mut out = Vec::new();
        outline(&tree, 0, &mut out);
        assert_eq!(
            out,
            [
                "feature/ (feature, 3)",
                "  a = feature/a",
                "  ui/ (feature/ui, 2)",
                "    b = feature/ui/b",
                "    c = feature/ui/c",
                "fix/ (fix, 1)",
                "  x = fix/x",
                "main = main",
                "zeta/ (zeta, 1)",
                "  deep/ (zeta/deep, 1)",
                "    er/ (zeta/deep/er, 1)",
                "      y = zeta/deep/er/y",
            ]
        );
    }

    #[test]
    fn a_folder_stands_where_its_first_branch_is() {
        let names = ["b", "a/one", "c", "a/two"];
        let tree = build(names.iter(), |n| *n);
        let mut out = Vec::new();
        outline(&tree, 0, &mut out);
        assert_eq!(
            out,
            [
                "b = b",
                "a/ (a, 2)",
                "  one = a/one",
                "  two = a/two",
                "c = c"
            ]
        );
    }

    #[test]
    fn empty_parts_make_no_folder() {
        let names = ["odd//name", "/lead"];
        let tree = build(names.iter(), |n| *n);
        let mut out = Vec::new();
        outline(&tree, 0, &mut out);
        assert_eq!(out, ["odd/ (odd, 1)", "  name = odd//name", "lead = /lead"]);
    }
}

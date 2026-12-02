//! Pattern matching on normalized paths (REQ-020).
//!
//! `*` matches zero or more characters within one component and never crosses a `\`. The
//! comparison is done on the upper-cased form that [`crate::normalize`] produces, so the literal
//! pieces must be upper-cased with the same table (the resolver does it).

use spacewise_scanner::tree::{NodeId, ROOT, Tree};

use crate::normalize::{NormalizedPath, UpCase};

/// A piece of a path component: literal text or a `*`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Lit(String),
    Star,
}

#[derive(Clone, Copy)]
enum Elem {
    Ch(char),
    Star,
}

/// Does one component (`text`) match the pieces? Linear two-pointer glob, no backtracking blowup.
#[must_use]
pub fn component_matches(pieces: &[Piece], text: &str) -> bool {
    let elems: Vec<Elem> = pieces
        .iter()
        .flat_map(|p| match p {
            Piece::Lit(s) => s.chars().map(Elem::Ch).collect::<Vec<_>>(),
            Piece::Star => vec![Elem::Star],
        })
        .collect();
    let chars: Vec<char> = text.chars().collect();
    let (mut e, mut t) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while t < chars.len() {
        match elems.get(e) {
            Some(Elem::Star) => {
                star = Some((e, t));
                e += 1;
            }
            Some(Elem::Ch(c)) if *c == chars[t] => {
                e += 1;
                t += 1;
            }
            _ => match star {
                Some((se, st)) => {
                    e = se + 1;
                    t = st + 1;
                    star = Some((se, st + 1));
                }
                None => return false,
            },
        }
    }
    elems[e..].iter().all(|x| matches!(x, Elem::Star))
}

fn parts(path: &NormalizedPath) -> Vec<&str> {
    path.as_str()
        .split('\\')
        .filter(|c| !c.is_empty())
        .collect()
}

/// A resolved pattern: a fixed absolute root plus zero or more wildcard components below it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternMatcher {
    root: NormalizedPath,
    rest: Vec<Vec<Piece>>,
}

impl PatternMatcher {
    #[must_use]
    pub fn new(root: NormalizedPath, rest: Vec<Vec<Piece>>) -> Self {
        Self { root, rest }
    }

    /// The fixed part of the pattern, before the first component with a wildcard.
    #[must_use]
    pub fn root(&self) -> &NormalizedPath {
        &self.root
    }

    /// Components after the root (empty when the pattern has no wildcard).
    #[must_use]
    pub fn rest(&self) -> &[Vec<Piece>] {
        &self.rest
    }

    /// The path is exactly what the pattern designates.
    #[must_use]
    pub fn is_match(&self, path: &NormalizedPath) -> bool {
        self.rest_matches(path, true)
    }

    /// The path is what the pattern designates or lies below it.
    #[must_use]
    pub fn is_within(&self, path: &NormalizedPath) -> bool {
        self.rest_matches(path, false)
    }

    fn rest_matches(&self, path: &NormalizedPath, exact: bool) -> bool {
        if !path.starts_with(&self.root) {
            return false;
        }
        let root_len = parts(&self.root).len();
        let below: Vec<&str> = parts(path).into_iter().skip(root_len).collect();
        if below.len() < self.rest.len() || (exact && below.len() != self.rest.len()) {
            return false;
        }
        self.rest
            .iter()
            .zip(&below)
            .all(|(pieces, comp)| component_matches(pieces, comp))
    }
}

/// Nodes of `tree` that the pattern designates exactly (REQ-020). Names are compared in the
/// upper-cased form of `upcase`; the walk only enters the directories that can lead to a match.
/// The result is in tree order and has no duplicates.
#[must_use]
pub fn find_matches(tree: &Tree, matcher: &PatternMatcher, upcase: &dyn UpCase) -> Vec<NodeId> {
    let mut comps: Vec<Vec<Piece>> = parts(matcher.root())
        .into_iter()
        .map(|c| vec![Piece::Lit(c.to_owned())])
        .collect();
    comps.extend(matcher.rest().iter().cloned());

    // The root of the tree may be a whole path (a folder, not a drive): it consumes several components.
    let root_name = tree.name_lossy(ROOT);
    let root_parts: Vec<String> = root_name
        .split('\\')
        .filter(|c| !c.is_empty())
        .map(|c| upcase.upper(c))
        .collect();
    if root_parts.len() > comps.len()
        || !root_parts
            .iter()
            .zip(&comps)
            .all(|(name, pieces)| component_matches(pieces, name))
    {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut stack = vec![(ROOT, root_parts.len())];
    while let Some((node, depth)) = stack.pop() {
        if depth == comps.len() {
            out.push(node);
            continue;
        }
        if !tree.is_dir(node) {
            continue;
        }
        for child in tree.children(node) {
            let name = upcase.upper(&tree.name_lossy(child));
            if component_matches(&comps[depth], &name) {
                stack.push((child, depth + 1));
            }
        }
    }
    out.sort_unstable();
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::normalize::normalize_basic;

    fn lit(s: &str) -> Piece {
        Piece::Lit(s.to_owned())
    }

    #[test]
    fn star_matches_zero_or_more_within_a_component() {
        let p = [lit("THUMBCACHE_"), Piece::Star, lit(".DB")];
        assert!(component_matches(&p, "THUMBCACHE_256.DB"));
        assert!(component_matches(&p, "THUMBCACHE_.DB"));
        assert!(!component_matches(&p, "THUMBCACHE_256.DBX"));
        assert!(component_matches(&[Piece::Star], ""));
        assert!(!component_matches(
            &[Piece::Star, lit("A"), Piece::Star, lit("B")],
            "BA"
        ));
    }

    #[test]
    fn star_never_crosses_a_separator() {
        let m = PatternMatcher::new(
            normalize_basic(r"C:\Users\usuario\Projects").unwrap(),
            vec![vec![Piece::Star], vec![lit("DIST")]],
        );
        let ok = normalize_basic(r"C:\Users\usuario\Projects\a\dist").unwrap();
        let deep = normalize_basic(r"C:\Users\usuario\Projects\a\b\dist").unwrap();
        let shallow = normalize_basic(r"C:\Users\usuario\Projects\dist").unwrap();
        assert!(m.is_match(&ok));
        assert!(!m.is_match(&deep));
        assert!(!m.is_match(&shallow));
        let below = normalize_basic(r"C:\Users\usuario\Projects\a\dist\x").unwrap();
        assert!(!m.is_match(&below) && m.is_within(&below));
    }
}

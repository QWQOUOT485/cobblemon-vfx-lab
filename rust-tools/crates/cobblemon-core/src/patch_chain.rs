use crate::schema::PatchInfo;
use std::collections::{HashMap, HashSet, VecDeque};

/// Finds the shortest patch chain from `from_tag` to `to_tag` using BFS (case-insensitive tags).
pub fn find_patch_chain<'a>(
    patches: &'a [PatchInfo],
    from_tag: &str,
    to_tag: &str,
) -> Option<Vec<&'a PatchInfo>> {
    if from_tag.is_empty() || to_tag.is_empty() {
        return None;
    }
    if from_tag.eq_ignore_ascii_case(to_tag) {
        return Some(Vec::new());
    }

    let mut by_from: HashMap<String, Vec<&PatchInfo>> = HashMap::new();
    for p in patches {
        if !p.from_tag.is_empty() && !p.to_tag.is_empty() {
            by_from
                .entry(p.from_tag.to_lowercase())
                .or_default()
                .push(p);
        }
    }

    let target = to_tag.to_lowercase();
    let mut visited: HashSet<String> = HashSet::new();
    let start_key = from_tag.to_lowercase();
    visited.insert(start_key.clone());

    let starts = by_from.get(&start_key)?;
    let mut queue: VecDeque<Vec<&PatchInfo>> = VecDeque::new();
    for s in starts {
        queue.push_back(vec![*s]);
    }

    while let Some(path) = queue.pop_front() {
        let cur = path.last().unwrap().to_tag.to_lowercase();
        if cur == target {
            return Some(path);
        }
        if !visited.insert(cur.clone()) {
            continue;
        }
        if let Some(nexts) = by_from.get(&cur) {
            for n in nexts {
                let mut next_path = path.clone();
                next_path.push(*n);
                queue.push_back(next_path);
            }
        }
    }
    None
}

/// Finds a patch chain from `from_tag` to `to_tag`, automatically falling back to `base_tag`
/// if `from_tag` was squashed/removed. Returns `(chain, used_base_fallback)`.
pub fn find_patch_chain_with_fallback<'a>(
    patches: &'a [PatchInfo],
    from_tag: &str,
    base_tag: &str,
    to_tag: &str,
) -> Option<(Vec<&'a PatchInfo>, bool)> {
    if let Some(chain) = find_patch_chain(patches, from_tag, to_tag) {
        if !chain.is_empty() {
            return Some((chain, false));
        }
    }
    if !base_tag.is_empty() && !from_tag.eq_ignore_ascii_case(base_tag) {
        if let Some(chain) = find_patch_chain(patches, base_tag, to_tag) {
            if !chain.is_empty() {
                return Some((chain, true));
            }
        }
    }
    None
}

/// Returns true if any hop in `chain` has a downloadable client patch or file deletions.
/// Pure server-only hops (`size == 0` and empty `delete_files`) can be silently skipped by players.
pub fn chain_has_client_changes(chain: &[&PatchInfo]) -> bool {
    chain.iter().any(|p| p.size > 0 || !p.delete_files.is_empty())
}

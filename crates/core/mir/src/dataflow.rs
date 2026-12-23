use crate::{BlockId, Body};
use std::collections::BTreeSet;

/// Each block's state on entry, `None` for one never reached: `start` at the first block,
/// then what `transfer` makes of each block, merged into its successors by `join` until
/// nothing changes. A block is gone through after those that lead to it, but for loops, so few are
/// gone through again. `join` merges what flows in and says whether that changed anything.
pub fn forward<S: Clone>(
    body: &Body,
    start: S,
    mut transfer: impl FnMut(BlockId, &mut S),
    mut join: impl FnMut(&mut S, &S) -> bool,
) -> Vec<Option<S>> {
    let mut entry: Vec<Option<S>> = vec![None; body.blocks.len()];
    entry[0] = Some(start);
    let order = order(body);
    let mut place = vec![0; body.blocks.len()];
    for (i, block) in order.iter().enumerate() {
        place[block.index()] = i;
    }
    let mut queue = BTreeSet::from([0]);
    while let Some(first) = queue.pop_first() {
        let block = order[first];
        let mut state = entry[block.index()].clone().expect("queued blocks have a state");
        transfer(block, &mut state);
        for next in body.blocks[block].terminator.kind.successors() {
            let changed = match &mut entry[next.index()] {
                Some(existing) => join(existing, &state),
                slot @ None => {
                    *slot = Some(state.clone());
                    true
                }
            };
            if changed {
                queue.insert(place[next.index()]);
            }
        }
    }
    entry
}

/// The blocks reached from the first, each before those it leads to, but for the ones that lead
/// back to it.
fn order(body: &Body) -> Vec<BlockId> {
    let mut seen = vec![false; body.blocks.len()];
    let mut done = Vec::new();
    seen[0] = true;
    // Each block on the way with what it leads to that's still to be followed.
    let successors = |block: BlockId| body.blocks[block].terminator.kind.successors();
    let mut way = vec![(BlockId::new(0), successors(BlockId::new(0)))];
    while let Some((block, left)) = way.last_mut() {
        match left.pop() {
            Some(next) if !seen[next.index()] => {
                seen[next.index()] = true;
                way.push((next, successors(next)));
            }
            Some(_) => {}
            None => {
                done.push(*block);
                way.pop();
            }
        }
    }
    done.reverse();
    done
}

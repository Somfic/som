use som_base::{Arena, Id, IdPrefix};

#[test]
fn removing_an_item_keeps_the_other_ids() {
    let mut arena = Arena::new();
    let a = arena.alloc("a");
    let b = arena.alloc("b");
    let c = arena.alloc("c");
    assert_eq!(arena.remove(b), Some("b"));
    assert_eq!(arena[a], "a");
    assert_eq!(arena[c], "c");
    assert_eq!(arena.get(b), None);
    assert_eq!(arena.len(), 2);
}

#[test]
fn removed_ids_are_not_reused() {
    let mut arena = Arena::new();
    let a = arena.alloc(1);
    arena.remove(a);
    let b = arena.alloc(2);
    assert_ne!(a, b);
    assert_eq!(arena.get(a), None);
    assert_eq!(arena.remove(a), None, "removing twice does nothing");
    assert_eq!(arena.len(), 1);
}

#[test]
fn retain_skips_removed_items_when_iterating() {
    let mut arena = Arena::new();
    for i in 0..5 {
        arena.alloc(i);
    }
    arena.retain(|_, &n| n % 2 == 0);
    let kept: Vec<(usize, i32)> = arena.iter_with_ids().map(|(id, &n)| (id.index(), n)).collect();
    assert_eq!(kept, [(0, 0), (2, 2), (4, 4)]);
    assert_eq!(arena.len(), 3);
}

struct Block;

impl IdPrefix for Block {
    const PREFIX: &'static str = "bb";
}

#[test]
fn ids_are_written_with_their_prefix() {
    assert_eq!(Id::<Block>::new(3).to_string(), "bb3");
}

/// An earlier unit shared with a clone, as a library's is with each program built on it:
/// changing it changes the copy only.
#[test]
fn copied_mut_leaves_a_shared_unit_alone() {
    let mut base: Arena<u32> = Arena::new();
    let first = base.alloc(1);
    base.start_unit(1);
    base.alloc(2);
    // A unit after it, so the first is shared and not copied by `clone`.
    let mut program = base.clone();
    program.start_unit(2);
    *program.copied_mut(first).expect("there") = 10;
    assert_eq!(program.get(first), Some(&10));
    assert_eq!(base.get(first), Some(&1));
}

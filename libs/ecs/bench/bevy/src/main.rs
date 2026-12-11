//! The workloads of `libs/ecs/bench/main.som`, on bevy_ecs: each run a few times, the fastest told.
#![allow(dead_code)]

use bevy_ecs::prelude::*;
use std::hint::black_box;
use std::time::Instant;

/// How many times each is run: the fastest counts.
const RUNS: usize = 7;

/// How many entities each works on.
const COUNT: usize = 10000;

#[derive(Component, Clone, Copy)]
struct Transform([f32; 4]);

#[derive(Component, Clone, Copy)]
struct Position([f32; 3]);

#[derive(Component, Clone, Copy)]
struct Rotation([f32; 3]);

#[derive(Component, Clone, Copy)]
struct Velocity([f32; 3]);

#[derive(Component, Clone, Copy)]
struct A(f32);

#[derive(Component, Clone, Copy)]
struct B(f32);

#[derive(Component, Clone, Copy)]
struct Data(f32);

/// The fastest of `RUNS` runs of `f`, in nanoseconds.
fn best(mut f: impl FnMut()) -> u64 {
    (0..RUNS)
        .map(|_| {
            let start = Instant::now();
            f();
            start.elapsed().as_nanos() as u64
        })
        .min()
        .unwrap()
}

fn report(what: &str, best: u64, per: usize) {
    println!("{what}: {}.{} us, {} ns per entity", best / 1000, best % 1000 / 100, best / per as u64);
}

fn mover() -> (Transform, Position, Rotation, Velocity) {
    (
        Transform([1.0, 0.0, 0.0, 0.0]),
        Position([1.0, 0.0, 0.0]),
        Rotation([1.0, 0.0, 0.0]),
        Velocity([1.0, 0.0, 0.0]),
    )
}

/// The same as som's: one entity at a time, each component inserted on its own.
fn movers_one_by_one() -> World {
    let mut world = World::new();
    for _ in 0..COUNT {
        let (t, p, r, v) = mover();
        let mut e = world.spawn_empty();
        e.insert(t);
        e.insert(p);
        e.insert(r);
        e.insert(v);
    }
    world
}

fn movers() -> World {
    let mut world = World::new();
    world.spawn_batch((0..COUNT).map(|_| mover()));
    world
}

fn simple_insert() {
    report("simple_insert", best(|| { black_box(movers_one_by_one()); }), COUNT);
    report("simple_insert (bundle, batch)", best(|| { black_box(movers()); }), COUNT);
}

fn simple_iter() {
    let mut world = movers();
    let mut query = world.query::<(&Velocity, &mut Position)>();
    report(
        "simple_iter",
        best(|| {
            for (velocity, mut position) in query.iter_mut(&mut world) {
                for i in 0..3 { position.0[i] += velocity.0[i]; }
            }
        }),
        COUNT,
    );
}

macro_rules! fragments {
    ($world:ident, $($name:ident),*) => {
        $(
            #[derive(Component)]
            struct $name(f32);
            for _ in 0..20 { $world.spawn(($name(0.0), Data(1.0))); }
        )*
    };
}

fn fragmented_iter() {
    let mut world = World::new();
    fragments!(world, Fa, Fb, Fc, Fd, Fe, Ff, Fg, Fh, Fi, Fj, Fk, Fl, Fm, Fn, Fo, Fp, Fq, Fr, Fs, Ft, Fu, Fv, Fw, Fx, Fy, Fz);
    let mut query = world.query::<&mut Data>();
    report(
        "fragmented_iter",
        best(|| { for mut data in query.iter_mut(&mut world) { data.0 *= 2.0; } }),
        520,
    );
}

fn add_remove() {
    let mut world = World::new();
    let entities: Vec<Entity> = (0..COUNT).map(|_| world.spawn(A(0.0)).id()).collect();
    report(
        "add_remove",
        best(|| {
            for &e in &entities { world.entity_mut(e).insert(B(0.0)); }
            for &e in &entities { world.entity_mut(e).remove::<B>(); }
        }),
        COUNT,
    );
}

fn get() {
    let mut world = movers();
    let entities: Vec<Entity> = world.query::<Entity>().iter(&world).collect();
    let mut sum = 0.0f32;
    let took = best(|| {
        for &e in &entities {
            let Some(position) = world.get::<Position>(e) else { continue };
            let Some(velocity) = world.get::<Velocity>(e) else { continue };
            sum += position.0[0] + velocity.0[0];
        }
    });
    report(&format!("get ({sum})"), took, COUNT);
}

fn main() {
    println!("bevy_ecs bench, {COUNT} entities, fastest of {RUNS}");
    simple_insert();
    simple_iter();
    fragmented_iter();
    add_remove();
    get();
}

//! The workloads of `packages/ecs/bench/main.som`, on bevy_ecs: each run a few times, the fastest told.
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
    movers_and_ids().0
}

/// The movers, and their ids: not `query::<Entity>()`, which gives bevy's own entities too.
fn movers_and_ids() -> (World, Vec<Entity>) {
    let mut world = World::new();
    let ids = world.spawn_batch((0..COUNT).map(|_| mover())).collect();
    (world, ids)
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
    let (world, entities) = movers_and_ids();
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

fn query_read() {
    let mut world = movers();
    let mut query = world.query::<&Position>();
    let mut sum = 0.0f32;
    let took = best(|| { for position in query.iter(&world) { sum += position.0[0]; } });
    report(&format!("query_read ({sum})"), took, COUNT);
}

fn query_write() {
    let mut world = movers();
    let mut query = world.query::<&mut Position>();
    let took = best(|| { for mut position in query.iter_mut(&mut world) { position.0[0] += 1.0; } });
    report("query_write", took, COUNT);
}

fn query_both() {
    let mut world = movers();
    let mut query = world.query::<(&Position, &Velocity)>();
    let mut sum = 0.0f32;
    let took = best(|| {
        for (position, velocity) in query.iter(&world) { sum += position.0[0] * velocity.0[0]; }
    });
    report(&format!("query_both ({sum})"), took, COUNT);
}

/// Every other entity has a `Velocity` too: two archetypes, and the query goes through one.
fn query_half() {
    let mut world = World::new();
    for i in 0..COUNT {
        let mut e = world.spawn(Position([1.0, 0.0, 0.0]));
        if i % 2 == 0 { e.insert(Velocity([1.0, 0.0, 0.0])); }
    }
    let mut query = world.query::<(&mut Position, &Velocity)>();
    let took = best(|| {
        for (mut position, velocity) in query.iter_mut(&mut world) {
            for i in 0..3 { position.0[i] += velocity.0[i]; }
        }
    });
    report("query_half", took, COUNT);
}

/// One in a hundred positions written, then the entities whose position changed since asked for.
fn changed() {
    let (mut world, entities) = movers_and_ids();
    let mut query = world.query_filtered::<Entity, Changed<Position>>();
    let mut found = 0;
    let took = (0..RUNS)
        .map(|_| {
            world.clear_trackers();
            for i in 0..COUNT / 100 {
                if let Some(mut p) = world.get_mut::<Position>(entities[i * 100]) { p.0[0] += 1.0; }
            }
            let start = Instant::now();
            found = query.iter(&world).count();
            start.elapsed().as_nanos() as u64
        })
        .min()
        .unwrap();
    report(&format!("changed ({found})"), took, COUNT);
}

fn despawn() {
    let mut left = 0;
    let took = (0..RUNS)
        .map(|_| {
            let (mut world, entities) = movers_and_ids();
            let start = Instant::now();
            for &e in &entities { world.despawn(e); }
            let took = start.elapsed().as_nanos() as u64;
            left = world.query::<&Position>().iter(&world).count();
            took
        })
        .min()
        .unwrap();
    report(&format!("despawn ({left} left)"), took, COUNT);
}

fn main() {
    println!("bevy_ecs bench, {COUNT} entities, fastest of {RUNS}");
    simple_insert();
    simple_iter();
    fragmented_iter();
    add_remove();
    get();
    query_read();
    query_write();
    query_both();
    query_half();
    changed();
    despawn();
}

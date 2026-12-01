## v0.1.0

### `som`

```diff
+ pub enum Os { Linux, MacOs, Windows, Web }
+ pub const OS: Os
+ pub const LINUX: bool
+ pub const MACOS: bool
+ pub const WINDOWS: bool
+ pub const WEB: bool
+ pub const GPU: bool
+ pub struct Failure { pub message: string, pub at: Location, pub unreachable: bool }
+ pub struct Location { pub file: cstr, pub line: u32, pub column: u32, pub function: cstr }
+ pub fn on_fail(failure: &Failure)
+ pub fn assert_eq<T: Eq>(actual: T, expected: T)
+ pub fn assert_eq<T: Eq>(actual: T, expected: T, error_message: string)
+ pub fn assert(predicate: bool)
+ pub fn assert(predicate: bool, error_message: string)
+ pub struct Error { .. }
+ pub enum Outcome<T> { Ok(T), Failed(Error) }
+ pub struct Hasher { .. }
+ pub trait Hash
+ pub struct Random { .. }
+ pub struct Manual<T> { pub value: T }
+ pub trait From<T>
+ pub trait Default
+ pub trait One
+ pub trait Add<Other, Output>
+ pub trait Subtract<Other, Output>
+ pub trait Multiply<Other, Output>
+ pub trait Divide<Other, Output>
+ pub trait Negate<Output>
+ pub enum Ordering { Less, Equal, Greater }
+ pub trait Compare
+ pub trait Copy
+ pub trait Sized
+ pub trait Display
+ pub trait Share
+ pub fn drop<T>(value: T)
+ pub trait Drop
+ pub trait Eq
 impl Hasher {
+    pub fn new() -> Hasher
+    pub fn new(seed: u64) -> Hasher
+    pub prop finish(self: &Hasher) -> u64
+    pub fn write(self: &mut Hasher, byte: u8)
+    pub fn write(self: &mut Hasher, bytes: &[u8])
+    pub fn write(self: &mut Hasher, n: u64)
 }
 pub trait Hash {
+    pub fn hash<Self: Hash>(self: &Self, hasher: &mut Hasher)
 }
 impl f32 {
+    pub const PI: f32
+    pub const HALF_PI: f32
+    pub fn pow(self: f32, power: f32) -> f32
+    pub fn sqrt(self: f32) -> f32
+    pub fn sin(self: f32) -> f32
+    pub fn sinh(self: f32) -> f32
+    pub fn cos(self: f32) -> f32
+    pub fn cosh(self: f32) -> f32
+    pub fn tan(self: f32) -> f32
+    pub fn tanh(self: f32) -> f32
+    pub fn atan2(y: f32, x: f32) -> f32
+    pub fn exp(self: f32) -> f32
+    pub fn ln(self: f32) -> f32
+    pub fn log2(self: f32) -> f32
+    pub fn abs(self: f32) -> f32
+    pub fn floor(self: f32) -> f32
+    pub fn ceil(self: f32) -> f32
+    pub fn round(self: f32) -> f32
+    pub fn trunc(self: f32) -> f32
+    pub fn fract(self: f32) -> f32
+    pub fn min(self: f32, other: f32) -> f32
+    pub fn max(self: f32, other: f32) -> f32
+    pub fn clamp(self: f32, low: f32, high: f32) -> f32
+    pub fn mix(self: f32, to: f32, t: f32) -> f32
+    pub fn step(self: f32, edge: f32) -> f32
+    pub fn smoothstep(self: f32, low: f32, high: f32) -> f32
+    pub fn parse(text: string) -> f32?
 }
 impl f64 {
+    pub const PI: f64
+    pub const HALF_PI: f64
+    pub fn pow(self: f64, power: f64) -> f64
+    pub fn sqrt(self: f64) -> f64
+    pub fn abs(self: f64) -> f64
+    pub fn floor(self: f64) -> f64
+    pub fn ceil(self: f64) -> f64
+    pub fn round(self: f64) -> f64
+    pub fn trunc(self: f64) -> f64
+    pub fn exp(self: f64) -> f64
+    pub fn ln(self: f64) -> f64
+    pub fn log2(self: f64) -> f64
+    pub fn fract(self: f64) -> f64
+    pub fn mix(self: f64, to: f64, t: f64) -> f64
+    pub fn step(self: f64, edge: f64) -> f64
+    pub fn smoothstep(self: f64, low: f64, high: f64) -> f64
+    pub fn min(self: f64, other: f64) -> f64
+    pub fn max(self: f64, other: f64) -> f64
+    pub fn clamp(self: f64, low: f64, high: f64) -> f64
+    pub fn sin(rads: f64) -> f64
+    pub fn sinh(rads: f64) -> f64
+    pub fn cos(rads: f64) -> f64
+    pub fn cosh(rads: f64) -> f64
+    pub fn tan(rads: f64) -> f64
+    pub fn tanh(rads: f64) -> f64
+    pub fn parse(text: string) -> f64?
 }
 impl i8 {
+    pub fn min(self: i8, other: i8) -> i8
+    pub fn max(self: i8, other: i8) -> i8
+    pub fn clamp(self: i8, low: i8, high: i8) -> i8
+    pub fn pow(self: i8, power: u32) -> i8
+    pub fn gcd(self: i8, other: i8) -> i8
+    pub fn abs(self: i8) -> i8
+    pub fn signum(self: i8) -> i8
+    pub fn modulo(self: i8, other: i8) -> i8 @require other != 0, "a divisor that isn't 0"
+    pub fn div_ceil(self: i8, other: i8) -> i8 @require other != 0, "a divisor that isn't 0"
+    pub fn lcm(self: i8, other: i8) -> i8
+    pub fn parse(text: string) -> i8?
 }
 impl i16 {
+    pub fn min(self: i16, other: i16) -> i16
+    pub fn max(self: i16, other: i16) -> i16
+    pub fn clamp(self: i16, low: i16, high: i16) -> i16
+    pub fn pow(self: i16, power: u32) -> i16
+    pub fn gcd(self: i16, other: i16) -> i16
+    pub fn abs(self: i16) -> i16
+    pub fn signum(self: i16) -> i16
+    pub fn modulo(self: i16, other: i16) -> i16 @require other != 0, "a divisor that isn't 0"
+    pub fn div_ceil(self: i16, other: i16) -> i16 @require other != 0, "a divisor that isn't 0"
+    pub fn lcm(self: i16, other: i16) -> i16
+    pub fn parse(text: string) -> i16?
 }
 impl i32 {
+    pub fn min(self: i32, other: i32) -> i32
+    pub fn max(self: i32, other: i32) -> i32
+    pub fn clamp(self: i32, low: i32, high: i32) -> i32
+    pub fn pow(self: i32, power: u32) -> i32
+    pub fn gcd(self: i32, other: i32) -> i32
+    pub fn abs(self: i32) -> i32
+    pub fn signum(self: i32) -> i32
+    pub fn modulo(self: i32, other: i32) -> i32 @require other != 0, "a divisor that isn't 0"
+    pub fn div_ceil(self: i32, other: i32) -> i32 @require other != 0, "a divisor that isn't 0"
+    pub fn lcm(self: i32, other: i32) -> i32
+    pub fn parse(text: string) -> i32?
 }
 impl i64 {
+    pub fn min(self: i64, other: i64) -> i64
+    pub fn max(self: i64, other: i64) -> i64
+    pub fn clamp(self: i64, low: i64, high: i64) -> i64
+    pub fn pow(self: i64, power: u32) -> i64
+    pub fn gcd(self: i64, other: i64) -> i64
+    pub fn abs(self: i64) -> i64
+    pub fn signum(self: i64) -> i64
+    pub fn modulo(self: i64, other: i64) -> i64 @require other != 0, "a divisor that isn't 0"
+    pub fn div_ceil(self: i64, other: i64) -> i64 @require other != 0, "a divisor that isn't 0"
+    pub fn lcm(self: i64, other: i64) -> i64
+    pub fn parse(text: string) -> i64?
 }
 impl i128 {
+    pub fn min(self: i128, other: i128) -> i128
+    pub fn max(self: i128, other: i128) -> i128
+    pub fn clamp(self: i128, low: i128, high: i128) -> i128
+    pub fn pow(self: i128, power: u32) -> i128
+    pub fn gcd(self: i128, other: i128) -> i128
+    pub fn abs(self: i128) -> i128
+    pub fn signum(self: i128) -> i128
+    pub fn modulo(self: i128, other: i128) -> i128 @require other != 0, "a divisor that isn't 0"
+    pub fn div_ceil(self: i128, other: i128) -> i128 @require other != 0, "a divisor that isn't 0"
+    pub fn lcm(self: i128, other: i128) -> i128
 }
 impl isize {
+    pub fn min(self: isize, other: isize) -> isize
+    pub fn max(self: isize, other: isize) -> isize
+    pub fn clamp(self: isize, low: isize, high: isize) -> isize
+    pub fn pow(self: isize, power: u32) -> isize
+    pub fn gcd(self: isize, other: isize) -> isize
+    pub fn abs(self: isize) -> isize
+    pub fn signum(self: isize) -> isize
+    pub fn modulo(self: isize, other: isize) -> isize @require other != 0, "a divisor that isn't 0"
+    pub fn div_ceil(self: isize, other: isize) -> isize @require other != 0, "a divisor that isn't 0"
+    pub fn lcm(self: isize, other: isize) -> isize
+    pub fn parse(text: string) -> isize?
 }
 impl u8 {
+    pub fn min(self: u8, other: u8) -> u8
+    pub fn max(self: u8, other: u8) -> u8
+    pub fn clamp(self: u8, low: u8, high: u8) -> u8
+    pub fn pow(self: u8, power: u32) -> u8
+    pub fn gcd(self: u8, other: u8) -> u8
+    pub fn modulo(self: u8, other: u8) -> u8 @require other != 0, "a divisor that isn't 0"
+    pub fn div_ceil(self: u8, other: u8) -> u8 @require other != 0, "a divisor that isn't 0"
+    pub fn lcm(self: u8, other: u8) -> u8
+    pub fn parse(text: string) -> u8?
 }
 impl u16 {
+    pub fn min(self: u16, other: u16) -> u16
+    pub fn max(self: u16, other: u16) -> u16
+    pub fn clamp(self: u16, low: u16, high: u16) -> u16
+    pub fn pow(self: u16, power: u32) -> u16
+    pub fn gcd(self: u16, other: u16) -> u16
+    pub fn modulo(self: u16, other: u16) -> u16 @require other != 0, "a divisor that isn't 0"
+    pub fn div_ceil(self: u16, other: u16) -> u16 @require other != 0, "a divisor that isn't 0"
+    pub fn lcm(self: u16, other: u16) -> u16
+    pub fn parse(text: string) -> u16?
 }
 impl u32 {
+    pub fn min(self: u32, other: u32) -> u32
+    pub fn max(self: u32, other: u32) -> u32
+    pub fn clamp(self: u32, low: u32, high: u32) -> u32
+    pub fn pow(self: u32, power: u32) -> u32
+    pub fn gcd(self: u32, other: u32) -> u32
+    pub fn modulo(self: u32, other: u32) -> u32 @require other != 0, "a divisor that isn't 0"
+    pub fn div_ceil(self: u32, other: u32) -> u32 @require other != 0, "a divisor that isn't 0"
+    pub fn lcm(self: u32, other: u32) -> u32
+    pub fn parse(text: string) -> u32?
 }
 impl u64 {
+    pub fn min(self: u64, other: u64) -> u64
+    pub fn max(self: u64, other: u64) -> u64
+    pub fn clamp(self: u64, low: u64, high: u64) -> u64
+    pub fn pow(self: u64, power: u32) -> u64
+    pub fn gcd(self: u64, other: u64) -> u64
+    pub fn modulo(self: u64, other: u64) -> u64 @require other != 0, "a divisor that isn't 0"
+    pub fn div_ceil(self: u64, other: u64) -> u64 @require other != 0, "a divisor that isn't 0"
+    pub fn lcm(self: u64, other: u64) -> u64
+    pub fn parse(text: string) -> u64?
 }
 impl u128 {
+    pub fn min(self: u128, other: u128) -> u128
+    pub fn max(self: u128, other: u128) -> u128
+    pub fn clamp(self: u128, low: u128, high: u128) -> u128
+    pub fn pow(self: u128, power: u32) -> u128
+    pub fn gcd(self: u128, other: u128) -> u128
+    pub fn modulo(self: u128, other: u128) -> u128 @require other != 0, "a divisor that isn't 0"
+    pub fn div_ceil(self: u128, other: u128) -> u128 @require other != 0, "a divisor that isn't 0"
+    pub fn lcm(self: u128, other: u128) -> u128
 }
 impl usize {
+    pub fn min(self: usize, other: usize) -> usize
+    pub fn max(self: usize, other: usize) -> usize
+    pub fn clamp(self: usize, low: usize, high: usize) -> usize
+    pub fn pow(self: usize, power: u32) -> usize
+    pub fn gcd(self: usize, other: usize) -> usize
+    pub fn modulo(self: usize, other: usize) -> usize @require other != 0, "a divisor that isn't 0"
+    pub fn div_ceil(self: usize, other: usize) -> usize @require other != 0, "a divisor that isn't 0"
+    pub fn lcm(self: usize, other: usize) -> usize
+    pub fn parse(text: string) -> usize?
 }
 impl Random {
+    pub fn new(seed: u32) -> Random
+    pub fn new(a: u32, b: u32) -> Random
+    pub fn new(a: u32, b: u32, c: u32) -> Random
+    pub fn next_u32(self: &mut Random) -> u32
+    pub fn next(self: &mut Random) -> f32
+    pub fn range(self: &mut Random, low: f32, high: f32) -> f32
+    pub fn below(self: &mut Random, n: u32) -> u32
+    pub fn chance(self: &mut Random, p: f32) -> bool
+    pub fn direction(self: &mut Random) -> Vector<3, f32>
 }
 pub trait From<T> {
+    pub fn from<Self: From, T>(value: T) -> Self
 }
 pub trait Default {
+    pub fn default<Self: Default>() -> Self
 }
 pub trait One {
+    pub fn one<Self: One>() -> Self
 }
 pub trait Add<Other, Output> {
+    pub fn add<Self: Add, Other, Output>(self: &Self, other: &Other) -> Output
 }
 pub trait Subtract<Other, Output> {
+    pub fn subtract<Self: Subtract, Other, Output>(self: &Self, other: &Other) -> Output
 }
 pub trait Multiply<Other, Output> {
+    pub fn multiply<Self: Multiply, Other, Output>(self: &Self, other: &Other) -> Output
 }
 pub trait Divide<Other, Output> {
+    pub fn divide<Self: Divide, Other, Output>(self: &Self, other: &Other) -> Output
 }
 pub trait Negate<Output> {
+    pub fn negate<Self: Negate, Output>(self: &Self) -> Output
 }
 pub trait Compare {
+    pub fn compare<Self: Compare>(self: &Self, other: &Self) -> Ordering
 }
 pub trait Sized {
+    pub prop len<Self: Sized>(self: &Self) -> usize
+    pub prop is_empty<Self: Sized>(self: &Self) -> bool
 }
 pub trait Display {
+    pub prop display_len<Self: Display>(self: &Self) -> usize
+    pub fn display<Self: Display>(self: &Self, to: *u8)
+    pub fn to_string<Self: Display>(self: &Self) -> string
 }
 pub trait Share {
+    pub fn share<Self: Share>(self: &Self) -> Self
 }
 pub trait Drop {
+    pub fn drop<Self: Drop>(self: &mut Self)
 }
 pub trait Eq {
+    pub fn eq<Self: Eq>(self: &Self, other: &Self) -> bool
 }
```

### `som::mem`

```diff
+ pub struct Alloc<T> { .. }
+ pub fn null() -> *
+ pub fn null<T>() -> *T
+ pub fn leave(p: &mut *)
+ pub fn zeroed<T>() -> T
+ pub fn size_of<T>() -> usize
+ pub fn forget<T>(value: T)
+ pub fn swap<T>(a: &mut T, b: &mut T)
+ pub struct Rc<T> { .. }
 impl Alloc {
+    pub prop capacity<T>(self: &Alloc<T>) -> usize
+    pub prop is_empty<T>(self: &Alloc<T>) -> bool
+    pub fn empty<T>() -> Alloc<T> @effect .capacity = 0
+    pub fn with_capacity<T>(capacity: usize) -> Alloc<T> @effect .capacity = capacity
+    pub fn grow<T>(self: &mut Alloc<T>) @effect .capacity += 1 or more
+    pub fn resize<T>(self: &mut Alloc<T>, capacity: usize) @effect .capacity = capacity
+    pub fn put_at<T>(self: &mut Alloc<T>, index: usize, value: T) @require index < self.capacity, "a slot in it" @unchanged .capacity
+    pub fn take_at<T>(self: &mut Alloc<T>, index: usize) -> T @require index < self.capacity, "a slot in it" @unchanged .capacity
+    pub fn at<T>(self: &Alloc<T>, index: usize) -> &T @require index < self.capacity, "a slot in it"
+    pub fn at_mut<T>(self: &mut Alloc<T>, index: usize) -> &mut T @require index < self.capacity, "a slot in it" @unchanged .capacity
+    pub fn slice<T>(self: &Alloc<T>, len: usize) -> &[T] @require len <= self.capacity, "slots in it"
+    pub fn slice_mut<T>(self: &mut Alloc<T>, len: usize) -> &mut [T] @require len <= self.capacity, "slots in it" @unchanged .capacity
+    pub fn filled<T: Copy>(capacity: usize, value: T) -> Alloc<T> @effect .capacity = capacity
+    pub fn fill<T: Copy>(self: &mut Alloc<T>, value: T) @unchanged .capacity
 }
 impl Rc {
+    pub fn new<T>(value: T) -> Rc<T>
+    pub fn get<T>(self: &Rc<T>) -> &T
+    pub prop count<T>(self: &Rc<T>) -> usize
 }
```

### `som::gpu`

```diff
+ pub struct Fragment { pub uv: Vector<2, f32>, pub color: Color<4>, pub position: Vector<4, f32>, pub size: Vector<2, f32> }
+ pub trait Pixel
+ pub struct Vertex<S> { pub position: Vector<4, f32>, pub passed: S }
+ pub fn shader<F>(entry: F) -> string
+ pub fn kernel<F>(entry: F) -> string
+ pub fn each_uniform<U, F: fn(usize, cstr, Uniform)>(uniforms: &U, set: F)
+ pub struct Shader<U> { pub wgsl: string }
+ pub struct Buffer<T> { pub id: u32, pub len: usize }
+ pub struct Reading<T> { pub id: u32, pub len: usize, pub taken: bool }
+ pub struct Atomic<T> { pub id: u32, pub len: usize }
+ pub const GROUP: usize
+ pub struct Shared<T, N: usize> { .. }
+ pub fn shared<T, N: usize>() -> Shared<T, N>
+ pub fn tiled<T: Copy, A: Copy, F: fn(A, usize, T) -> A>(items: &Buffer<T>, start: A, step: F) -> A
+ pub fn tiled<T: Copy, S: Copy, A: Copy, P: fn(T) -> S, F: fn(A, usize, S) -> A>(items: &Buffer<T>, pick: P, start: A, step: F) -> A
+ pub fn lane() -> usize
+ pub fn group() -> usize
+ pub fn barrier()
+ pub struct Area { pub width: u32, pub height: u32 }
+ pub struct Corner { pub index: usize?, pub weight: f32 }
+ pub struct Image<T> { pub id: u32, pub width: usize, pub height: usize }
+ pub struct Texture { pub id: u32, pub width: i32, pub height: i32 }
+ pub enum Uniform { Float(f32), Int(i32), Uint(u32), Bool(bool), Vec2([f32; 2]), Vec3([f32; 3]), Vec4([f32; 4]), Texture(Texture), Numbers(Numbers), Buffer(u32), Image(u32, u32), Atomic(u32), Matrix(Numbers), Pad }
+ pub struct Numbers { pub size: i32, pub ints: bool, pub count: i32, pub data: * }
+ pub trait Cells
+ pub struct Grid { pub width: i32, pub height: i32, pub texture: Texture, .. }
 impl Fragment {
+    pub prop pixel(self: &Fragment) -> Vector<2, f32>
+    pub prop from_middle(self: &Fragment) -> Vector<2, f32>
+    pub prop centered(self: &Fragment) -> Vector<2, f32>
 }
 impl Shader {
+    pub fn fragment<U, P: Pixel, F: fn(Fragment, &U) -> P>(entry: F) -> Shader<U>
+    pub fn closure<U>(entry: &U) -> Shader<U>
+    pub fn each<U, F: fn(usize, cstr, Uniform)>(self: &Shader<U>, uniforms: &U, set: F)
 }
 impl Buffer {
+    pub fn get<T>(self: &Buffer<T>, i: usize) -> T
 }
 impl Atomic {
+    pub fn plain<T>(self: &Atomic<T>) -> Buffer<T>
+    pub fn get<T>(self: &Atomic<T>, i: usize) -> T
+    pub fn set<T>(self: &Atomic<T>, i: usize, value: T)
+    pub fn add<T>(self: &Atomic<T>, i: usize, value: T) -> T
+    pub fn sub<T>(self: &Atomic<T>, i: usize, value: T) -> T
+    pub fn min<T>(self: &Atomic<T>, i: usize, value: T) -> T
+    pub fn max<T>(self: &Atomic<T>, i: usize, value: T) -> T
+    pub fn and_bits<T>(self: &Atomic<T>, i: usize, value: T) -> T
+    pub fn or_bits<T>(self: &Atomic<T>, i: usize, value: T) -> T
+    pub fn xor_bits<T>(self: &Atomic<T>, i: usize, value: T) -> T
+    pub fn exchange<T>(self: &Atomic<T>, i: usize, value: T) -> T
 }
 impl Shared {
+    pub fn get<T, N: usize>(self: &Shared<T, N>, i: usize) -> T
+    pub fn set<T, N: usize>(self: &Shared<T, N>, i: usize, value: T)
 }
 impl Area {
+    pub prop len(self: &Area) -> usize
+    pub fn holds(self: &Area, x: i32, y: i32) -> bool
+    pub fn index(self: &Area, x: i32, y: i32) -> usize?
+    pub fn index(self: &Area, at: Vector<2, i32>) -> usize?
+    pub fn around(self: &Area, p: Vector<2, f32>) -> [Corner; 4]
 }
 impl Image {
+    pub prop len<T>(self: &Image<T>) -> usize
+    pub fn get<T>(self: &Image<T>, p: Vector<2, i32>) -> T
+    pub fn get<T>(self: &Image<T>, x: i32, y: i32) -> T
+    pub fn pixel<T>(self: &Image<T>, uv: Vector<2, f32>) -> Vector<2, i32>
+    pub fn uv<T>(self: &Image<T>, p: Vector<2, i32>) -> Vector<2, f32>
+    pub fn sample<T>(self: &Image<T>, uv: Vector<2, f32>) -> T
 }
 impl Texture {
+    pub fn sample(self: &Texture, uv: Vector<2, f32>) -> Color<4>
 }
 pub trait Cells {
+    pub fn cell<Self: Cells>(self: &Self, x: i32, y: i32) -> i32
 }
 impl Grid {
+    pub fn new(width: i32, height: i32) -> Grid
+    pub fn of(width: i32, height: i32, cells: &[i32]) -> Grid
+    pub fn set(self: &mut Grid, x: i32, y: i32, value: i32)
 }
```

### `som::data`

```diff
+ pub struct ArrayIntoIter<T, N: usize> { .. }
+ pub struct Array<T, N: usize> { .. }
+ pub struct ArrayValues<T, N: usize> { .. }
+ pub fn rgb(r: f32, g: f32, b: f32) -> Color<3>
+ pub fn rgb(hex: u32) -> Color<3>
+ pub fn rgba(r: f32, g: f32, b: f32, a: f32) -> Color<4>
+ pub fn rgba(color: Color<3>, a: f32) -> Color<4>
+ pub struct List<T> { .. }
+ pub struct ListIntoIter<T> { .. }
+ pub struct Pair<K, V> { .. }
+ pub struct Map<K, V> { .. }
+ pub struct Matrix<C: usize, R: usize> { pub columns: [Vector<R, f32>; C] }
+ pub fn mat4(x: Vector<4, f32>, y: Vector<4, f32>, z: Vector<4, f32>, w: Vector<4, f32>) -> Matrix<4, 4>
+ pub fn mat3(x: Vector<3, f32>, y: Vector<3, f32>, z: Vector<3, f32>) -> Matrix<3, 3>
+ pub fn mat2(x: Vector<2, f32>, y: Vector<2, f32>) -> Matrix<2, 2>
+ pub struct Queue<T> { .. }
+ pub struct QueueIntoIter<T> { .. }
+ pub struct Set<T> { .. }
+ pub trait Ordered<Item>
+ pub trait Sort: IndexMut
+ pub struct string { .. }
+ pub struct Chars { .. }
+ pub fn vec2(x: f32, y: f32) -> Vector<2, f32>
+ pub fn vec2(v: f32) -> Vector<2, f32>
+ pub fn vec3(x: f32, y: f32, z: f32) -> Vector<3, f32>
+ pub fn vec3(xy: Vector<2, f32>, z: f32) -> Vector<3, f32>
+ pub fn vec3(x: f32, yz: Vector<2, f32>) -> Vector<3, f32>
+ pub fn vec3(v: f32) -> Vector<3, f32>
+ pub fn vec4(x: f32, y: f32, z: f32, w: f32) -> Vector<4, f32>
+ pub fn vec4(xyz: Vector<3, f32>, w: f32) -> Vector<4, f32>
+ pub fn vec4(x: f32, yzw: Vector<3, f32>) -> Vector<4, f32>
+ pub fn vec4(xy: Vector<2, f32>, zw: Vector<2, f32>) -> Vector<4, f32>
+ pub fn vec4(xy: Vector<2, f32>, z: f32, w: f32) -> Vector<4, f32>
+ pub fn vec4(x: f32, y: f32, zw: Vector<2, f32>) -> Vector<4, f32>
+ pub fn vec4(v: f32) -> Vector<4, f32>
+ pub fn vec2i(x: i32, y: i32) -> Vector<2, i32>
+ pub fn uv(u: f32, v: f32) -> Vector<2, f32>
+ pub struct Vector<N: usize, T> { .. }
 impl Array {
+    pub prop is_empty<T, N: usize>(self: &Array<T, N>) -> bool
+    pub prop is_full<T, N: usize>(self: &Array<T, N>) -> bool
+    pub fn empty<T, N: usize>() -> Array<T, N> @effect .len = 0
+    pub fn push<T, N: usize>(self: &mut Array<T, N>, value: T) @effect .len += 1
+    pub fn pop<T, N: usize>(self: &mut Array<T, N>) -> T? @effect .len -= 1
+    pub fn as_ptr<T, N: usize>(self: &Array<T, N>) -> *T
+    pub fn as_slice<T, N: usize>(self: &Array<T, N>) -> &[T]
+    pub fn as_slice_mut<T, N: usize>(self: &mut Array<T, N>) -> &mut [T] @unchanged .len
+    pub fn clear<T, N: usize>(self: &mut Array<T, N>) @effect .len = 0
 }
 impl char {
+    pub fn is_whitespace(self: char) -> bool
+    pub fn is_digit(self: char) -> bool
+    pub fn is_alphanumeric(self: char) -> bool
+    pub fn is_alpha(self: char) -> bool
+    pub fn is_upper(self: char) -> bool
+    pub fn is_lower(self: char) -> bool
+    pub fn to_upper(self: char) -> char
+    pub fn to_lower(self: char) -> char
+    pub fn len_utf8(self: char) -> usize
 }
 impl u8 {
+    pub fn is_whitespace(self: u8) -> bool
+    pub fn is_digit(self: u8) -> bool
+    pub fn is_alphanumeric(self: u8) -> bool
+    pub fn is_alpha(self: u8) -> bool
+    pub fn is_upper(self: u8) -> bool
+    pub fn is_lower(self: u8) -> bool
+    pub fn to_upper(self: u8) -> u8
+    pub fn to_lower(self: u8) -> u8
 }
 impl Color {
+    pub const BLACK: Color
+    pub const WHITE: Color
+    pub const GREY: Color
+    pub const RED: Color
+    pub const GREEN: Color
+    pub const BLUE: Color
+    pub const YELLOW: Color
+    pub const CYAN: Color
+    pub const MAGENTA: Color
+    pub const ORANGE: Color
+    pub const PURPLE: Color
+    pub const PINK: Color
+    pub const BROWN: Color
+    pub const TRANSPARENT: Color<4>
+    pub fn to_screen(self: &Color<3>) -> Color<3>
+    pub fn reinhard(self: &Color<3>) -> Color<3>
+    pub fn aces(self: &Color<3>) -> Color<3>
+    pub prop r<N: usize>(self: &Color<N>) -> f32
+    pub prop g<N: usize>(self: &Color<N>) -> f32
+    pub prop b<N: usize>(self: &Color<N>) -> f32
+    pub prop luminance<N: usize>(self: &Color<N>) -> f32
+    pub fn with_alpha<N: usize>(self: &Color<N>, alpha: f32) -> Color<4>
+    pub prop a<N: usize>(self: &Color<N>) -> f32
+    pub prop rr<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop rrr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rrrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rrgr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrgg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrgb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rrbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rra<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rrar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rraa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rg<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop rgr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rgrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rggr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rggg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rggb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rgbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rga<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rgar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgaa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rb<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop rbr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rbrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rbgr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbgg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbgb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rbbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rba<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rbar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbaa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ra<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop rar<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rarr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rarg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rarb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rara<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rag<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop ragr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ragg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ragb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop raga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rab<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rabr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rabg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rabb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop raba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop raa<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop raar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop raag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop raab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop raaa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gr<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop grr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop grrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop grgr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grgg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grgb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop grbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gra<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop grar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop graa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gg<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop ggr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop ggrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop gggr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gggg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gggb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop ggbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gga<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop ggar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggaa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gb<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop gbr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop gbrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop gbgr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbgg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbgb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop gbbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gba<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop gbar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbaa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ga<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop gar<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop garr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop garg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop garb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gara<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gag<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop gagr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gagg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gagb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gaga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gab<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop gabr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gabg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gabb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gaba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gaa<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop gaar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gaag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gaab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gaaa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop br<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop brr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop brrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop brgr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brgg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brgb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop brbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bra<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop brar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop braa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bg<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop bgr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop bgrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop bggr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bggg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bggb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop bgbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bga<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop bgar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgaa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bb<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop bbr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop bbrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop bbgr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbgg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbgb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop bbbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bba<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop bbar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbaa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ba<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop bar<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop barr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop barg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop barb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bara<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bag<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop bagr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bagg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bagb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop baga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bab<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop babr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop babg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop babb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop baba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop baa<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop baar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop baag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop baab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop baaa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ar<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop arr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop arrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop arrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop arrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop arra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop arg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop argr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop argg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop argb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop arga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop arb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop arbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop arbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop arbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop arba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ara<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop arar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop arag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop arab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop araa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ag<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop agr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop agrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop aggr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aggg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aggb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop agbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aga<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop agar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agaa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ab<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop abr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop abrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop abgr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abgg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abgb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop abbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aba<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop abar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abaa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aa<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop aar<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop aarr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aarg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aarb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aara<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aag<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop aagr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aagg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aagb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aaga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aab<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop aabr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aabg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aabb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aaba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aaa<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop aaar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aaag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aaab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aaaa<N: usize>(self: &Color<N>) -> Color<4>
 }
 impl List {
+    pub prop is_empty<T>(self: &List<T>) -> bool
+    pub fn empty<T>() -> List<T> @effect .len = 0
+    pub fn with_capacity<T>(capacity: usize) -> List<T> @effect .len = 0
+    pub fn push<T>(self: &mut List<T>, value: T) @effect .len += 1
+    pub fn pop<T>(self: &mut List<T>) -> T? @effect .len -= 1
+    pub prop slice<T>(self: &List<T>) -> &[T]
+    pub fn as_slice<T>(self: &List<T>) -> &[T]
+    pub fn as_slice_mut<T>(self: &mut List<T>) -> &mut [T] @unchanged .len
+    pub fn clear<T>(self: &mut List<T>) @effect .len = 0
 }
 impl Map {
+    pub fn empty<K: Eq + Hash, V>() -> Map<K, V>
+    pub fn with_capacity<K: Eq + Hash, V>(size: usize) -> Map<K, V>
+    pub fn get_pair<K: Eq + Hash, V>(self: &Map<K, V>, key: &K) -> &Pair<K, V>?
+    pub fn get_pair_mut<K: Eq + Hash, V>(self: &mut Map<K, V>, key: &K) -> &mut Pair<K, V>?
+    pub fn get<K: Eq + Hash, V>(self: &Map<K, V>, key: &K) -> &V?
+    pub fn get_mut<K: Eq + Hash, V>(self: &mut Map<K, V>, key: &K) -> &mut V?
+    pub fn insert<K: Eq + Hash, V>(self: &mut Map<K, V>, key: K, value: V)
 }
 impl Matrix {
+    pub fn zero<C: usize, R: usize>() -> Matrix<C, R>
+    pub fn at<C: usize, R: usize>(self: &Matrix<C, R>, column: usize, row: usize) -> f32
+    pub fn transposed<C: usize, R: usize>(self: &Matrix<C, R>) -> Matrix<R, C>
+    pub fn identity<N: usize>() -> Matrix<N, N>
+    pub fn translation(by: Vector<3, f32>) -> Matrix<4, 4>
+    pub fn scaling(by: Vector<3, f32>) -> Matrix<4, 4>
+    pub fn rotation_x(angle: f32) -> Matrix<4, 4>
+    pub fn rotation_y(angle: f32) -> Matrix<4, 4>
+    pub fn rotation_z(angle: f32) -> Matrix<4, 4>
+    pub fn perspective(fov: f32, aspect: f32, near: f32, far: f32) -> Matrix<4, 4>
+    pub fn look_at(eye: Vector<3, f32>, target: Vector<3, f32>, up: Vector<3, f32>) -> Matrix<4, 4>
 }
 impl Queue {
+    pub prop is_empty<T>(self: &Queue<T>) -> bool
+    pub fn empty<T>() -> Queue<T> @effect .len = 0
+    pub fn with_capacity<T>(capacity: usize) -> Queue<T> @effect .len = 0
+    pub fn enqueue<T>(self: &mut Queue<T>, value: T) @effect .len += 1
+    pub fn dequeue<T>(self: &mut Queue<T>) -> T? @effect .len -= 1
 }
 impl Set {
+    pub fn empty<T: Eq + Hash>() -> Set<T>
+    pub fn with_capacity<T: Eq + Hash>(size: usize) -> Set<T>
+    pub fn insert<T: Eq + Hash>(self: &mut Set<T>, value: T)
+    pub fn contains<T: Eq + Hash>(self: &Set<T>, value: &T) -> bool
 }
 pub trait Ordered<Item> {
+    pub fn less<Self: Ordered, Item>(a: &Item, b: &Item) -> bool
 }
 pub trait Sort: IndexMut {
+    pub fn sort<Self: Sort + IndexMut, O: Ordered<Self::Item>>(self: &mut Self) @unchanged .len
+    pub fn sort<Self: Sort + IndexMut, K: Compare, F: fn(&Self::Item) -> K>(self: &mut Self, key: F) @unchanged .len
+    pub fn swap<Self: Sort + IndexMut>(self: &mut Self, i: usize, j: usize) @require i < self.len && j < self.len, "places in it" @unchanged .len
 }
 impl string {
+    pub fn from_bytes(bytes: &[u8]) -> string
+    pub fn from_c(text: cstr) -> string
+    pub prop bytes(self: &string) -> &[u8]
+    pub prop c_str(self: &string) -> cstr
+    pub fn get(self: &string, index: usize) -> u8?
+    pub fn chars(self: &string) -> Chars
+    pub fn contains(self: &string, part: &string) -> bool
+    pub fn slice(self: &string, start: usize, end: usize) -> string?
+    pub fn trim(self: &string) -> string
+    pub fn trim_start(self: &string) -> string
+    pub fn trim_end(self: &string) -> string
 }
 impl Vector {
+    pub fn new<N: usize, T>(components: [T; N]) -> Vector<N, T>
+    pub prop xx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<2, T>
+    pub prop xxx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop xxxx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xxxy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xxxz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xxxw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xxy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop xxyx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xxyy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xxyz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xxyw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xxz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop xxzx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xxzy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xxzz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xxzw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xxw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop xxwx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xxwy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xxwz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xxww<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<2, T>
+    pub prop xyx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop xyxx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xyxy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xyxz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xyxw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xyy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop xyyx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xyyy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xyyz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xyyw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xyz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop xyzx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xyzy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xyzz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xyzw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xyw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop xywx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xywy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xywz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xyww<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<2, T>
+    pub prop xzx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop xzxx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xzxy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xzxz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xzxw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xzy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop xzyx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xzyy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xzyz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xzyw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xzz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop xzzx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xzzy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xzzz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xzzw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xzw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop xzwx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xzwy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xzwz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xzww<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<2, T>
+    pub prop xwx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop xwxx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xwxy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xwxz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xwxw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xwy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop xwyx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xwyy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xwyz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xwyw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xwz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop xwzx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xwzy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xwzz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xwzw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xww<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop xwwx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xwwy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xwwz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop xwww<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<2, T>
+    pub prop yxx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop yxxx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yxxy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yxxz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yxxw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yxy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop yxyx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yxyy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yxyz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yxyw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yxz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop yxzx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yxzy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yxzz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yxzw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yxw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop yxwx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yxwy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yxwz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yxww<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<2, T>
+    pub prop yyx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop yyxx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yyxy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yyxz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yyxw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yyy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop yyyx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yyyy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yyyz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yyyw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yyz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop yyzx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yyzy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yyzz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yyzw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yyw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop yywx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yywy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yywz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yyww<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<2, T>
+    pub prop yzx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop yzxx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yzxy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yzxz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yzxw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yzy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop yzyx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yzyy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yzyz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yzyw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yzz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop yzzx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yzzy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yzzz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yzzw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yzw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop yzwx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yzwy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yzwz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yzww<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<2, T>
+    pub prop ywx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop ywxx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop ywxy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop ywxz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop ywxw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop ywy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop ywyx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop ywyy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop ywyz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop ywyw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop ywz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop ywzx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop ywzy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop ywzz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop ywzw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop yww<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop ywwx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop ywwy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop ywwz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop ywww<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<2, T>
+    pub prop zxx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop zxxx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zxxy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zxxz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zxxw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zxy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop zxyx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zxyy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zxyz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zxyw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zxz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop zxzx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zxzy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zxzz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zxzw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zxw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop zxwx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zxwy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zxwz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zxww<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<2, T>
+    pub prop zyx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop zyxx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zyxy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zyxz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zyxw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zyy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop zyyx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zyyy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zyyz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zyyw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zyz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop zyzx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zyzy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zyzz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zyzw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zyw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop zywx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zywy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zywz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zyww<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<2, T>
+    pub prop zzx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop zzxx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zzxy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zzxz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zzxw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zzy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop zzyx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zzyy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zzyz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zzyw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zzz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop zzzx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zzzy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zzzz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zzzw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zzw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop zzwx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zzwy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zzwz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zzww<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<2, T>
+    pub prop zwx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop zwxx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zwxy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zwxz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zwxw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zwy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop zwyx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zwyy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zwyz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zwyw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zwz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop zwzx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zwzy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zwzz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zwzw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zww<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop zwwx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zwwy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zwwz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop zwww<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<2, T>
+    pub prop wxx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop wxxx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wxxy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wxxz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wxxw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wxy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop wxyx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wxyy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wxyz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wxyw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wxz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop wxzx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wxzy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wxzz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wxzw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wxw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop wxwx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wxwy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wxwz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wxww<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<2, T>
+    pub prop wyx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop wyxx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wyxy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wyxz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wyxw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wyy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop wyyx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wyyy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wyyz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wyyw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wyz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop wyzx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wyzy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wyzz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wyzw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wyw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop wywx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wywy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wywz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wyww<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<2, T>
+    pub prop wzx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop wzxx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wzxy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wzxz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wzxw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wzy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop wzyx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wzyy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wzyz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wzyw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wzz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop wzzx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wzzy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wzzz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wzzw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wzw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop wzwx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wzwy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wzwz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wzww<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop ww<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<2, T>
+    pub prop wwx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop wwxx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wwxy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wwxz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wwxw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wwy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop wwyx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wwyy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wwyz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wwyw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wwz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop wwzx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wwzy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wwzz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wwzw<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop www<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<3, T>
+    pub prop wwwx<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wwwy<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wwwz<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub prop wwww<N: usize, T: Copy>(self: &Vector<N, T>) -> Vector<4, T>
+    pub fn empty<N: usize, T: Copy>(empty: T) -> Vector<N, T>
+    pub prop x<T: Copy>(self: &Vector<2, T>) -> T
+    pub prop x<T: Copy>(self: &Vector<3, T>) -> T
+    pub prop x<T: Copy>(self: &Vector<4, T>) -> T
+    pub prop y<T: Copy>(self: &Vector<2, T>) -> T
+    pub prop y<T: Copy>(self: &Vector<3, T>) -> T
+    pub prop y<T: Copy>(self: &Vector<4, T>) -> T
+    pub prop u<T: Copy>(self: &Vector<2, T>) -> T
+    pub prop v<T: Copy>(self: &Vector<2, T>) -> T
+    pub fn zero() -> Vector<2, i32>
+    pub fn zero() -> Vector<2, i64>
+    pub fn zero() -> Vector<2, f32>
+    pub fn zero() -> Vector<2, f64>
+    pub fn zero() -> Vector<3, i32>
+    pub fn zero() -> Vector<3, i64>
+    pub fn zero() -> Vector<3, f32>
+    pub fn zero() -> Vector<3, f64>
+    pub prop magnitude(self: &Vector<2, f64>) -> f64
+    pub prop magnitude(self: &Vector<3, f64>) -> f64
+    pub prop magnitude<N: usize>(self: &Vector<N, f32>) -> f32
+    pub prop normalized(self: &Vector<2, f64>) -> Vector<2, f64>
+    pub prop normalized(self: &Vector<3, f64>) -> Vector<3, f64>
+    pub prop normalized<N: usize>(self: &Vector<N, f32>) -> Vector<N, f32>
+    pub fn cross(self: &Vector<3, f32>, other: Vector<3, f32>) -> Vector<3, f32>
+    pub prop z<T: Copy>(self: &Vector<3, T>) -> T
+    pub prop z<T: Copy>(self: &Vector<4, T>) -> T
+    pub prop w<T: Copy>(self: &Vector<4, T>) -> T
+    pub fn dot<N: usize>(self: &Vector<N, f32>, other: Vector<N, f32>) -> f32
+    pub prop length<N: usize>(self: &Vector<N, f32>) -> f32
+    pub fn mix<N: usize>(self: &Vector<N, f32>, to: Vector<N, f32>, t: f32) -> Vector<N, f32>
+    pub fn clamp<N: usize>(self: &Vector<N, f32>, low: f32, high: f32) -> Vector<N, f32>
+    pub fn clamp<N: usize>(self: &Vector<N, f32>, low: Vector<N, f32>, high: Vector<N, f32>) -> Vector<N, f32>
+    pub fn abs<N: usize>(self: &Vector<N, f32>) -> Vector<N, f32>
+    pub fn min<N: usize>(self: &Vector<N, f32>, other: Vector<N, f32>) -> Vector<N, f32>
+    pub fn min<N: usize>(self: &Vector<N, f32>, most: f32) -> Vector<N, f32>
+    pub fn max<N: usize>(self: &Vector<N, f32>, other: Vector<N, f32>) -> Vector<N, f32>
+    pub fn max<N: usize>(self: &Vector<N, f32>, least: f32) -> Vector<N, f32>
+    pub fn round<N: usize>(self: &Vector<N, f32>) -> Vector<N, f32>
+    pub fn min_component<N: usize>(self: &Vector<N, f32>) -> f32
+    pub fn max_component<N: usize>(self: &Vector<N, f32>) -> f32
+    pub fn pow<N: usize>(self: &Vector<N, f32>, power: f32) -> Vector<N, f32>
+    pub fn sqrt<N: usize>(self: &Vector<N, f32>) -> Vector<N, f32>
+    pub fn floor<N: usize>(self: &Vector<N, f32>) -> Vector<N, f32>
+    pub fn ceil<N: usize>(self: &Vector<N, f32>) -> Vector<N, f32>
+    pub fn fract<N: usize>(self: &Vector<N, f32>) -> Vector<N, f32>
+    pub fn exp<N: usize>(self: &Vector<N, f32>) -> Vector<N, f32>
+    pub fn sin<N: usize>(self: &Vector<N, f32>) -> Vector<N, f32>
+    pub fn cos<N: usize>(self: &Vector<N, f32>) -> Vector<N, f32>
 }
```

### `som::iter`

```diff
+ pub trait Adapters: Iterator
+ pub trait Collect<T>
+ pub trait Comparable<Item>: Compare
+ pub trait Truth<Item>
+ pub struct Copies<I: Iterator, T: CopyOf<I::Item>> { .. }
+ pub trait CopyOf<Item>
+ pub trait Index: Sized
+ pub trait IndexMut: Index
+ pub struct IndexIter<T: Index> { .. }
+ pub struct IndexIterMut<T: IndexMut> { .. }
+ pub trait Iterator
+ pub trait IterRef
+ pub trait IterMut
+ pub trait IterOwned
+ pub struct Map<I: Iterator, O, F: fn(I::Item) -> O> { .. }
+ pub struct Paired<A, B> { pub first: A, pub second: B }
+ pub struct Indexed<T> { pub index: usize, pub value: T }
+ pub struct Take<I: Iterator> { .. }
+ pub struct Skip<I: Iterator> { .. }
+ pub struct TakeWhile<I: Iterator, P: Predicate<&I::Item>> { .. }
+ pub struct SkipWhile<I: Iterator, P: Predicate<&I::Item>> { .. }
+ pub struct Zip<A: Iterator, B: Iterator> { .. }
+ pub struct WithIndex<I: Iterator> { .. }
+ pub struct Chain<A: Iterator, B: Iterator<Item = A::Item>> { .. }
+ pub trait Sum<Item>
+ pub trait Product<Item>
+ pub struct Where<I: Iterator, P: Predicate<&I::Item>> { .. }
 pub trait Adapters: Iterator {
+    pub fn where<Self: Adapters + Iterator, P: fn(&Self::Item) -> bool>(self: Self, predicate: P) -> Where<Self, P>
+    pub fn map<Self: Adapters + Iterator, O, F: fn(Self::Item) -> O>(self: Self, transformer: F) -> Map<Self, O, F>
+    pub fn count<Self: Adapters + Iterator, P: Predicate<&Self::Item>>(self: Self, predicate: P) -> usize
+    pub fn reduce<Self: Adapters + Iterator, O, F: fn(O, Self::Item) -> O>(self: Self, initial: O, combine: F) -> O
+    pub fn reduce<Self: Adapters + Iterator, O: Default, F: fn(O, Self::Item) -> O>(self: Self, combine: F) -> O
+    pub fn sum<Self: Adapters + Iterator, S: Sum<Self::Item>>(self: Self) -> S
+    pub fn product<Self: Adapters + Iterator, P: Product<Self::Item>>(self: Self) -> P
+    pub fn min<Self: Adapters + Iterator, M: Comparable<Self::Item>>(self: Self) -> M?
+    pub fn min<Self: Adapters + Iterator, K: Compare, F: fn(&Self::Item) -> K>(self: Self, key: F) -> Self::Item?
+    pub fn max<Self: Adapters + Iterator, M: Comparable<Self::Item>>(self: Self) -> M?
+    pub fn max<Self: Adapters + Iterator, K: Compare, F: fn(&Self::Item) -> K>(self: Self, key: F) -> Self::Item?
+    pub fn any<Self: Adapters + Iterator, P: Predicate<&Self::Item>>(self: Self, predicate: P) -> bool
+    pub fn any<Self: Adapters + Iterator, B: Truth<Self::Item>>(self: Self) -> bool
+    pub fn all<Self: Adapters + Iterator, P: Predicate<&Self::Item>>(self: Self, predicate: P) -> bool
+    pub fn all<Self: Adapters + Iterator, B: Truth<Self::Item>>(self: Self) -> bool
+    pub fn first<Self: Adapters + Iterator>(self: Self) -> Self::Item?
+    pub fn first<Self: Adapters + Iterator, P: Predicate<&Self::Item>>(self: Self, predicate: P) -> Self::Item?
+    pub fn nth<Self: Adapters + Iterator>(self: Self, n: usize) -> Self::Item?
+    pub fn take<Self: Adapters + Iterator>(self: Self, n: usize) -> Take<Self>
+    pub fn skip<Self: Adapters + Iterator>(self: Self, n: usize) -> Skip<Self>
+    pub fn take_while<Self: Adapters + Iterator, P: Predicate<&Self::Item>>(self: Self, predicate: P) -> TakeWhile<Self, P>
+    pub fn skip_while<Self: Adapters + Iterator, P: Predicate<&Self::Item>>(self: Self, predicate: P) -> SkipWhile<Self, P>
+    pub fn zip<Self: Adapters + Iterator, J: IterOwned>(self: Self, other: J) -> Zip<Self, J::Iter>
+    pub fn chain<Self: Adapters + Iterator, J: Iterator<Item = Self::Item>>(self: Self, other: J) -> Chain<Self, J>
+    pub fn with_index<Self: Adapters + Iterator>(self: Self) -> WithIndex<Self>
+    pub fn position<Self: Adapters + Iterator, P: Predicate<&Self::Item>>(self: Self, predicate: P) -> usize?
+    pub fn last<Self: Adapters + Iterator>(self: Self) -> Self::Item?
+    pub fn collect<Self: Adapters + Iterator, C: Collect<Self::Item>>(self: Self) -> C
 }
 pub trait Collect<T> {
+    pub fn init<Self: Collect, T>() -> Self
+    pub fn add<Self: Collect, T>(self: &mut Self, value: T)
 }
 pub trait Comparable<Item>: Compare {
+    pub fn of<Self: Comparable + Compare, Item>(item: Item) -> Self
 }
 pub trait Truth<Item> {
+    pub fn truth<Self: Truth, Item>(item: &Item) -> bool
 }
 pub trait CopyOf<Item> {
+    pub fn copy_of<Self: CopyOf, Item>(item: Item) -> Self
 }
 pub trait Index: Sized {
+    type Item
+    pub fn at<Self: Index + Sized>(self: &Self, index: usize) -> &Self::Item @require index < self.len, "a position in it"
+    pub fn get<Self: Index + Sized>(self: &Self, index: usize) -> &Self::Item?
 }
 pub trait IndexMut: Index {
+    pub fn at_mut<Self: IndexMut + Index>(self: &mut Self, index: usize) -> &mut Self::Item @require index < self.len, "a position in it" @unchanged .len
+    pub fn get_mut<Self: IndexMut + Index>(self: &mut Self, index: usize) -> &mut Self::Item? @unchanged .len
 }
 impl IndexIter {
+    pub fn of<T: Index>(values: &T) -> IndexIter<T>
 }
 impl IndexIterMut {
+    pub fn of<T: IndexMut>(values: &mut T) -> IndexIterMut<T>
 }
 pub trait Iterator {
+    type Item
+    pub fn next<Self: Iterator>(self: &mut Self) -> Self::Item?
 }
 pub trait IterRef {
+    type Iter
+    pub fn iter<Self: IterRef>(self: &Self) -> Self::Iter
 }
 pub trait IterMut {
+    type Iter
+    pub fn iter_mut<Self: IterMut>(self: &mut Self) -> Self::Iter
 }
 pub trait IterOwned {
+    type Iter
+    pub fn into_iter<Self: IterOwned>(self: Self) -> Self::Iter
 }
 pub trait Sum<Item> {
+    pub fn start<Self: Sum, Item>() -> Self
+    pub fn plus<Self: Sum, Item>(self: &Self, item: &Item) -> Self
 }
 pub trait Product<Item> {
+    pub fn start<Self: Product, Item>() -> Self
+    pub fn times<Self: Product, Item>(self: &Self, item: &Item) -> Self
 }
```

### `som::io`

```diff
+ pub fn get_env(name: string) -> string?
+ pub fn get_env(name: string) -> bool
+ pub fn set_env(name: string, value: string)
+ pub fn clear_env(name: string)
+ pub struct IoError { pub kind: IoErrorKind, pub code: i32, pub path: string }
+ pub enum IoErrorKind { NotFound, PermissionDenied, AlreadyExists, IsFolder, NotFolder, Other }
+ pub struct File { .. }
+ pub fn read_file(path: string) -> string!IoError
+ pub fn write_file<T: Display>(path: string, value: T) -> !IoError
+ pub fn println<T: Display>(value: T)
+ pub fn print<T: Display>(value: T)
+ pub fn exit(code: i32)
+ pub fn args() -> List<string>
+ pub fn read_line() -> string?
 impl File {
+    pub fn open(path: string) -> File!IoError
+    pub fn create(path: string) -> File!IoError
+    pub fn append(path: string) -> File!IoError
+    pub fn read_all(self: &mut File) -> string!IoError
+    pub fn write<T: Display>(self: &mut File, value: T) -> !IoError
+    pub fn lines(self: &mut File) -> Lines
+    pub fn exists(path: string) -> bool
 }
```

## v0.2.0

### `som::io`

```diff
- pub struct File { .. }
+ pub struct File<M: FileMode> { .. }
+ pub enum FileMode { Read, Write }
 impl File {
-    pub fn open(path: string) -> File!IoError
+    pub fn open(path: string) -> File<Read>!IoError
-    pub fn create(path: string) -> File!IoError
+    pub fn create(path: string) -> File<Write>!IoError
-    pub fn append(path: string) -> File!IoError
+    pub fn append(path: string) -> File<Write>!IoError
-    pub fn read_all(self: &mut File) -> string!IoError
+    pub fn read_all(self: &mut File<Read>) -> string!IoError
-    pub fn write<T: Display>(self: &mut File, value: T) -> !IoError
+    pub fn write<T: Display>(self: &mut File<Write>, value: T) -> !IoError
-    pub fn lines(self: &mut File) -> Lines
+    pub fn lines(self: &mut File<Read>) -> Lines
+    pub fn path<M: FileMode>(self: &File<M>) -> &string
+    pub fn close<M: FileMode>(self: File<M>) -> !IoError
 }
```

## v0.3.0

### `som::gpu`

```diff
- pub struct Shader<U> { pub wgsl: string }
+ pub struct Compiled<U> { pub wgsl: string }
-impl Shader {
-    pub fn fragment<U, P: Pixel, F: fn(Fragment, &U) -> P>(entry: F) -> Shader<U>
-    pub fn closure<U>(entry: &U) -> Shader<U>
-    pub fn each<U, F: fn(usize, cstr, Uniform)>(self: &Shader<U>, uniforms: &U, set: F)
-}
+impl Compiled {
+    pub fn fragment<U, P: Pixel, F: fn(Fragment, &U) -> P>(entry: F) -> Compiled<U>
+    pub fn closure<U>(entry: &U) -> Compiled<U>
+    pub fn each<U, F: fn(usize, cstr, Uniform)>(self: &Compiled<U>, uniforms: &U, set: F)
+}
```

### `som`

```diff
+pub trait AddTo<Other> {
+    pub fn add_to<Self: AddTo, Other>(self: &mut Self, other: &Other)
+}
```

## v0.4.0

### `som::gpu`

```diff
 impl Texture {
-    pub fn sample(self: &Texture, uv: Vector<2, f32>) -> Color<4>
+    pub fn sample(self: &Texture, uv: Vector<2, f32>) -> Color<4, Screen>
 }
```

### `som::data`

```diff
- pub fn rgb(r: f32, g: f32, b: f32) -> Color<3>
+ pub fn rgb(r: f32, g: f32, b: f32) -> Color<3, Screen>
- pub fn rgb(hex: u32) -> Color<3>
+ pub fn rgb(hex: u32) -> Color<3, Screen>
- pub fn rgba(r: f32, g: f32, b: f32, a: f32) -> Color<4>
+ pub fn rgba(r: f32, g: f32, b: f32, a: f32) -> Color<4, Screen>
- pub fn rgba(color: Color<3>, a: f32) -> Color<4>
+ pub fn rgba(color: Color<3, Screen>, a: f32) -> Color<4, Screen>
+ pub enum ColorSpace { Linear, Screen }
+ pub fn linear(r: f32, g: f32, b: f32) -> Color<3, Linear>
+ pub fn hsv(hue: f32, saturation: f32, value: f32) -> Color<3, Screen>
+ pub fn oklch(lightness: f32, chroma: f32, hue: f32) -> Color<3, Screen>
 impl Color {
-    pub fn to_screen(self: &Color<3>) -> Color<3>
+    pub fn to_screen(self: &Color<3, Linear>) -> Color<3, Screen>
-    pub fn reinhard(self: &Color<3>) -> Color<3>
+    pub fn reinhard(self: &Color<3, Linear>) -> Color<3, Linear>
-    pub fn aces(self: &Color<3>) -> Color<3>
+    pub fn aces(self: &Color<3, Linear>) -> Color<3, Linear>
-    pub prop r<N: usize>(self: &Color<N>) -> f32
+    pub prop r<N: usize, S: ColorSpace>(self: &Color<N, S>) -> f32
-    pub prop g<N: usize>(self: &Color<N>) -> f32
+    pub prop g<N: usize, S: ColorSpace>(self: &Color<N, S>) -> f32
-    pub prop b<N: usize>(self: &Color<N>) -> f32
+    pub prop b<N: usize, S: ColorSpace>(self: &Color<N, S>) -> f32
-    pub prop luminance<N: usize>(self: &Color<N>) -> f32
+    pub prop luminance<N: usize, S: ColorSpace>(self: &Color<N, S>) -> f32
-    pub fn with_alpha<N: usize>(self: &Color<N>, alpha: f32) -> Color<4>
+    pub fn with_alpha<N: usize, S: ColorSpace>(self: &Color<N, S>, alpha: f32) -> Color<4, S>
-    pub prop a<N: usize>(self: &Color<N>) -> f32
+    pub prop a<N: usize, S: ColorSpace>(self: &Color<N, S>) -> f32
-    pub prop rr<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop rr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
-    pub prop rrr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop rrrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rrrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rrrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rrra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rrg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop rrgr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrgr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rrgg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrgg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rrgb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrgb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rrga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rrb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop rrbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rrbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rrbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rrba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rra<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop rrar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rrag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rrab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rrab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rraa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rraa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rg<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop rg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
-    pub prop rgr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rgr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop rgrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rgrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rgrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rgra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rgg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rgg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop rggr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rggr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rggg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rggg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rggb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rggb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rgga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rgb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rgb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop rgbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rgbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rgbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rgba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rga<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop rgar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rgag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rgab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rgaa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rgaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rb<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop rb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
-    pub prop rbr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop rbrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rbrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rbrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rbra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rbg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop rbgr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbgr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rbgg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbgg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rbgb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbgb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rbga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rbb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop rbbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rbbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rbbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rbba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rba<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop rbar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rbag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rbab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rbaa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rbaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop ra<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop ra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
-    pub prop rar<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop rarr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rarr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rarg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rarg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rarb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rarb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rara<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rara<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rag<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop ragr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ragr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop ragg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ragg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop ragb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ragb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop raga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop raga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rab<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop rab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop rabr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rabr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rabg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rabg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop rabb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop rabb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop raba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop raba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop raa<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop raa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop raar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop raar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop raag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop raag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop raab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop raab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop raaa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop raaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gr<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop gr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
-    pub prop grr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop grr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop grrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop grrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop grrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop grra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop grg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop grg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop grgr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grgr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop grgg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grgg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop grgb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grgb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop grga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop grb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop grb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop grbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop grbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop grbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop grba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gra<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop gra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop grar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop grag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop grab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop grab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop graa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop graa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gg<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop gg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
-    pub prop ggr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop ggr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop ggrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop ggrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop ggrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop ggra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop ggg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop ggg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop gggr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gggr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gggg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gggg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gggb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gggb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop ggga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop ggb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop ggb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop ggbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop ggbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop ggbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop ggba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gga<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop gga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop ggar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop ggag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop ggab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop ggaa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop ggaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gb<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop gb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
-    pub prop gbr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop gbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop gbrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gbrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gbrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gbra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gbg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop gbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop gbgr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbgr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gbgg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbgg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gbgb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbgb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gbga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gbb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop gbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop gbbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gbbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gbbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gbba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gba<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop gba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop gbar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gbag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gbab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gbaa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gbaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop ga<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop ga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
-    pub prop gar<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop gar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop garr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop garr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop garg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop garg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop garb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop garb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gara<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gara<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gag<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop gag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop gagr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gagr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gagg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gagg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gagb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gagb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gaga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gaga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gab<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop gab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop gabr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gabr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gabg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gabg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gabb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gabb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gaba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gaba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gaa<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop gaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop gaar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gaar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gaag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gaag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gaab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gaab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop gaaa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop gaaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop br<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop br<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
-    pub prop brr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop brr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop brrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop brrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop brrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop brra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop brg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop brg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop brgr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brgr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop brgg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brgg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop brgb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brgb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop brga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop brb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop brb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop brbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop brbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop brbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop brba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bra<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop bra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop brar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop brag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop brab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop brab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop braa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop braa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bg<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop bg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
-    pub prop bgr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop bgr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop bgrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bgrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bgrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bgra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bgg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop bgg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop bggr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bggr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bggg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bggg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bggb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bggb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bgga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bgb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop bgb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop bgbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bgbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bgbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bgba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bga<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop bga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop bgar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bgag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bgab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bgaa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bgaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bb<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop bb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
-    pub prop bbr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop bbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop bbrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bbrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bbrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bbra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bbg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop bbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop bbgr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbgr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bbgg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbgg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bbgb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbgb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bbga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bbb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop bbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop bbbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bbbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bbbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bbba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bba<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop bba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop bbar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bbag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bbab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bbaa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bbaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop ba<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop ba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
-    pub prop bar<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop bar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop barr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop barr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop barg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop barg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop barb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop barb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bara<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bara<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bag<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop bag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop bagr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bagr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bagg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bagg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bagb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop bagb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop baga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop baga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop bab<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop bab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop babr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop babr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop babg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop babg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop babb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop babb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop baba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop baba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop baa<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop baa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop baar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop baar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop baag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop baag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop baab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop baab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop baaa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop baaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop ar<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop ar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
-    pub prop arr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop arr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop arrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop arrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop arrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop arrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop arrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop arrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop arra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop arra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop arg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop arg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop argr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop argr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop argg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop argg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop argb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop argb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop arga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop arga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop arb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop arb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop arbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop arbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop arbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop arbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop arbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop arbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop arba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop arba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop ara<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop ara<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop arar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop arar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop arag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop arag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop arab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop arab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop araa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop araa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop ag<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop ag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
-    pub prop agr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop agr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop agrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop agrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop agrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop agra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop agg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop agg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop aggr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aggr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop aggg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aggg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop aggb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aggb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop agga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop agb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop agb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop agbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop agbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop agbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop agba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop aga<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop aga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop agar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop agag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop agab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop agaa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop agaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop ab<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop ab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
-    pub prop abr<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop abr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop abrr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop abrg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop abrb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop abra<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop abg<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop abg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop abgr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abgr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop abgg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abgg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop abgb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abgb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop abga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop abb<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop abb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop abbr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop abbg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop abbb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop abba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop aba<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop aba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop abar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop abag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop abab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop abaa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop abaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop aa<N: usize>(self: &Color<N>) -> Vector<2, f32>
+    pub prop aa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
-    pub prop aar<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop aar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop aarr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aarr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop aarg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aarg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop aarb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aarb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop aara<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aara<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop aag<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop aag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop aagr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aagr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop aagg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aagg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop aagb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aagb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop aaga<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aaga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop aab<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop aab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop aabr<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aabr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop aabg<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aabg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop aabb<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aabb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop aaba<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aaba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop aaa<N: usize>(self: &Color<N>) -> Color<3>
+    pub prop aaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
-    pub prop aaar<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aaar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop aaag<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aaag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop aaab<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aaab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
-    pub prop aaaa<N: usize>(self: &Color<N>) -> Color<4>
+    pub prop aaaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub fn to_linear(self: &Color<3, Screen>) -> Color<3, Linear>
 }
```

## v0.4.1

### Changed files

- `error.som`

## v0.5.0

### `som::gpu`

```diff
- pub struct Fragment { pub uv: Vector<2, f32>, pub color: Color<4>, pub position: Vector<4, f32>, pub size: Vector<2, f32> }
+ pub struct Fragment { pub uv: Vector<2, f32>, pub color: Color<Translucent>, pub position: Vector<4, f32>, pub size: Vector<2, f32> }
 impl Texture {
-    pub fn sample(self: &Texture, uv: Vector<2, f32>) -> Color<4, Screen>
+    pub fn sample(self: &Texture, uv: Vector<2, f32>) -> Color<Translucent, Screen>
 }
```

### `som::data`

```diff
- pub fn rgb(r: f32, g: f32, b: f32) -> Color<3, Screen>
+ pub fn rgb(r: f32, g: f32, b: f32) -> Color<Opaque, Screen>
- pub fn rgb(hex: u32) -> Color<3, Screen>
+ pub fn rgb(hex: u32) -> Color<Opaque, Screen>
- pub fn rgba(r: f32, g: f32, b: f32, a: f32) -> Color<4, Screen>
+ pub fn rgba(r: f32, g: f32, b: f32, a: f32) -> Color<Translucent, Screen>
- pub fn rgba(color: Color<3, Screen>, a: f32) -> Color<4, Screen>
+ pub fn rgba(color: Color<Opaque, Screen>, a: f32) -> Color<Translucent, Screen>
- pub fn linear(r: f32, g: f32, b: f32) -> Color<3, Linear>
+ pub fn linear(r: f32, g: f32, b: f32) -> Color<Opaque, Linear>
- pub fn hsv(hue: f32, saturation: f32, value: f32) -> Color<3, Screen>
+ pub fn hsv(hue: f32, saturation: f32, value: f32) -> Color<Opaque, Screen>
- pub fn oklch(lightness: f32, chroma: f32, hue: f32) -> Color<3, Screen>
+ pub fn oklch(lightness: f32, chroma: f32, hue: f32) -> Color<Opaque, Screen>
+ pub enum Alpha { Opaque, Translucent }
+ pub fn channels(alpha: Alpha) -> usize
 impl Color {
-    pub const TRANSPARENT: Color<4>
+    pub const TRANSPARENT: Color<Translucent>
-    pub fn to_linear(self: &Color<3, Screen>) -> Color<3, Linear>
+    pub fn to_linear(self: &Color<Opaque, Screen>) -> Color<Opaque, Linear>
-    pub fn to_screen(self: &Color<3, Linear>) -> Color<3, Screen>
+    pub fn to_screen(self: &Color<Opaque, Linear>) -> Color<Opaque, Screen>
-    pub fn reinhard(self: &Color<3, Linear>) -> Color<3, Linear>
+    pub fn reinhard(self: &Color<Opaque, Linear>) -> Color<Opaque, Linear>
-    pub fn aces(self: &Color<3, Linear>) -> Color<3, Linear>
+    pub fn aces(self: &Color<Opaque, Linear>) -> Color<Opaque, Linear>
-    pub prop r<N: usize, S: ColorSpace>(self: &Color<N, S>) -> f32
+    pub prop r<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> f32
-    pub prop g<N: usize, S: ColorSpace>(self: &Color<N, S>) -> f32
+    pub prop g<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> f32
-    pub prop b<N: usize, S: ColorSpace>(self: &Color<N, S>) -> f32
+    pub prop b<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> f32
-    pub prop luminance<N: usize, S: ColorSpace>(self: &Color<N, S>) -> f32
+    pub prop luminance<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> f32
-    pub fn with_alpha<N: usize, S: ColorSpace>(self: &Color<N, S>, alpha: f32) -> Color<4, S>
+    pub fn with_alpha<A: Alpha, S: ColorSpace>(self: &Color<A, S>, alpha: f32) -> Color<Translucent, S>
-    pub prop a<N: usize, S: ColorSpace>(self: &Color<N, S>) -> f32
+    pub prop a<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> f32
-    pub prop rr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
+    pub prop rr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Vector<2, f32>
-    pub prop rrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop rrr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop rrrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rrrr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rrrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rrrg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rrrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rrrb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rrra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rrra<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop rrg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop rrgr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rrgr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rrgg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rrgg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rrgb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rrgb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rrga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rrga<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop rrb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop rrbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rrbr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rrbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rrbg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rrbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rrbb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rrba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rrba<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop rra<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop rrar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rrar<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rrag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rrag<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rrab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rrab<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rraa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rraa<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
+    pub prop rg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Vector<2, f32>
-    pub prop rgr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop rgr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop rgrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rgrr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rgrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rgrg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rgrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rgrb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rgra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rgra<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rgg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop rgg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop rggr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rggr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rggg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rggg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rggb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rggb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rgga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rgga<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rgb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop rgb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop rgbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rgbr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rgbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rgbg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rgbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rgbb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rgba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rgba<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop rga<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop rgar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rgar<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rgag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rgag<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rgab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rgab<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rgaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rgaa<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
+    pub prop rb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Vector<2, f32>
-    pub prop rbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop rbr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop rbrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rbrr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rbrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rbrg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rbrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rbrb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rbra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rbra<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop rbg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop rbgr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rbgr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rbgg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rbgg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rbgb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rbgb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rbga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rbga<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop rbb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop rbbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rbbr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rbbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rbbg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rbbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rbbb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rbba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rbba<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop rba<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop rbar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rbar<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rbag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rbag<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rbab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rbab<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rbaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rbaa<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop ra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
+    pub prop ra<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Vector<2, f32>
-    pub prop rar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop rar<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop rarr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rarr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rarg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rarg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rarb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rarb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rara<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rara<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop rag<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop ragr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop ragr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop ragg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop ragg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop ragb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop ragb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop raga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop raga<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop rab<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop rabr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rabr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rabg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rabg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop rabb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop rabb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop raba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop raba<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop raa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop raa<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop raar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop raar<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop raag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop raag<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop raab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop raab<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop raaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop raaa<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
+    pub prop gr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Vector<2, f32>
-    pub prop grr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop grr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop grrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop grrr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop grrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop grrg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop grrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop grrb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop grra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop grra<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop grg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop grg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop grgr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop grgr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop grgg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop grgg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop grgb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop grgb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop grga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop grga<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop grb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop grb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop grbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop grbr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop grbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop grbg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop grbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop grbb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop grba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop grba<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop gra<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop grar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop grar<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop grag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop grag<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop grab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop grab<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop graa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop graa<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
+    pub prop gg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Vector<2, f32>
-    pub prop ggr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop ggr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop ggrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop ggrr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop ggrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop ggrg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop ggrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop ggrb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop ggra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop ggra<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop ggg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop ggg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop gggr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gggr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gggg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gggg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gggb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gggb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop ggga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop ggga<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop ggb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop ggb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop ggbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop ggbr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop ggbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop ggbg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop ggbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop ggbb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop ggba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop ggba<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop gga<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop ggar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop ggar<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop ggag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop ggag<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop ggab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop ggab<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop ggaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop ggaa<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
+    pub prop gb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Vector<2, f32>
-    pub prop gbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop gbr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop gbrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gbrr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gbrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gbrg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gbrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gbrb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gbra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gbra<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop gbg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop gbgr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gbgr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gbgg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gbgg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gbgb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gbgb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gbga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gbga<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop gbb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop gbbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gbbr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gbbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gbbg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gbbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gbbb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gbba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gbba<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop gba<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop gbar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gbar<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gbag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gbag<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gbab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gbab<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gbaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gbaa<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop ga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
+    pub prop ga<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Vector<2, f32>
-    pub prop gar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop gar<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop garr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop garr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop garg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop garg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop garb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop garb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gara<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gara<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop gag<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop gagr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gagr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gagg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gagg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gagb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gagb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gaga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gaga<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop gab<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop gabr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gabr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gabg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gabg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gabb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gabb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gaba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gaba<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop gaa<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop gaar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gaar<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gaag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gaag<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gaab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gaab<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop gaaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop gaaa<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop br<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
+    pub prop br<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Vector<2, f32>
-    pub prop brr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop brr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop brrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop brrr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop brrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop brrg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop brrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop brrb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop brra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop brra<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop brg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop brg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop brgr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop brgr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop brgg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop brgg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop brgb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop brgb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop brga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop brga<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop brb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop brb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop brbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop brbr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop brbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop brbg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop brbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop brbb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop brba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop brba<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop bra<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop brar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop brar<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop brag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop brag<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop brab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop brab<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop braa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop braa<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
+    pub prop bg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Vector<2, f32>
-    pub prop bgr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop bgr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop bgrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bgrr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bgrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bgrg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bgrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bgrb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bgra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bgra<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bgg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop bgg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop bggr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bggr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bggg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bggg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bggb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bggb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bgga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bgga<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bgb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop bgb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop bgbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bgbr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bgbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bgbg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bgbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bgbb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bgba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bgba<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop bga<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop bgar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bgar<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bgag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bgag<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bgab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bgab<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bgaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bgaa<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
+    pub prop bb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Vector<2, f32>
-    pub prop bbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop bbr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop bbrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bbrr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bbrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bbrg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bbrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bbrb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bbra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bbra<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop bbg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop bbgr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bbgr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bbgg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bbgg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bbgb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bbgb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bbga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bbga<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop bbb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop bbbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bbbr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bbbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bbbg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bbbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bbbb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bbba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bbba<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop bba<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop bbar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bbar<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bbag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bbag<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bbab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bbab<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bbaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bbaa<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop ba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
+    pub prop ba<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Vector<2, f32>
-    pub prop bar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop bar<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop barr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop barr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop barg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop barg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop barb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop barb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bara<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bara<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop bag<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop bagr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bagr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bagg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bagg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bagb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop bagb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop baga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop baga<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop bab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop bab<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop babr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop babr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop babg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop babg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop babb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop babb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop baba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop baba<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop baa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop baa<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop baar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop baar<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop baag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop baag<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop baab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop baab<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop baaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop baaa<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop ar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
+    pub prop ar<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Vector<2, f32>
-    pub prop arr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop arr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop arrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop arrr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop arrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop arrg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop arrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop arrb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop arra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop arra<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop arg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop arg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop argr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop argr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop argg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop argg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop argb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop argb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop arga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop arga<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop arb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop arb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop arbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop arbr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop arbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop arbg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop arbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop arbb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop arba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop arba<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop ara<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop ara<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop arar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop arar<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop arag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop arag<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop arab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop arab<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop araa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop araa<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop ag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
+    pub prop ag<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Vector<2, f32>
-    pub prop agr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop agr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop agrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop agrr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop agrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop agrg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop agrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop agrb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop agra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop agra<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop agg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop agg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop aggr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop aggr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop aggg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop aggg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop aggb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop aggb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop agga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop agga<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop agb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop agb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop agbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop agbr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop agbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop agbg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop agbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop agbb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop agba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop agba<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop aga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop aga<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop agar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop agar<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop agag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop agag<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop agab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop agab<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop agaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop agaa<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop ab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
+    pub prop ab<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Vector<2, f32>
-    pub prop abr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop abr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop abrr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop abrr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop abrg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop abrg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop abrb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop abrb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop abra<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop abra<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop abg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop abg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop abgr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop abgr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop abgg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop abgg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop abgb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop abgb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop abga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop abga<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop abb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop abb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop abbr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop abbr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop abbg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop abbg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop abbb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop abbb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop abba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop abba<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop aba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop aba<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop abar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop abar<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop abag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop abag<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop abab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop abab<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop abaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop abaa<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop aa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Vector<2, f32>
+    pub prop aa<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Vector<2, f32>
-    pub prop aar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop aar<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop aarr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop aarr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop aarg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop aarg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop aarb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop aarb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop aara<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop aara<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop aag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop aag<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop aagr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop aagr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop aagg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop aagg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop aagb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop aagb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop aaga<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop aaga<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop aab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop aab<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop aabr<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop aabr<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop aabg<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop aabg<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop aabb<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop aabb<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop aaba<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop aaba<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop aaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<3, S>
+    pub prop aaa<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Opaque, S>
-    pub prop aaar<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop aaar<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop aaag<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop aaag<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop aaab<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop aaab<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
-    pub prop aaaa<N: usize, S: ColorSpace>(self: &Color<N, S>) -> Color<4, S>
+    pub prop aaaa<A: Alpha, S: ColorSpace>(self: &Color<A, S>) -> Color<Translucent, S>
 }
```

## v0.5.1

### Changed files

- `gpu/gpu.som`

## v0.6.0

### `som`

```diff
- pub fn on_fail(failure: &Failure)
+ pub fn print_failure(failure: &Failure)
```

## v0.6.1

### Changed files

- `builtins.som`
- `data/color.som`
- `data/string.som`
- `parse.som`

## v0.6.2

### `som::data`

```diff
 impl char {
+    pub fn from_hex(digit: u4) -> char
 }
```


use std::borrow::Cow;

/// A built-in type: an integer of any width, `u8`, `i32`, `u12`; a float; `bool`, `char`,
/// text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Primitive {
    Int(IntTy),
    F32,
    F64,
    Bool,
    Char,
    /// Text, a view of bytes that live elsewhere.
    Str,
    /// A pointer to text ending in a zero byte, for C.
    CStr,
}

impl Primitive {
    pub const I8: Primitive = Primitive::Int(IntTy::I8);
    pub const I16: Primitive = Primitive::Int(IntTy::I16);
    pub const I32: Primitive = Primitive::Int(IntTy::I32);
    pub const I64: Primitive = Primitive::Int(IntTy::I64);
    pub const I128: Primitive = Primitive::Int(IntTy::I128);
    #[allow(non_upper_case_globals)]
    pub const ISize: Primitive = Primitive::Int(IntTy::ISize);
    pub const U8: Primitive = Primitive::Int(IntTy::U8);
    pub const U16: Primitive = Primitive::Int(IntTy::U16);
    pub const U32: Primitive = Primitive::Int(IntTy::U32);
    pub const U64: Primitive = Primitive::Int(IntTy::U64);
    pub const U128: Primitive = Primitive::Int(IntTy::U128);
    #[allow(non_upper_case_globals)]
    pub const USize: Primitive = Primitive::Int(IntTy::USize);

    pub fn name(self) -> Cow<'static, str> {
        match self {
            Primitive::Int(int) => int.name(),
            Primitive::F32 => "f32".into(),
            Primitive::F64 => "f64".into(),
            Primitive::Bool => "bool".into(),
            Primitive::Char => "char".into(),
            Primitive::Str => "str".into(),
            Primitive::CStr => "cstr".into(),
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        if let Some(int) = IntTy::from_name(name) {
            return Some(Primitive::Int(int));
        }
        Some(match name {
            "f32" => Primitive::F32,
            "f64" => Primitive::F64,
            "bool" => Primitive::Bool,
            "char" => Primitive::Char,
            "str" => Primitive::Str,
            "cstr" => Primitive::CStr,
            _ => return None,
        })
    }

    pub fn int(self) -> Option<IntTy> {
        match self {
            Primitive::Int(int) => Some(int),
            _ => None,
        }
    }

    pub fn float(self) -> Option<FloatTy> {
        match self {
            Primitive::F32 => Some(FloatTy::F32),
            Primitive::F64 => Some(FloatTy::F64),
            _ => None,
        }
    }
}

/// An integer type: `u8`, `i32`, or any width from 1 to 128 bits, Zig's way, `u4`, `u12`,
/// `i7`; or `usize` and `isize`, as wide as a pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct IntTy {
    signed: bool,
    bits: u8,
    /// `usize` or `isize`.
    pointer: bool,
}

impl IntTy {
    pub const I8: IntTy = IntTy::of(true, 8);
    pub const I16: IntTy = IntTy::of(true, 16);
    pub const I32: IntTy = IntTy::of(true, 32);
    pub const I64: IntTy = IntTy::of(true, 64);
    pub const I128: IntTy = IntTy::of(true, 128);
    #[allow(non_upper_case_globals)]
    pub const ISize: IntTy = IntTy {
        signed: true,
        bits: 64,
        pointer: true,
    };
    pub const U8: IntTy = IntTy::of(false, 8);
    pub const U16: IntTy = IntTy::of(false, 16);
    pub const U32: IntTy = IntTy::of(false, 32);
    pub const U64: IntTy = IntTy::of(false, 64);
    pub const U128: IntTy = IntTy::of(false, 128);
    #[allow(non_upper_case_globals)]
    pub const USize: IntTy = IntTy {
        signed: false,
        bits: 64,
        pointer: true,
    };

    /// The ones C has a type for, which the standard library implements its traits for one
    /// by one.
    pub const ALL: &'static [IntTy] = &[
        IntTy::I8,
        IntTy::I16,
        IntTy::I32,
        IntTy::I64,
        IntTy::I128,
        IntTy::ISize,
        IntTy::U8,
        IntTy::U16,
        IntTy::U32,
        IntTy::U64,
        IntTy::U128,
        IntTy::USize,
    ];

    /// The widest an integer can be.
    pub const MAX_BITS: u32 = 128;

    /// `signed` and `bits` wide, from 1 to 128.
    pub const fn of(signed: bool, bits: u8) -> IntTy {
        IntTy {
            signed,
            bits,
            pointer: false,
        }
    }

    /// `u8`, `i32`, `u12`, `usize`. A width past 128, or of 0, is none.
    pub fn from_name(name: &str) -> Option<IntTy> {
        match name {
            "usize" => return Some(IntTy::USize),
            "isize" => return Some(IntTy::ISize),
            _ => {}
        }
        let (signed, digits) = match name.split_at_checked(1)? {
            ("u", digits) => (false, digits),
            ("i", digits) => (true, digits),
            _ => return None,
        };
        // `u08` isn't a type: one way to write each.
        if digits.starts_with('0') || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let bits: u32 = digits.parse().ok()?;
        (1..=IntTy::MAX_BITS)
            .contains(&bits)
            .then(|| IntTy::of(signed, bits as u8))
    }

    pub fn name(self) -> Cow<'static, str> {
        match self {
            IntTy::USize => "usize".into(),
            IntTy::ISize => "isize".into(),
            IntTy::I8 => "i8".into(),
            IntTy::I16 => "i16".into(),
            IntTy::I32 => "i32".into(),
            IntTy::I64 => "i64".into(),
            IntTy::I128 => "i128".into(),
            IntTy::U8 => "u8".into(),
            IntTy::U16 => "u16".into(),
            IntTy::U32 => "u32".into(),
            IntTy::U64 => "u64".into(),
            IntTy::U128 => "u128".into(),
            _ => format!("{}{}", if self.signed { 'i' } else { 'u' }, self.bits).into(),
        }
    }

    pub fn is_signed(self) -> bool {
        self.signed
    }

    /// `isize` and `usize` count as 64 bits, the widest a pointer can be, so a value that
    /// fits on one target fits on all.
    pub fn bits(self) -> u32 {
        self.bits as u32
    }

    /// Whether every value of this type is one of `to` too, on every target: `usize` counts as
    /// 32 bits when converted to and 64 when converted from.
    pub fn widens_to(self, to: IntTy) -> bool {
        if self == to {
            return true;
        }
        let from_bits = self.bits();
        let to_bits = if to.pointer { 32 } else { to.bits() };
        match (self.signed, to.signed) {
            (false, false) | (true, true) => to_bits >= from_bits,
            (false, true) => to_bits > from_bits,
            (true, false) => false,
        }
    }

    /// Whether it's `usize` or `isize`, as wide as a pointer.
    pub fn is_pointer_sized(self) -> bool {
        self.pointer
    }

    /// Whether C has a type exactly this wide: `u12` is kept in a `uint16_t`, and wraps at
    /// its own width.
    pub fn is_standard(self) -> bool {
        self.pointer || matches!(self.bits, 8 | 16 | 32 | 64 | 128)
    }

    /// The type C keeps it in: as signed, and the next width up it has, `u16` for `u12`.
    pub fn storage(self) -> IntTy {
        if self.is_standard() {
            return self;
        }
        let bits = match self.bits {
            ..=8 => 8,
            ..=16 => 16,
            ..=32 => 32,
            ..=64 => 64,
            _ => 128,
        };
        IntTy::of(self.signed, bits)
    }

    pub fn min(self) -> i128 {
        match self.is_signed() {
            true => i128::MIN >> (128 - self.bits()),
            false => 0,
        }
    }

    pub fn max(self) -> u128 {
        let magnitude = self.bits() - self.is_signed() as u32;
        u128::MAX >> (128 - magnitude)
    }

    /// `n` wrapped to this width, as adding past the largest does: `16` of a `u4` is `0`,
    /// `8` of an `i4` is `-8`.
    pub fn wrap(self, n: i128) -> i128 {
        let shift = 128 - self.bits();
        match self.is_signed() {
            true => (n << shift) >> shift,
            false => ((n as u128) << shift >> shift) as i128,
        }
    }
}

crate::named_enum! {
    pub enum FloatTy {
        F32 = "f32",
        F64 = "f64",
    }
}

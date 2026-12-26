use super::Machine;
use crate::foreign;
use crate::memory::{Byte, Unreadable, decode, encode};
use crate::*;
use som_base::Span;
use som_mir::layout;

impl Machine<'_, '_> {
    /// Where `place` is, in the innermost frame, and its type.
    pub(crate) fn loc(&self, place: &Place, span: &Span) -> Result<(Loc, TypeId), Stop> {
        let frame = self.frames.len() - 1;
        let mir = self.mir();
        let body = mir.funcs[self.frames[frame].func]
            .body
            .as_ref()
            .expect("a body");
        let mut ty = body.locals[place.local].ty;
        let mut loc = Loc::local(frame, place.local);
        // Just past a slice's `*`: an index counts from where its elements start.
        let mut in_slice = false;
        for &projection in &place.projection {
            let projected = mir.project(ty, projection).expect("checked places");
            match projection {
                Projection::Field(i) => loc = self.part(loc, ty, i, span)?,
                Projection::Index(local) => {
                    let i = count(&self.frames[frame].locals[local.index()], span)?;
                    loc = match in_slice {
                        true => self.step(&loc, i, projected, span)?,
                        false => self.part(loc, ty, i, span)?,
                    };
                }
                Projection::Deref => match self.read(&loc, ty, span)? {
                    Value::Ref(target) => loc = target,
                    Value::Slice {
                        start: Some(start), ..
                    } => {
                        loc = start;
                        in_slice = true;
                        ty = projected;
                        continue;
                    }
                    Value::Null | Value::Uninit | Value::Slice { start: None, .. } => {
                        return out_of_bounds(span);
                    }
                    _ => return unsupported("this kind of reference", span),
                },
            }
            ty = projected;
            in_slice = false;
        }
        Ok((loc, ty))
    }

    /// Part `i` of the value of type `ty` at `loc`: a field, or an array's element.
    pub(crate) fn part(
        &self,
        mut loc: Loc,
        ty: TypeId,
        i: usize,
        span: &Span,
    ) -> Result<Loc, Stop> {
        match &mut loc.root {
            Root::Local { .. } => loc.path.push(i),
            Root::Heap { offset, .. } | Root::Foreign { address: offset } => {
                match layout(self.mir(), ty) {
                    Some(layout) if i < layout.parts.len() => *offset += layout.parts[i].1,
                    Some(_) => return out_of_bounds(span),
                    None => return unsupported("memory holding a value of this type", span),
                }
            }
        }
        Ok(loc)
    }

    /// `loc` as a pointer to a `ty`: one to all of a local's array, `&mut rows as * as *T`, is to
    /// its first element, which is in the same place.
    fn first_of(&self, loc: &Loc, ty: TypeId) -> Loc {
        let mut first = loc.clone();
        let Root::Local { frame, local } = loc.root else {
            return first;
        };
        let mut own = self.local_part_ty(frame, local, &loc.path);
        while let Some(at) = own {
            if at == ty {
                return first;
            }
            own = match self.mir().types.get(at) {
                Ty::Array { element, .. } => Some(*element),
                _ => None,
            };
            first.path.push(0);
        }
        loc.clone()
    }

    /// `n` elements of type `element` on from `loc`: in its allocation, or its array.
    pub(crate) fn step(
        &self,
        loc: &Loc,
        n: usize,
        element: TypeId,
        span: &Span,
    ) -> Result<Loc, Stop> {
        let mut loc = self.first_of(loc, element);
        match (&mut loc.root, loc.path.last_mut()) {
            (Root::Heap { offset, .. } | Root::Foreign { address: offset }, _) => {
                match layout(self.mir(), element) {
                    Some(layout) => *offset = offset.wrapping_add(n * layout.size),
                    None => return unsupported("memory holding a value of this type", span),
                }
            }
            (_, Some(last)) => *last += n,
            (Root::Local { .. }, None) if n == 0 => {}
            (Root::Local { .. }, None) => return out_of_bounds(span),
        }
        Ok(loc)
    }

    pub(crate) fn bytes(
        &self,
        alloc: usize,
        offset: usize,
        size: usize,
        span: &Span,
    ) -> Result<&[Byte], Stop> {
        match self.heap.get(alloc) {
            Some(Some(bytes)) if offset + size <= bytes.len() => Ok(&bytes[offset..offset + size]),
            _ => out_of_bounds(span),
        }
    }

    pub(crate) fn read(&self, loc: &Loc, ty: TypeId, span: &Span) -> Result<Value, Stop> {
        let loc = &self.first_of(&self.unpinned(loc), ty);
        match &loc.root {
            &Root::Foreign { address } => {
                let Some(layout) = layout(self.mir(), ty) else {
                    return unsupported("memory holding a value of this type", span);
                };
                let bytes: Vec<Byte> = (foreign::read_real(address, layout.size).into_iter())
                    .map(Byte::Data)
                    .collect();
                decode(self.mir(), &bytes, ty)
                    .or_else(|_| unsupported("memory holding a value of this type", span))
            }
            Root::Local { frame, local } => {
                let value = &self.frames[*frame].locals[local.index()];
                let read = self.read_part(value, &loc.path, ty, span)?;
                // A `*` slot read as something else, holding what came in as a pointer's
                // bytes: a small value an `any` keeps, copied from the heap.
                let pointer = self.mir().types.pointer;
                let own = self.local_part_ty(*frame, *local, &loc.path);
                let raw = matches!(stored(value, &loc.path), Some(Value::Raw(..)));
                if own == Some(pointer) && !is_pointer(self.mir(), ty) && !raw {
                    if matches!(read, Value::Uninit) {
                        return Ok(read);
                    }
                    let Some(bytes) = encode(self.mir(), &read, pointer) else {
                        return unsupported("memory holding a value of this type", span);
                    };
                    return self.decoded(&bytes, ty, span);
                }
                Ok(read)
            }
            Root::Heap { alloc, offset } => {
                let Some(layout) = layout(self.mir(), ty) else {
                    return unsupported("memory holding a value of this type", span);
                };
                let bytes = self.bytes(*alloc, *offset, layout.size, span)?;
                decode(self.mir(), bytes, ty).or_else(|e| match e {
                    Unreadable::Type => unsupported("memory holding a value of this type", span),
                    Unreadable::Pointer => unsupported("a pointer's bytes as something else", span),
                })
            }
        }
    }

    pub(crate) fn write(
        &mut self,
        loc: &Loc,
        ty: TypeId,
        value: Value,
        span: &Span,
    ) -> Result<(), Stop> {
        let loc = &self.first_of(&self.unpinned(loc), ty);
        match &loc.root {
            &Root::Foreign { address } => {
                let Some(bytes) = encode(self.mir(), &value, ty) else {
                    return unsupported("memory holding a value of this type", span);
                };
                let host = self.host_bytes(&bytes, span)?;
                foreign::write_real(address, &host);
                Ok(())
            }
            Root::Local { frame, local } => {
                let (frame, local) = (*frame, *local);
                // A small value an `any` keeps where a pointer would be: its bytes.
                let value = match self.local_part_ty(frame, local, &loc.path) {
                    Some(own) if own == self.mir().types.pointer && !is_pointer(self.mir(), ty) => {
                        match encode(self.mir(), &value, ty) {
                            Some(bytes) => Value::Raw(bytes, ty),
                            None => return unsupported("memory holding a value of this type", span),
                        }
                    }
                    _ => value,
                };
                let mir = self.mir();
                let slot = &mut self.frames[frame].locals[local.index()];
                write_part(mir, slot, &loc.path, value, span)
            }
            &Root::Heap { alloc, offset } => {
                let Some(bytes) = encode(self.mir(), &value, ty) else {
                    return unsupported("memory holding a value of this type", span);
                };
                match self.heap.get_mut(alloc) {
                    Some(Some(memory)) if offset + bytes.len() <= memory.len() => {
                        memory[offset..offset + bytes.len()].clone_from_slice(&bytes);
                        Ok(())
                    }
                    _ => out_of_bounds(span),
                }
            }
        }
    }

    /// Part `path` of a local's `value`, as a `ty`. A part kept as bytes is read through
    /// the type it was written as, or as `ty` where that's all of it.
    fn read_part(&self, value: &Value, path: &[usize], ty: TypeId, span: &Span) -> Result<Value, Stop> {
        let mut value = value;
        for (k, &i) in path.iter().enumerate() {
            value = match (value, i) {
                (Value::Raw(bytes, written), _) => {
                    let whole = self.decoded(bytes, *written, span)?;
                    return self.read_part(&whole, &path[k..], ty, span);
                }
                (Value::Agg(parts), _) => parts.get(i).unwrap_or(&Value::Uninit),
                (Value::Uninit, _) => &Value::Uninit,
                // A slice's reference holds where its elements start, and how many.
                (Value::Slice { start, .. }, 0) => {
                    return Ok(start.clone().map_or(Value::Null, Value::Ref));
                }
                (Value::Slice { len, .. }, 1) => return Ok(Value::Int(*len as i128)),
                _ => return unsupported("this kind of value's parts", span),
            };
        }
        match value {
            Value::Raw(bytes, _) => self.decoded(bytes, ty, span),
            value => Ok(value.clone()),
        }
    }

    /// `bytes` read as a `ty`, as many as it takes.
    fn decoded(&self, bytes: &[Byte], ty: TypeId, span: &Span) -> Result<Value, Stop> {
        let Some(layout) = layout(self.mir(), ty) else {
            return unsupported("memory holding a value of this type", span);
        };
        let mut bytes = bytes.to_vec();
        bytes.resize(layout.size.max(bytes.len()), Byte::Uninit);
        decode(self.mir(), &bytes, ty).or_else(|e| match e {
            Unreadable::Type => unsupported("memory holding a value of this type", span),
            Unreadable::Pointer => unsupported("a pointer's bytes as something else", span),
        })
    }

    /// `n` bytes on from `loc`, in a local, which has no bytes of its own: the part of it that starts
    /// there. `n` is a `usize`, so what's before `loc` is past half of them.
    pub(crate) fn bytes_on(&self, loc: &Loc, n: i128, span: &Span) -> Result<Loc, Stop> {
        const WITHIN: &str = "a pointer to part of a value in a local";
        let Root::Local { frame, local } = loc.root else {
            return unsupported("this pointer", span);
        };
        let bits = 8 * self.pointer();
        let mut n = if n >= 1 << (bits - 1) { n - (1 << bits) } else { n };
        if n == 0 {
            return Ok(loc.clone());
        }
        let body = self.mir().funcs[self.frames[frame].func].body.as_ref().expect("a body");
        // Each part on the way to it: its type, and where it starts in the one it's in.
        let mut ty = body.locals[local].ty;
        let mut within = Vec::new();
        for &i in &loc.path {
            let Some((part, offset)) = self.part_at(ty, i) else {
                return unsupported(WITHIN, span);
            };
            within.push((ty, offset));
            ty = part;
        }
        let mut path = loc.path.clone();
        // Out to what the byte is in; or, if nothing is, an array that ends there.
        let mut ends = None;
        loop {
            let size = self.size(ty, span)?;
            if n >= 0 && n < size {
                break;
            }
            if n == size && ends.is_none() && matches!(self.mir().types.get(ty), Ty::Array { .. }) {
                ends = Some((path.clone(), ty, n));
            }
            if let Some((whole, offset)) = within.pop() {
                path.pop();
                n += offset;
                ty = whole;
            } else if let Some(end) = ends {
                (path, ty, n) = end;
                break;
            } else {
                return out_of_bounds(span);
            }
        }
        // And in to what starts there.
        while n > 0 {
            let i = match *self.mir().types.get(ty) {
                Ty::Array { element, .. } => usize::try_from(n / self.size(element, span)?).ok(),
                _ => layout(self.mir(), ty).and_then(|l| {
                    l.parts.iter().rposition(|&(part, at)| {
                        at as i128 <= n && !matches!(self.mir().types.get(part), Ty::Unit | Ty::FnItem(..))
                    })
                }),
            };
            let Some((i, (part, offset))) = i.and_then(|i| Some((i, self.part_at(ty, i)?))) else {
                return unsupported(WITHIN, span);
            };
            path.push(i);
            n -= offset;
            ty = part;
        }
        Ok(Loc { root: loc.root.clone(), path })
    }

    /// Part `i` of a `ty`, and the byte it starts at.
    fn part_at(&self, ty: TypeId, i: usize) -> Option<(TypeId, i128)> {
        match *self.mir().types.get(ty) {
            Ty::Array { element, .. } => {
                Some((element, i as i128 * layout(self.mir(), element)?.size as i128))
            }
            _ => layout(self.mir(), ty)?.parts.get(i).map(|&(part, at)| (part, at as i128)),
        }
    }

    fn size(&self, ty: TypeId, span: &Span) -> Result<i128, Stop> {
        match layout(self.mir(), ty) {
            Some(layout) => Ok(layout.size as i128),
            None => unsupported("memory holding a value of this type", span),
        }
    }

    /// The type of part `path` of a local, where it's a struct's field or an array's
    /// element all the way down.
    fn local_part_ty(&self, frame: usize, local: Local, path: &[usize]) -> Option<TypeId> {
        let mir = self.mir();
        let body = mir.funcs[self.frames[frame].func].body.as_ref()?;
        let mut ty = body.locals[local].ty;
        for &i in path {
            ty = match mir.types.get(ty) {
                Ty::Struct(def, args) if mir.struct_def(*def, args).variants.is_none() => {
                    mir.struct_def(*def, args).fields.get(i)?.1
                }
                Ty::Array { element, .. } => *element,
                _ => return None,
            };
        }
        Some(ty)
    }

    pub(crate) fn allocate(&mut self, bytes: Vec<Byte>) -> Loc {
        self.heap_bytes += bytes.len();
        self.heap.push(Some(bytes));
        Loc::heap(self.heap.len() - 1, 0)
    }

    /// Whether the heap may grow from `old` bytes of one allocation to `new`: a stop, if
    /// that's more than it may hold.
    pub(crate) fn room(&self, old: usize, new: Option<usize>, span: &Span) -> Result<usize, Stop> {
        match new {
            Some(new) if self.heap_bytes - old + new <= self.memory_limit => Ok(new),
            _ => Err(Stop::Report(Fault::TooMuchMemory(self.memory_limit), span.clone())),
        }
    }

    /// Byte `n` on from `loc`. In a local, that's element `n` of an array of bytes.
    pub(crate) fn byte(&self, loc: &Loc, n: usize, span: &Span) -> Result<Byte, Stop> {
        let loc = &self.unpinned(loc);
        match &loc.root {
            &Root::Foreign { address } => Ok(Byte::Data(
                foreign::read_real(address.wrapping_add(n), 1)[0],
            )),
            &Root::Heap { alloc, offset } => Ok(self.bytes(alloc, offset + n, 1, span)?[0].clone()),
            Root::Local { .. } => {
                let at = self.step(loc, n, self.mir().types.u8, span)?;
                match self.read(&at, self.mir().types.u8, span)? {
                    Value::Int(b) => Ok(Byte::Data(b as u8)),
                    Value::Uninit => Ok(Byte::Uninit),
                    _ => unsupported("this kind of value as bytes", span),
                }
            }
        }
    }

    pub(crate) fn set_byte(
        &mut self,
        loc: &Loc,
        n: usize,
        byte: Byte,
        span: &Span,
    ) -> Result<(), Stop> {
        let loc = &self.unpinned(loc);
        match &loc.root {
            &Root::Foreign { address } => {
                let b = self.host_bytes(&[byte], span)?[0];
                foreign::write_real(address.wrapping_add(n), &[b]);
                Ok(())
            }
            &Root::Heap { alloc, offset } => match self.heap.get_mut(alloc) {
                Some(Some(memory)) if offset + n < memory.len() => {
                    memory[offset + n] = byte;
                    Ok(())
                }
                _ => out_of_bounds(span),
            },
            Root::Local { .. } => {
                let u8 = self.mir().types.u8;
                let at = self.step(loc, n, u8, span)?;
                let value = match byte {
                    Byte::Data(b) => Value::Int(b as i128),
                    Byte::Uninit => Value::Uninit,
                    Byte::Ptr(..) | Byte::Func(..) => {
                        return unsupported("a pointer's bytes in a local", span);
                    }
                };
                self.write(&at, u8, value, span)
            }
        }
    }

    /// The bytes of C text at `loc`, up to its zero byte.
    pub(crate) fn c_text(&self, loc: &Loc, span: &Span) -> Result<Vec<u8>, Stop> {
        let mut text = Vec::new();
        loop {
            match self.byte(loc, text.len(), span)? {
                Byte::Data(0) => return Ok(text),
                Byte::Data(b) => text.push(b),
                _ => return unsupported("text that isn't bytes", span),
            }
        }
    }

    pub(crate) fn data(&self, loc: &Loc, n: usize, span: &Span) -> Result<Vec<u8>, Stop> {
        (0..n)
            .map(|i| match self.byte(loc, i, span)? {
                Byte::Data(b) => Ok(b),
                Byte::Uninit => unsupported("memory before it's written", span),
                Byte::Ptr(..) | Byte::Func(..) => unsupported("a pointer's bytes as data", span),
            })
            .collect()
    }
}

/// Whether `ty` is held as a pointer: what a `*` slot holds as itself.
fn is_pointer(mir: &Mir, ty: TypeId) -> bool {
    matches!(
        mir.types.get(ty),
        Ty::Pointer | Ty::Ptr(_) | Ty::Ref { .. } | Ty::Fn { .. } | Ty::CStr
    )
}

/// Writes `value` at part `path` of `slot`. Into a part kept as bytes, through the type it
/// was written as, and kept as bytes again.
fn write_part(mir: &Mir, slot: &mut Value, path: &[usize], value: Value, span: &Span) -> Result<(), Stop> {
    let Some((&i, rest)) = path.split_first() else {
        *slot = value;
        return Ok(());
    };
    if let Value::Raw(bytes, written) = slot {
        let written = *written;
        let mut whole = match decode(mir, bytes, written) {
            Ok(whole) => whole,
            Err(_) => return unsupported("memory holding a value of this type", span),
        };
        write_part(mir, &mut whole, path, value, span)?;
        match encode(mir, &whole, written) {
            Some(bytes) => *slot = Value::Raw(bytes, written),
            None => return unsupported("memory holding a value of this type", span),
        }
        return Ok(());
    }
    if matches!(slot, Value::Uninit) {
        *slot = Value::Agg(Vec::new());
    }
    match slot {
        Value::Agg(parts) => {
            if parts.len() <= i {
                parts.resize(i + 1, Value::Uninit);
            }
            write_part(mir, &mut parts[i], rest, value, span)
        }
        _ => unsupported("changing part of a slice's reference", span),
    }
}

/// What's kept at part `path` of `value`, if it's there as it is: no bytes on the way.
fn stored<'v>(value: &'v Value, path: &[usize]) -> Option<&'v Value> {
    let mut value = value;
    for &i in path {
        value = match value {
            Value::Agg(parts) => parts.get(i)?,
            _ => return None,
        };
    }
    Some(value)
}

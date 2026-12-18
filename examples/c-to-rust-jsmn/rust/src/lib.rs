//! Drop-in Rust implementation of `jsmn_init` / `jsmn_parse` from `jsmn.h`.
//!
//! It is a bug-for-bug port: same return codes, same `pos` rewinding on
//! errors, same quirks. Cargo features `strict` and `parent_links` mirror the
//! `JSMN_STRICT` and `JSMN_PARENT_LINKS` C macros.
//!
//! The only `unsafe` code is the FFI boundary and the `Toks` accessor, which
//! bounds-checks every token index. Where the C code would read or write out
//! of bounds, this code aborts instead.

use std::os::raw::{c_char, c_int, c_uint};
use std::ptr;

pub const JSMN_UNDEFINED: u32 = 0;
pub const JSMN_OBJECT: u32 = 1;
pub const JSMN_ARRAY: u32 = 2;
pub const JSMN_STRING: u32 = 4;
pub const JSMN_PRIMITIVE: u32 = 8;

pub const JSMN_ERROR_NOMEM: i32 = -1;
pub const JSMN_ERROR_INVAL: i32 = -2;
pub const JSMN_ERROR_PART: i32 = -3;

/// `jsmntok_t`. `kind` is a plain `u32` because the C enum may hold any bit
/// pattern when the caller's array is uninitialised.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Token {
    pub kind: u32,
    pub start: c_int,
    pub end: c_int,
    pub size: c_int,
    #[cfg(feature = "parent_links")]
    pub parent: c_int,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Parser {
    pub pos: c_uint,
    pub toknext: c_uint,
    pub toksuper: c_int,
}

/// Raw, bounds-checked view of the caller's token array. Fields are accessed
/// one at a time so we never form a reference to uninitialised memory.
struct Toks {
    ptr: *mut Token,
    len: usize,
}

macro_rules! field {
    ($self:ident, $i:expr, $f:ident) => {{
        assert!($i < $self.len, "jsmn: token index out of range");
        // Index checked above; `ptr` is valid for `len` tokens. Expanded
        // inside the callers' `unsafe` blocks.
        ptr::addr_of_mut!((*$self.ptr.add($i)).$f)
    }};
}

impl Toks {
    fn kind(&self, i: usize) -> u32 {
        unsafe { field!(self, i, kind).read() }
    }
    fn start(&self, i: usize) -> c_int {
        unsafe { field!(self, i, start).read() }
    }
    fn end(&self, i: usize) -> c_int {
        unsafe { field!(self, i, end).read() }
    }
    fn size(&self, i: usize) -> c_int {
        unsafe { field!(self, i, size).read() }
    }
    fn set_kind(&mut self, i: usize, v: u32) {
        unsafe { field!(self, i, kind).write(v) }
    }
    fn set_start(&mut self, i: usize, v: c_int) {
        unsafe { field!(self, i, start).write(v) }
    }
    fn set_end(&mut self, i: usize, v: c_int) {
        unsafe { field!(self, i, end).write(v) }
    }
    fn set_size(&mut self, i: usize, v: c_int) {
        unsafe { field!(self, i, size).write(v) }
    }
    #[cfg(feature = "parent_links")]
    fn parent(&self, i: usize) -> c_int {
        unsafe { field!(self, i, parent).read() }
    }
    #[cfg(feature = "parent_links")]
    fn set_parent(&mut self, i: usize, v: c_int) {
        unsafe { field!(self, i, parent).write(v) }
    }
    fn bump_size(&mut self, i: usize) {
        let s = self.size(i);
        self.set_size(i, s.wrapping_add(1));
    }
}

/// `jsmn_alloc_token`: next free slot, reset like the C version (it leaves
/// `kind` untouched).
fn alloc_token(p: &mut Parser, toks: &mut Toks) -> Option<usize> {
    if p.toknext as usize >= toks.len {
        return None;
    }
    let i = p.toknext as usize;
    p.toknext += 1;
    toks.set_start(i, -1);
    toks.set_end(i, -1);
    toks.set_size(i, 0);
    #[cfg(feature = "parent_links")]
    toks.set_parent(i, -1);
    Some(i)
}

fn fill_token(toks: &mut Toks, i: usize, kind: u32, start: c_int, end: c_int) {
    toks.set_kind(i, kind);
    toks.set_start(i, start);
    toks.set_end(i, end);
    toks.set_size(i, 0);
}

fn parse_primitive(p: &mut Parser, js: &[u8], toks: &mut Option<Toks>) -> i32 {
    let start = p.pos;
    let len = js.len();
    let mut found = false;

    while (p.pos as usize) < len && js[p.pos as usize] != 0 {
        let c = js[p.pos as usize];
        match c {
            #[cfg(not(feature = "strict"))]
            b':' => {
                found = true;
                break;
            }
            b'\t' | b'\r' | b'\n' | b' ' | b',' | b']' | b'}' => {
                found = true;
                break;
            }
            _ => {}
        }
        if !(32..127).contains(&c) {
            p.pos = start;
            return JSMN_ERROR_INVAL;
        }
        p.pos += 1;
    }
    #[cfg(feature = "strict")]
    if !found {
        p.pos = start;
        return JSMN_ERROR_PART;
    }
    let _ = found;

    let Some(toks) = toks.as_mut() else {
        p.pos = p.pos.wrapping_sub(1);
        return 0;
    };
    let Some(t) = alloc_token(p, toks) else {
        p.pos = start;
        return JSMN_ERROR_NOMEM;
    };
    fill_token(toks, t, JSMN_PRIMITIVE, start as c_int, p.pos as c_int);
    #[cfg(feature = "parent_links")]
    toks.set_parent(t, p.toksuper);
    p.pos = p.pos.wrapping_sub(1);
    0
}

fn parse_string(p: &mut Parser, js: &[u8], toks: &mut Option<Toks>) -> i32 {
    let start = p.pos;
    let len = js.len();
    p.pos += 1; // skip the opening quote

    while (p.pos as usize) < len && js[p.pos as usize] != 0 {
        let c = js[p.pos as usize];

        if c == b'"' {
            let Some(toks) = toks.as_mut() else {
                return 0;
            };
            let Some(t) = alloc_token(p, toks) else {
                p.pos = start;
                return JSMN_ERROR_NOMEM;
            };
            fill_token(toks, t, JSMN_STRING, start as c_int + 1, p.pos as c_int);
            #[cfg(feature = "parent_links")]
            toks.set_parent(t, p.toksuper);
            return 0;
        }

        if c == b'\\' && (p.pos as usize) + 1 < len {
            p.pos += 1;
            match js[p.pos as usize] {
                b'"' | b'/' | b'\\' | b'b' | b'f' | b'r' | b'n' | b't' => {}
                b'u' => {
                    p.pos += 1;
                    let mut i = 0;
                    while i < 4 && (p.pos as usize) < len && js[p.pos as usize] != 0 {
                        if !js[p.pos as usize].is_ascii_hexdigit() {
                            p.pos = start;
                            return JSMN_ERROR_INVAL;
                        }
                        p.pos += 1;
                        i += 1;
                    }
                    p.pos = p.pos.wrapping_sub(1);
                }
                _ => {
                    p.pos = start;
                    return JSMN_ERROR_INVAL;
                }
            }
        }
        p.pos += 1;
    }
    p.pos = start;
    JSMN_ERROR_PART
}

fn parse(p: &mut Parser, js: &[u8], mut toks: Option<Toks>) -> i32 {
    let len = js.len();
    let mut count = p.toknext as c_int;

    while (p.pos as usize) < len && js[p.pos as usize] != 0 {
        let c = js[p.pos as usize];
        match c {
            b'{' | b'[' => {
                count += 1;
                if let Some(toks) = toks.as_mut() {
                    let Some(t) = alloc_token(p, toks) else {
                        return JSMN_ERROR_NOMEM;
                    };
                    if p.toksuper != -1 {
                        let sup = p.toksuper as usize;
                        #[cfg(feature = "strict")]
                        if toks.kind(sup) == JSMN_OBJECT {
                            return JSMN_ERROR_INVAL;
                        }
                        toks.bump_size(sup);
                        #[cfg(feature = "parent_links")]
                        toks.set_parent(t, p.toksuper);
                    }
                    toks.set_kind(t, if c == b'{' { JSMN_OBJECT } else { JSMN_ARRAY });
                    toks.set_start(t, p.pos as c_int);
                    p.toksuper = p.toknext as c_int - 1;
                }
            }
            b'}' | b']' => {
                if let Some(toks) = toks.as_mut() {
                    let kind = if c == b'}' { JSMN_OBJECT } else { JSMN_ARRAY };
                    #[cfg(feature = "parent_links")]
                    {
                        if p.toknext < 1 {
                            return JSMN_ERROR_INVAL;
                        }
                        let mut t = p.toknext as usize - 1;
                        loop {
                            if toks.start(t) != -1 && toks.end(t) == -1 {
                                if toks.kind(t) != kind {
                                    return JSMN_ERROR_INVAL;
                                }
                                toks.set_end(t, p.pos as c_int + 1);
                                p.toksuper = toks.parent(t);
                                break;
                            }
                            if toks.parent(t) == -1 {
                                if toks.kind(t) != kind || p.toksuper == -1 {
                                    return JSMN_ERROR_INVAL;
                                }
                                break;
                            }
                            t = toks.parent(t) as usize;
                        }
                    }
                    #[cfg(not(feature = "parent_links"))]
                    {
                        let mut i = p.toknext as c_int - 1;
                        while i >= 0 {
                            let t = i as usize;
                            if toks.start(t) != -1 && toks.end(t) == -1 {
                                if toks.kind(t) != kind {
                                    return JSMN_ERROR_INVAL;
                                }
                                p.toksuper = -1;
                                toks.set_end(t, p.pos as c_int + 1);
                                break;
                            }
                            i -= 1;
                        }
                        // Unmatched closing bracket.
                        if i == -1 {
                            return JSMN_ERROR_INVAL;
                        }
                        while i >= 0 {
                            let t = i as usize;
                            if toks.start(t) != -1 && toks.end(t) == -1 {
                                p.toksuper = i;
                                break;
                            }
                            i -= 1;
                        }
                    }
                }
            }
            b'"' => {
                let r = parse_string(p, js, &mut toks);
                if r < 0 {
                    return r;
                }
                count += 1;
                if p.toksuper != -1 {
                    if let Some(toks) = toks.as_mut() {
                        toks.bump_size(p.toksuper as usize);
                    }
                }
            }
            b'\t' | b'\r' | b'\n' | b' ' => {}
            b':' => {
                p.toksuper = p.toknext as c_int - 1;
            }
            b',' => {
                if let Some(toks) = toks.as_ref() {
                    if p.toksuper != -1 {
                        let sup = p.toksuper as usize;
                        let k = toks.kind(sup);
                        if k != JSMN_ARRAY && k != JSMN_OBJECT {
                            #[cfg(feature = "parent_links")]
                            {
                                p.toksuper = toks.parent(sup);
                            }
                            #[cfg(not(feature = "parent_links"))]
                            {
                                let mut i = p.toknext as c_int - 1;
                                while i >= 0 {
                                    let t = i as usize;
                                    let k = toks.kind(t);
                                    if (k == JSMN_ARRAY || k == JSMN_OBJECT)
                                        && toks.start(t) != -1
                                        && toks.end(t) == -1
                                    {
                                        p.toksuper = i;
                                        break;
                                    }
                                    i -= 1;
                                }
                            }
                        }
                    }
                }
            }
            // Strict mode: only numbers, booleans and null are primitives.
            #[cfg(feature = "strict")]
            b'-' | b'0'..=b'9' | b't' | b'f' | b'n' => {
                if let Some(toks) = toks.as_ref() {
                    if p.toksuper != -1 {
                        let sup = p.toksuper as usize;
                        if toks.kind(sup) == JSMN_OBJECT
                            || (toks.kind(sup) == JSMN_STRING && toks.size(sup) != 0)
                        {
                            return JSMN_ERROR_INVAL;
                        }
                    }
                }
                let r = parse_primitive(p, js, &mut toks);
                if r < 0 {
                    return r;
                }
                count += 1;
                if p.toksuper != -1 {
                    if let Some(toks) = toks.as_mut() {
                        toks.bump_size(p.toksuper as usize);
                    }
                }
            }
            #[cfg(feature = "strict")]
            _ => return JSMN_ERROR_INVAL,
            #[cfg(not(feature = "strict"))]
            _ => {
                let r = parse_primitive(p, js, &mut toks);
                if r < 0 {
                    return r;
                }
                count += 1;
                if p.toksuper != -1 {
                    if let Some(toks) = toks.as_mut() {
                        toks.bump_size(p.toksuper as usize);
                    }
                }
            }
        }
        p.pos += 1;
    }

    if let Some(toks) = toks.as_ref() {
        let mut i = p.toknext as c_int - 1;
        while i >= 0 {
            let t = i as usize;
            // Unmatched opened object or array.
            if toks.start(t) != -1 && toks.end(t) == -1 {
                return JSMN_ERROR_PART;
            }
            i -= 1;
        }
    }
    count
}

/// # Safety
/// `parser` must point to a valid, writable `jsmn_parser`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jsmn_init(parser: *mut Parser) {
    // SAFETY: guaranteed by the caller.
    unsafe {
        parser.write(Parser {
            pos: 0,
            toknext: 0,
            toksuper: -1,
        })
    }
}

/// # Safety
/// `parser` must be valid; `js` must be readable for `len` bytes (or `len`
/// must be 0); `tokens` must be NULL or writable for `num_tokens` tokens.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jsmn_parse(
    parser: *mut Parser,
    js: *const c_char,
    len: usize,
    tokens: *mut Token,
    num_tokens: c_uint,
) -> c_int {
    // SAFETY: guaranteed by the caller.
    let (p, js) = unsafe {
        let js: &[u8] = if js.is_null() || len == 0 {
            &[]
        } else {
            std::slice::from_raw_parts(js.cast::<u8>(), len)
        };
        (&mut *parser, js)
    };
    let toks = (!tokens.is_null()).then_some(Toks {
        ptr: tokens,
        len: num_tokens as usize,
    });
    parse(p, js, toks)
}

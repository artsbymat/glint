//! JS bindings for `ast.ts`: generated from the signatures in `port.rs` by rust-anything.
//! Regenerate with `rust-anything refresh` after changing them.

use napi_derive::napi;

pub mod port;
pub mod wire;

#[allow(unused_imports)]
use serde_json::Value;

/// mimalloc: faster than the system allocator per call, and batches on all cores do not
/// serialize on it.
#[cfg(feature = "global-allocator")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

pub mod utf16;

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".into())
}

#[allow(dead_code)]
fn run<T>(f: impl FnOnce() -> Result<T, String>) -> napi::Result<T> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(result) => result.map_err(napi::Error::from_reason),
        Err(payload) => Err(napi::Error::from_reason(format!(
            "Rust panic: {}",
            panic_message(&*payload)
        ))),
    }
}

/// `parseGfm`.
#[napi(js_name = "parseGfm")]
pub fn parse_gfm(source: String) -> napi::Result<String> {
    crate::run(move || {
        let out = port::parse_gfm(source)?;
        Ok(out)
    })
}

/// `toHast`.
#[napi(js_name = "toHast")]
pub fn to_hast(source: String) -> napi::Result<String> {
    crate::run(move || {
        let out = port::to_hast(source)?;
        Ok(out)
    })
}

/// `smart`.
#[napi(js_name = "smart")]
pub fn smart(
    value: String,
    prev: String,
    next: String,
    word: String,
    after: String,
) -> napi::Result<String> {
    crate::run(move || {
        let out = port::smart(value, prev, next, word, after)?;
        Ok(out)
    })
}

/// `calloutFrame`.
#[napi(js_name = "calloutFrame")]
pub fn callout_frame(
    callout_type: String,
    extra: String,
    title: String,
    fold: String,
    body: bool,
) -> napi::Result<String> {
    crate::run(move || {
        let out = port::callout_frame(callout_type, extra, title, fold, body)?;
        Ok(out)
    })
}

/// `wiki`.
#[napi(js_name = "wiki")]
pub fn wiki(fp: String, anchor: String, label: String, embed: bool) -> napi::Result<String> {
    crate::run(move || {
        let out = port::wiki(fp, anchor, label, embed)?;
        Ok(out)
    })
}

/// `media`.
#[napi(js_name = "media")]
pub fn media(src: String, alt: String, width: String, height: String) -> napi::Result<String> {
    crate::run(move || {
        let out = port::media(src, alt, width, height)?;
        Ok(out)
    })
}

/// `markData`.
#[napi(js_name = "markData")]
pub fn mark_data() -> napi::Result<String> {
    crate::run(move || {
        let out = port::mark_data()?;
        Ok(out)
    })
}

/// `commentElement`.
#[napi(js_name = "commentElement")]
pub fn comment_element(r#type: String, name: String) -> napi::Result<bool> {
    crate::run(move || {
        let out = port::comment_element(r#type, name)?;
        Ok(out)
    })
}

/// `blockShield`.
#[napi(js_name = "blockShield")]
pub fn block_shield(tag: String, wiki: bool, classes: Vec<String>) -> napi::Result<bool> {
    crate::run(move || {
        let out = port::block_shield(tag, wiki, classes)?;
        Ok(out)
    })
}

/// `blockTarget`.
#[napi(js_name = "blockTarget")]
pub fn block_target(id: String) -> napi::Result<String> {
    crate::run(move || {
        let out = port::block_target(id)?;
        Ok(out)
    })
}

/// `blockId`.
#[napi(js_name = "blockId")]
pub fn block_id(value: String) -> napi::Result<String> {
    crate::run(move || {
        let out = port::block_id(value)?;
        Ok(out)
    })
}

// ---- the binary wire ------------------------------------------------------------------------

type WireBuffers = (
    napi::bindgen_prelude::Uint8Array,
    napi::bindgen_prelude::Uint8Array,
    napi::bindgen_prelude::Uint32Array,
);

thread_local! {
    static WIRE: std::cell::RefCell<Option<WireBuffers>> = const { std::cell::RefCell::new(None) };
    static PENDING: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
    static SCRATCH: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Registers the argument, result and argument-length buffers `index.cjs` uses.
#[napi(js_name = "rustAnythingWireInit")]
pub fn rust_anything_wire_init(
    input: napi::bindgen_prelude::Uint8Array,
    output: napi::bindgen_prelude::Uint8Array,
    mut len: napi::bindgen_prelude::Uint32Array,
) {
    WIRE.with(|w| {
        let mut w = w.borrow_mut();
        if let Some((_, _, old)) = w.as_mut() {
            // SAFETY: the call is synchronous; JS does not touch `wLen` until it returns.
            let old = unsafe { old.as_mut() };
            if let Some(owner) = old.get_mut(1) {
                *owner = 0;
            }
        }
        // SAFETY: the call is synchronous; JS does not touch `wLen` until it returns.
        if let Some(owner) = unsafe { len.as_mut() }.get_mut(1) {
            *owner = 1;
        }
        *w = Some((input, output, len));
    });
}

/// Copies a result that did not fit into the (now larger) result buffer.
#[napi(js_name = "rustAnythingWireFlush")]
pub fn rust_anything_wire_flush() -> f64 {
    let bytes = PENDING.with(|p| std::mem::take(&mut *p.borrow_mut()));
    WIRE.with(|w| {
        let mut w = w.borrow_mut();
        let Some((_, output, _)) = w.as_mut() else {
            return -1.0;
        };
        // SAFETY: the call is synchronous; JS does not touch `output` until it returns.
        let out = unsafe { output.as_mut() };
        let n = bytes.len().min(out.len());
        out[..n].copy_from_slice(&bytes[..n]);
        n as f64
    })
}

/// Reads the argument bytes (`wLen[0]` of them), runs `f`, and writes its result; a negative
/// return is the size of a result that did not fit, kept for `rustAnythingWireFlush`.
fn wire_io(
    f: impl FnOnce(&mut wire::Reader, &mut wire::Writer) -> Result<(), String>,
) -> napi::Result<f64> {
    WIRE.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some((input, output, len)) = guard.as_mut() else {
            return Err(napi::Error::from_reason(
                "rust-anything: the wire buffers are not registered",
            ));
        };
        let len = (len.first().copied().unwrap_or(0) as usize).min(input.len());
        let mut w = wire::Writer(SCRATCH.with(|s| std::mem::take(&mut *s.borrow_mut())));
        w.0.clear();
        let result = run(|| f(&mut wire::Reader::new(&input[..len]), &mut w));
        let keep = |w: wire::Writer| SCRATCH.with(|s| *s.borrow_mut() = w.0);
        match result {
            // A result of another shape than the TS type: JS runs the call through JSON.
            Err(e) if e.reason.starts_with(wire::MISMATCH) => {
                keep(w);
                return Ok(f64::NAN);
            }
            Err(e) => {
                keep(w);
                let mut m = wire::Writer::default();
                m.string16(&e.reason);
                // SAFETY: the call is synchronous; JS does not touch `output` until it returns.
                let out = unsafe { output.as_mut() };
                if m.0.len() > out.len() {
                    return Err(e);
                }
                out[..m.0.len()].copy_from_slice(&m.0);
                return Ok(f64::INFINITY);
            }
            Ok(()) => {}
        }
        // SAFETY: the call is synchronous; JS does not touch `output` until it returns.
        let out = unsafe { output.as_mut() };
        let n = w.0.len();
        if n > out.len() {
            PENDING.with(|p| *p.borrow_mut() = w.0);
            return Ok(-(n as f64));
        }
        out[..n].copy_from_slice(&w.0);
        keep(w);
        Ok(n as f64)
    })
}

/// `parseGfm` over the binary wire.
#[napi(js_name = "parseGfmWire")]
pub fn parse_gfm_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let source: String = r.string16()?;
        let out = &port::parse_gfm(source)?;
        w.string16(out);
        Ok(())
    })
}

/// `toHast` over the binary wire.
#[napi(js_name = "toHastWire")]
pub fn to_hast_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let source: String = r.string16()?;
        let out = &port::to_hast(source)?;
        w.string16(out);
        Ok(())
    })
}

/// `smart` over the binary wire.
#[napi(js_name = "smartWire")]
pub fn smart_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let value: String = r.string16()?;
        let prev: String = r.string16()?;
        let next: String = r.string16()?;
        let word: String = r.string16()?;
        let after: String = r.string16()?;
        let out = &port::smart(value, prev, next, word, after)?;
        w.string16(out);
        Ok(())
    })
}

/// `calloutFrame` over the binary wire.
#[napi(js_name = "calloutFrameWire")]
pub fn callout_frame_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let callout_type: String = r.string16()?;
        let extra: String = r.string16()?;
        let title: String = r.string16()?;
        let fold: String = r.string16()?;
        let body: bool = r.bool()?;
        let out = &port::callout_frame(callout_type, extra, title, fold, body)?;
        w.string16(out);
        Ok(())
    })
}

/// `wiki` over the binary wire.
#[napi(js_name = "wikiWire")]
pub fn wiki_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let fp: String = r.string16()?;
        let anchor: String = r.string16()?;
        let label: String = r.string16()?;
        let embed: bool = r.bool()?;
        let out = &port::wiki(fp, anchor, label, embed)?;
        w.string16(out);
        Ok(())
    })
}

/// `media` over the binary wire.
#[napi(js_name = "mediaWire")]
pub fn media_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let src: String = r.string16()?;
        let alt: String = r.string16()?;
        let width: String = r.string16()?;
        let height: String = r.string16()?;
        let out = &port::media(src, alt, width, height)?;
        w.string16(out);
        Ok(())
    })
}

/// `markData` over the binary wire.
#[napi(js_name = "markDataWire")]
pub fn mark_data_wire() -> napi::Result<f64> {
    wire_io(|_r, w| {
        let out = &port::mark_data()?;
        w.string16(out);
        Ok(())
    })
}

/// `commentElement` over the binary wire.
#[napi(js_name = "commentElementWire")]
pub fn comment_element_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let r#type: String = r.string16()?;
        let name: String = r.string16()?;
        let out = &port::comment_element(r#type, name)?;
        w.bool(*out);
        Ok(())
    })
}

/// `blockShield` over the binary wire.
#[napi(js_name = "blockShieldWire")]
pub fn block_shield_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let tag: String = r.string16()?;
        let wiki: bool = r.bool()?;
        let classes: Vec<String> = r.list(|r| r.string16())?;
        let out = &port::block_shield(tag, wiki, classes)?;
        w.bool(*out);
        Ok(())
    })
}

/// `blockTarget` over the binary wire.
#[napi(js_name = "blockTargetWire")]
pub fn block_target_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let id: String = r.string16()?;
        let out = &port::block_target(id)?;
        w.string16(out);
        Ok(())
    })
}

/// `blockId` over the binary wire.
#[napi(js_name = "blockIdWire")]
pub fn block_id_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let value: String = r.string16()?;
        let out = &port::block_id(value)?;
        w.string16(out);
        Ok(())
    })
}

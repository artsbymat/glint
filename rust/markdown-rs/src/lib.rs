//! JS bindings for `markdown.ts`: generated from the signatures in `port.rs` by rust-anything.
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

/// `frontLinks`.
#[napi(js_name = "frontLinks")]
pub fn front_links(value: String) -> napi::Result<Vec<String>> {
    crate::run(move || {
        let out = port::front_links(value)?;
        Ok(out)
    })
}

/// `normalizeLists`.
#[napi(js_name = "normalizeLists")]
pub fn normalize_lists(raw: String) -> napi::Result<String> {
    crate::run(move || {
        let out = port::normalize_lists(raw)?;
        Ok(out)
    })
}

/// `callout`.
#[napi(js_name = "callout")]
pub fn callout(raw: String) -> napi::Result<Vec<String>> {
    crate::run(move || {
        let out = port::callout(raw)?;
        Ok(out)
    })
}

/// `wikiParts`.
#[napi(js_name = "wikiParts")]
pub fn wiki_parts(inner: String) -> napi::Result<Vec<String>> {
    crate::run(move || {
        let out = port::wiki_parts(inner)?;
        Ok(out)
    })
}

/// `wikiDisplay`.
#[napi(js_name = "wikiDisplay")]
pub fn wiki_display(path: String, heading: String, alias: String) -> napi::Result<Vec<String>> {
    crate::run(move || {
        let out = port::wiki_display(path, heading, alias)?;
        Ok(out)
    })
}

/// `headingIds`.
#[napi(js_name = "headingIds")]
pub fn heading_ids(texts: Vec<String>) -> napi::Result<Vec<String>> {
    crate::run(move || {
        let out = port::heading_ids(texts)?;
        Ok(out)
    })
}

/// `headingAlias`.
#[napi(js_name = "headingAlias")]
pub fn heading_alias(text: String) -> napi::Result<String> {
    crate::run(move || {
        let out = port::heading_alias(text)?;
        Ok(out)
    })
}

/// `outline`.
#[napi(js_name = "outline")]
pub fn outline(
    texts: Vec<String>,
    depths: Vec<String>,
    max: String,
    min: String,
) -> napi::Result<String> {
    crate::run(move || {
        let out = port::outline(texts, depths, max, min)?;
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

/// `frontLinks` over the binary wire.
#[napi(js_name = "frontLinksWire")]
pub fn front_links_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let value: String = r.string16()?;
        let out = &port::front_links(value)?;
        w.tag(1);
        w.count(out.len());
        for x0 in out.iter() {
            w.string16(x0);
        }
        Ok(())
    })
}

/// `normalizeLists` over the binary wire.
#[napi(js_name = "normalizeListsWire")]
pub fn normalize_lists_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let raw: String = r.string16()?;
        let out = &port::normalize_lists(raw)?;
        w.string16(out);
        Ok(())
    })
}

/// `callout` over the binary wire.
#[napi(js_name = "calloutWire")]
pub fn callout_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let raw: String = r.string16()?;
        let out = &port::callout(raw)?;
        w.tag(1);
        w.count(out.len());
        for x0 in out.iter() {
            w.string16(x0);
        }
        Ok(())
    })
}

/// `wikiParts` over the binary wire.
#[napi(js_name = "wikiPartsWire")]
pub fn wiki_parts_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let inner: String = r.string16()?;
        let out = &port::wiki_parts(inner)?;
        w.tag(1);
        w.count(out.len());
        for x0 in out.iter() {
            w.string16(x0);
        }
        Ok(())
    })
}

/// `wikiDisplay` over the binary wire.
#[napi(js_name = "wikiDisplayWire")]
pub fn wiki_display_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let path: String = r.string16()?;
        let heading: String = r.string16()?;
        let alias: String = r.string16()?;
        let out = &port::wiki_display(path, heading, alias)?;
        w.tag(1);
        w.count(out.len());
        for x0 in out.iter() {
            w.string16(x0);
        }
        Ok(())
    })
}

/// `headingIds` over the binary wire.
#[napi(js_name = "headingIdsWire")]
pub fn heading_ids_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let texts: Vec<String> = r.list(|r| r.string16())?;
        let out = &port::heading_ids(texts)?;
        w.tag(1);
        w.count(out.len());
        for x0 in out.iter() {
            w.string16(x0);
        }
        Ok(())
    })
}

/// `headingAlias` over the binary wire.
#[napi(js_name = "headingAliasWire")]
pub fn heading_alias_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let text: String = r.string16()?;
        let out = &port::heading_alias(text)?;
        w.string16(out);
        Ok(())
    })
}

/// `outline` over the binary wire.
#[napi(js_name = "outlineWire")]
pub fn outline_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let texts: Vec<String> = r.list(|r| r.string16())?;
        let depths: Vec<String> = r.list(|r| r.string16())?;
        let max: String = r.string16()?;
        let min: String = r.string16()?;
        let out = &port::outline(texts, depths, max, min)?;
        w.string16(out);
        Ok(())
    })
}

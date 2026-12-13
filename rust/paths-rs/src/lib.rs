//! JS bindings for `paths.ts`: generated from the signatures in `port.rs` by rust-anything.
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

/// `slugifyFilePath`.
#[napi(js_name = "slugifyFilePath")]
pub fn slugify_file_path(path: String, exclude: bool) -> napi::Result<String> {
    crate::run(move || {
        let out = port::slugify_file_path(path, exclude)?;
        Ok(out)
    })
}

/// `simplifySlug`.
#[napi(js_name = "simplifySlug")]
pub fn simplify_slug(path: String) -> napi::Result<String> {
    crate::run(move || {
        let out = port::simplify_slug(path)?;
        Ok(out)
    })
}

/// `isFullSlug`.
#[napi(js_name = "isFullSlug")]
pub fn is_full_slug(path: String) -> napi::Result<bool> {
    crate::run(move || {
        let out = port::is_full_slug(path)?;
        Ok(out)
    })
}

/// `isSimpleSlug`.
#[napi(js_name = "isSimpleSlug")]
pub fn is_simple_slug(path: String) -> napi::Result<bool> {
    crate::run(move || {
        let out = port::is_simple_slug(path)?;
        Ok(out)
    })
}

/// `isFilePath`.
#[napi(js_name = "isFilePath")]
pub fn is_file_path(path: String) -> napi::Result<bool> {
    crate::run(move || {
        let out = port::is_file_path(path)?;
        Ok(out)
    })
}

/// `isFolderPath`.
#[napi(js_name = "isFolderPath")]
pub fn is_folder_path(path: String) -> napi::Result<bool> {
    crate::run(move || {
        let out = port::is_folder_path(path)?;
        Ok(out)
    })
}

/// `isRelativeURL`.
#[napi(js_name = "isRelativeURL")]
pub fn is_relative_url(path: String) -> napi::Result<bool> {
    crate::run(move || {
        let out = port::is_relative_url(path)?;
        Ok(out)
    })
}

/// `isAbsoluteURL`.
#[napi(js_name = "isAbsoluteURL")]
pub fn is_absolute_url(path: String) -> napi::Result<bool> {
    crate::run(move || {
        let out = port::is_absolute_url(path)?;
        Ok(out)
    })
}

/// `pathToRoot`.
#[napi(js_name = "pathToRoot")]
pub fn path_to_root(path: String) -> napi::Result<String> {
    crate::run(move || {
        let out = port::path_to_root(path)?;
        Ok(out)
    })
}

/// `resolveRelative`.
#[napi(js_name = "resolveRelative")]
pub fn resolve_relative(current: String, target: String) -> napi::Result<String> {
    crate::run(move || {
        let out = port::resolve_relative(current, target)?;
        Ok(out)
    })
}

/// `joinSegments`.
#[napi(js_name = "joinSegments")]
pub fn join_segments(parts: Vec<String>) -> napi::Result<String> {
    crate::run(move || {
        let out = port::join_segments(parts)?;
        Ok(out)
    })
}

/// `outputPath`.
#[napi(js_name = "outputPath")]
pub fn output_path(output: String, slug: String, ext: String) -> napi::Result<String> {
    crate::run(move || {
        let out = port::output_path(output, slug, ext)?;
        Ok(out)
    })
}

/// `contentCandidate`.
#[napi(js_name = "contentCandidate")]
pub fn content_candidate(path: String, ignored: Vec<String>, dotted: bool) -> napi::Result<bool> {
    crate::run(move || {
        let out = port::content_candidate(path, ignored, dotted)?;
        Ok(out)
    })
}

/// `transformInternalLink`.
#[napi(js_name = "transformInternalLink")]
pub fn transform_internal_link(target: String) -> napi::Result<String> {
    crate::run(move || {
        let out = port::transform_internal_link(target)?;
        Ok(out)
    })
}

/// `transformLink`.
#[napi(js_name = "transformLink")]
pub fn transform_link(
    src: String,
    target: String,
    strategy: String,
    slugs: Vec<String>,
) -> napi::Result<String> {
    crate::run(move || {
        let out = port::transform_link(src, target, strategy, slugs)?;
        Ok(out)
    })
}

/// `linkPathDecodes`.
#[napi(js_name = "linkPathDecodes")]
pub fn link_path_decodes(target: String) -> napi::Result<bool> {
    crate::run(move || {
        let out = port::link_path_decodes(target)?;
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

/// `slugifyFilePath` over the binary wire.
#[napi(js_name = "slugifyFilePathWire")]
pub fn slugify_file_path_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let path: String = r.string16()?;
        let exclude: bool = r.bool()?;
        let out = &port::slugify_file_path(path, exclude)?;
        w.string16(out);
        Ok(())
    })
}

/// `simplifySlug` over the binary wire.
#[napi(js_name = "simplifySlugWire")]
pub fn simplify_slug_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let path: String = r.string16()?;
        let out = &port::simplify_slug(path)?;
        w.string16(out);
        Ok(())
    })
}

/// `isFullSlug` over the binary wire.
#[napi(js_name = "isFullSlugWire")]
pub fn is_full_slug_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let path: String = r.string16()?;
        let out = &port::is_full_slug(path)?;
        w.bool(*out);
        Ok(())
    })
}

/// `isSimpleSlug` over the binary wire.
#[napi(js_name = "isSimpleSlugWire")]
pub fn is_simple_slug_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let path: String = r.string16()?;
        let out = &port::is_simple_slug(path)?;
        w.bool(*out);
        Ok(())
    })
}

/// `isFilePath` over the binary wire.
#[napi(js_name = "isFilePathWire")]
pub fn is_file_path_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let path: String = r.string16()?;
        let out = &port::is_file_path(path)?;
        w.bool(*out);
        Ok(())
    })
}

/// `isFolderPath` over the binary wire.
#[napi(js_name = "isFolderPathWire")]
pub fn is_folder_path_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let path: String = r.string16()?;
        let out = &port::is_folder_path(path)?;
        w.bool(*out);
        Ok(())
    })
}

/// `isRelativeURL` over the binary wire.
#[napi(js_name = "isRelativeURLWire")]
pub fn is_relative_url_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let path: String = r.string16()?;
        let out = &port::is_relative_url(path)?;
        w.bool(*out);
        Ok(())
    })
}

/// `isAbsoluteURL` over the binary wire.
#[napi(js_name = "isAbsoluteURLWire")]
pub fn is_absolute_url_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let path: String = r.string16()?;
        let out = &port::is_absolute_url(path)?;
        w.bool(*out);
        Ok(())
    })
}

/// `pathToRoot` over the binary wire.
#[napi(js_name = "pathToRootWire")]
pub fn path_to_root_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let path: String = r.string16()?;
        let out = &port::path_to_root(path)?;
        w.string16(out);
        Ok(())
    })
}

/// `resolveRelative` over the binary wire.
#[napi(js_name = "resolveRelativeWire")]
pub fn resolve_relative_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let current: String = r.string16()?;
        let target: String = r.string16()?;
        let out = &port::resolve_relative(current, target)?;
        w.string16(out);
        Ok(())
    })
}

/// `joinSegments` over the binary wire.
#[napi(js_name = "joinSegmentsWire")]
pub fn join_segments_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let parts: Vec<String> = r.list(|r| r.string16())?;
        let out = &port::join_segments(parts)?;
        w.string16(out);
        Ok(())
    })
}

/// `outputPath` over the binary wire.
#[napi(js_name = "outputPathWire")]
pub fn output_path_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let output: String = r.string16()?;
        let slug: String = r.string16()?;
        let ext: String = r.string16()?;
        let out = &port::output_path(output, slug, ext)?;
        w.string16(out);
        Ok(())
    })
}

/// `contentCandidate` over the binary wire.
#[napi(js_name = "contentCandidateWire")]
pub fn content_candidate_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let path: String = r.string16()?;
        let ignored: Vec<String> = r.list(|r| r.string16())?;
        let dotted: bool = r.bool()?;
        let out = &port::content_candidate(path, ignored, dotted)?;
        w.bool(*out);
        Ok(())
    })
}

/// `transformInternalLink` over the binary wire.
#[napi(js_name = "transformInternalLinkWire")]
pub fn transform_internal_link_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let target: String = r.string16()?;
        let out = &port::transform_internal_link(target)?;
        w.string16(out);
        Ok(())
    })
}

/// `transformLink` over the binary wire.
#[napi(js_name = "transformLinkWire")]
pub fn transform_link_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let src: String = r.string16()?;
        let target: String = r.string16()?;
        let strategy: String = r.string16()?;
        let slugs: Vec<String> = r.list(|r| r.string16())?;
        let out = &port::transform_link(src, target, strategy, slugs)?;
        w.string16(out);
        Ok(())
    })
}

/// `linkPathDecodes` over the binary wire.
#[napi(js_name = "linkPathDecodesWire")]
pub fn link_path_decodes_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let target: String = r.string16()?;
        let out = &port::link_path_decodes(target)?;
        w.bool(*out);
        Ok(())
    })
}

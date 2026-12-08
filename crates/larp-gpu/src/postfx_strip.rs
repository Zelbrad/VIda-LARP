//! The PostFX composite without its vignette, dark edges and screen overlay,
//! as VIda draws it. Ported from ReVIctory/VIda's `victory-shader`
//! `emit/mod.rs` (GPL-3.0; from the VIctory-MTrv0-Ultra build): the console
//! program in a shader container is changed before it is translated, a few
//! instruction words in the title's PostFX programs only.
//!
//! - `LARP_VIGNETTE=0`: Rockstar's shared `ApplyVignette` guard in
//!   `PS_Composite*` and `PS_LateComposite` becomes an unconditional branch
//!   over the block ([`vignette_branch`]).
//! - `LARP_SCREEN_GRADIENT=0`: the timecycle's screen gradient (darker at the
//!   top, bottom and sides, most at night; VI-Patch's "No Dark Edges"): the
//!   composite's six gradient multiplies, and the local-exposure grid's copy
//!   of them, become multiplies by 1.0 ([`gradient_muls`]).
//! - `LARP_SCREEN_OVERLAY=0`: the whole-screen texture the composite blends
//!   over the picture is left out ([`overlay_branch`]).
//!
//! Done here, outside `larp-shader`, so the translator's sources (and with
//! them every cached translation's key) stay as they are: a changed
//! container is a cache entry of its own, the rest of the cache is served.

use std::sync::OnceLock;

use larp_shader::gfx10::{self, Fields, Instruction, Operand};
use larp_shader::{Container, FourCC, HwStage, NativeProgram};

fn off(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| v.trim() == "0")
}

/// Which strips are asked for: (vignette, gradient, overlay).
fn asked() -> (bool, bool, bool) {
    static ASKED: OnceLock<(bool, bool, bool)> = OnceLock::new();
    *ASKED.get_or_init(|| {
        let a = (off("LARP_VIGNETTE"), off("LARP_SCREEN_GRADIENT"), off("LARP_SCREEN_OVERLAY"));
        if a.0 || a.1 || a.2 {
            tracing::info!(
                vignette_off = a.0,
                dark_edges_off = a.1,
                screen_overlay_off = a.2,
                "postfx: the composite's programs are changed before translation"
            );
        }
        a
    })
}

/// `container` with the asked-for strips made in its program, if any apply;
/// `None` leaves it as it is. Each container is looked at once (by its
/// bytes' hash); later calls get the answer kept.
pub(crate) fn stripped(container: &[u8]) -> Option<std::sync::Arc<[u8]>> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    let (vignette, gradient, overlay) = asked();
    if !vignette && !gradient && !overlay {
        return None;
    }
    // Cheap first: only the composites and the luminance grid are ever changed.
    const GRID: &[u8] = b"ComputeLuminanceBilateralGrid";
    let composite = container.len() <= 16_384 && container.windows(9).any(|w| w == b"Composite");
    let grid = gradient && container.len() <= 65_536 && container.windows(GRID.len()).any(|w| w == GRID);
    if !composite && !grid {
        return None;
    }
    static SEEN: Mutex<Option<HashMap<[u8; 32], Option<Arc<[u8]>>>>> = Mutex::new(None);
    let key = *blake3::hash(container).as_bytes();
    if let Some(known) = SEEN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).get(&key) {
        return known.clone();
    }
    let made: Option<Arc<[u8]>> = strip(container, vignette, gradient, overlay).map(Arc::from);
    SEEN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(key, made.clone());
    made
}

fn strip(container: &[u8], vignette: bool, gradient: bool, overlay: bool) -> Option<Vec<u8>> {
    const GRID: &[u8] = b"ComputeLuminanceBilateralGrid";
    let composite = container.len() <= 16_384 && container.windows(9).any(|w| w == b"Composite");
    let grid = gradient && container.len() <= 65_536 && container.windows(GRID.len()).any(|w| w == GRID);
    if !composite && !grid {
        return None;
    }
    let c = Container::parse(container).ok()?;
    let dxil = c.part(FourCC::DXIL)?;
    let edits_for = |p: &NativeProgram| -> Vec<(usize, u32)> {
        let mut here: Vec<(usize, u32)> = Vec::new();
        if composite && vignette && let Some(e) = vignette_branch(p) {
            here.push(e);
        }
        if composite && overlay && let Some(e) = overlay_branch(p) {
            here.push(e);
        }
        let muls = if composite { composite_gradient_muls(p) } else { None }.or_else(|| if grid { grid_gradient_muls(p) } else { None });
        if gradient && let Some(muls) = muls {
            here.extend(muls);
        }
        here
    };
    // The console programs lie zlib-packed in the DXIL part's XDAT entries (`XBCH` blobs; as
    // `larp_shader::native_programs` reads them): each entry with an edit is unpacked, edited,
    // packed again (stored blocks) and put at the part's end, its entry pointed there.
    let mut part = dxil.data.to_vec();
    let xdat = 0x18;
    if part.get(xdat..xdat + 4) != Some(b"XDAT") {
        return None;
    }
    let count = u32::from_le_bytes(part[xdat + 4..xdat + 8].try_into().ok()?) as usize;
    let mut changed = 0;
    for i in 0..count.min(64) {
        let at = xdat + 12 + 12 * i;
        let field = |o: usize| part.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().expect("4")));
        if field(at)? != 0x0d {
            continue;
        }
        let (offset, size) = (field(at + 4)? as usize, field(at + 8)? as usize);
        let blob = part.get(offset..offset + size)?.to_vec();
        if blob.get(0..4) != Some(b"XBCH") || blob.len() < 0x18 {
            continue;
        }
        let packed = u64::from_le_bytes(blob[8..16].try_into().ok()?) as usize;
        let unpacked_len = u64::from_le_bytes(blob[16..24].try_into().ok()?) as usize;
        if unpacked_len > 16 << 20 {
            continue;
        }
        let mut unpacked = inflate_exact(blob.get(0x18..0x18 + packed)?, unpacked_len)?;
        // The entry's programs, read as the translator reads them, to find their edits.
        let mut alone = vec![0u8; 0x18];
        alone.extend_from_slice(b"XDAT");
        alone.extend_from_slice(&1u32.to_le_bytes());
        alone.extend_from_slice(&0u32.to_le_bytes());
        let blob_at = alone.len() + 12;
        alone.extend_from_slice(&0x0du32.to_le_bytes());
        alone.extend_from_slice(&(blob_at as u32).to_le_bytes());
        alone.extend_from_slice(&(blob.len() as u32).to_le_bytes());
        alone.extend_from_slice(&blob);
        let programs = larp_shader::native_programs(&alone).ok()?;
        let mut edits: Vec<(usize, u32)> = Vec::new();
        for p in &programs {
            let here = edits_for(p);
            if here.is_empty() {
                continue;
            }
            let code = &p.code;
            let mut found = unpacked.windows(code.len()).enumerate().filter(|(_, w)| *w == &code[..]).map(|(i, _)| i);
            let (Some(base), None) = (found.next(), found.next()) else {
                tracing::warn!("postfx: a composite program's code is not once in its entry; left as it is");
                return None;
            };
            edits.extend(here.into_iter().map(|(o, w)| (base + o, w)));
        }
        if edits.is_empty() {
            continue;
        }
        for (o, word) in edits {
            unpacked[o..o + 4].copy_from_slice(&word.to_le_bytes());
        }
        let stream = zlib_stored(&unpacked);
        let mut new_blob = blob[..0x18].to_vec();
        new_blob[8..16].copy_from_slice(&(stream.len() as u64).to_le_bytes());
        new_blob.extend_from_slice(&stream);
        while part.len() % 16 != 0 {
            part.push(0);
        }
        let new_at = part.len();
        part.extend_from_slice(&new_blob);
        part[at + 4..at + 8].copy_from_slice(&(new_at as u32).to_le_bytes());
        part[at + 8..at + 12].copy_from_slice(&(new_blob.len() as u32).to_le_bytes());
        changed += 1;
    }
    if changed == 0 {
        return None;
    }
    while part.len() % 4 != 0 {
        part.push(0);
    }
    // The container again, its parts in their order, the DXIL part's data replaced.
    let n = c.parts.len();
    let mut out = container[..0x20].to_vec();
    out.resize(0x20 + 4 * n, 0);
    for (k, p) in c.parts.iter().enumerate() {
        let at = out.len() as u32;
        out[0x20 + 4 * k..0x20 + 4 * k + 4].copy_from_slice(&at.to_le_bytes());
        let data: &[u8] = if p.fourcc == FourCC::DXIL { &part } else { p.data };
        out.extend_from_slice(&p.fourcc.0);
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
    }
    let total = out.len() as u32;
    out[0x18..0x1c].copy_from_slice(&total.to_le_bytes());
    // Checks: it reads back, its edits are made (the finders no longer match where they
    // did), and the translator's per-program rules are the same for it (a rule kept by the
    // container's hash would not follow it: then it is left as it was).
    let back = Container::parse(&out).ok()?;
    let read = larp_shader::native_programs(back.part(FourCC::DXIL)?.data).ok()?;
    if read.iter().any(|p| composite && vignette && vignette_branch(p).is_some()) {
        tracing::warn!("postfx: the rebuilt composite still has its vignette; left as it was");
        return None;
    }
    if larp_shader::emit::rules_for(container) != larp_shader::emit::rules_for(&out) {
        tracing::warn!(digest = %hex(&c.digest), "postfx: a composite has translation rules of its own; left as it was");
        return None;
    }
    static SAID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    if SAID.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 40 {
        tracing::info!(digest = %hex(&c.digest), entries = changed, "postfx: a composite program changed (vignette, dark edges or overlay out)");
    }
    Some(out)
}

/// `data` as a zlib stream of stored (uncompressed) blocks.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let chunks: Vec<&[u8]> = if data.is_empty() { vec![&[][..]] } else { data.chunks(65_535).collect() };
    let last = chunks.len() - 1;
    for (k, chunk) in chunks.into_iter().enumerate() {
        out.push(u8::from(k == last));
        let len = chunk.len() as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(chunk);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + u32::from(x)) % 65_521;
        b = (b + a) % 65_521;
    }
    out.extend_from_slice(&((b << 16) | a).to_be_bytes());
    out
}

/// A zlib stream inflated to exactly `expected` bytes (as `larp_shader`'s native reader does).
fn inflate_exact(source: &[u8], expected: usize) -> Option<Vec<u8>> {
    let mut state = zlib_rs::Inflate::new(true, 15);
    let mut out = vec![0u8; expected];
    let status = state.decompress(source, &mut out, zlib_rs::InflateFlush::Finish).ok()?;
    (status == zlib_rs::Status::StreamEnd && state.total_out() as usize == expected).then_some(out)
}

#[cfg(test)]
mod tests {
    /// Over the title's containers in a file (`LARP_TEST_SHADERS`, as the cache's
    /// `created-shaders.bin`): every `DXBC` container in it is stripped as a run does.
    #[test]
    #[ignore]
    fn strips_the_titles_composites() {
        let Ok(path) = std::env::var("LARP_TEST_SHADERS") else { return };
        // SAFETY: test-only switches, set before anything reads them.
        unsafe {
            std::env::set_var("LARP_VIGNETTE", "0");
            std::env::set_var("LARP_SCREEN_GRADIENT", "0");
            std::env::set_var("LARP_SCREEN_OVERLAY", "0");
        }
        let data = std::fs::read(path).unwrap();
        let (mut seen, mut changed, mut composites) = (0, 0, 0);
        let mut i = 0;
        while let Some(k) = data[i..].windows(4).position(|w| w == b"DXBC") {
            let at = i + k;
            i = at + 4;
            let Some(total) = data.get(at + 0x18..at + 0x1c).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize) else { break };
            let Some(c) = data.get(at..at + total) else { continue };
            if larp_shader::Container::parse(c).is_err() {
                continue;
            }
            seen += 1;
            if c.len() <= 16_384 && c.windows(9).any(|w| w == b"Composite") {
                composites += 1;
            }
            if let Some(out) = super::strip(c, true, true, true) {
                changed += 1;
                let h = blake3::hash(c);
                let hex: String = h.as_bytes()[..8].iter().map(|b| format!("{b:02x}")).collect();
                let name = if c.windows(9).any(|w| w == b"Composite") { "composite" } else { "grid" };
                let replaced = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/shader-replace")).read_dir().map_or(false, |d| {
                    d.flatten().any(|e| e.file_name().to_string_lossy().starts_with(&hex))
                });
                let names: Vec<String> = c
                    .windows(4)
                    .enumerate()
                    .filter(|(_, w)| *w == b"PS_C" || *w == b"PS_L" || *w == b"CS_C")
                    .take(1)
                    .map(|(i, _)| String::from_utf8_lossy(&c[i..(i + 48).min(c.len())]).split('\0').next().unwrap_or("").to_owned())
                    .collect();
                eprintln!("changed {hex} {name} replaced_by_larp={replaced} {names:?}");
                let back = larp_shader::Container::parse(&out).unwrap();
                let progs = larp_shader::native_programs(back.part(larp_shader::FourCC::DXIL).unwrap().data).unwrap();
                assert!(progs.iter().all(|p| super::vignette_branch(p).is_none()));
                larp_shader::emit::translate(&out).expect("the changed container translates");
            }
            i = at + total.max(4);
        }
        eprintln!("containers {seen}, with Composite in them {composites}, changed {changed}");
        assert!(changed > 0);
    }

    #[test]
    fn stored_zlib_inflates_back() {
        let data: Vec<u8> = (0..200_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let packed = super::zlib_stored(&data);
        assert_eq!(super::inflate_exact(&packed, data.len()).as_deref(), Some(&data[..]));
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().take(8).map(|x| format!("{x:02x}")).collect()
}

/// Rockstar's shared `ApplyVignette` guard: `s_buffer_load_dwordx4 s[d:d+3],
/// _, offset=544` -> `s_waitcnt` -> `s_cmp_eq_u32 s[d+3], 0` ->
/// `s_cbranch_scc1 83`; the branch's offset and `s_branch 83` for it.
fn vignette_branch(native: &NativeProgram) -> Option<(usize, u32)> {
    if native.stage != HwStage::Ps {
        return None;
    }
    let insns = gfx10::decode(&native.code).ok()?;
    for w in insns.windows(4) {
        let [i0, i1, i2, i3] = w else { continue };
        if i0.name() != Some("s_buffer_load_dwordx4")
            || i1.name() != Some("s_waitcnt")
            || i2.name() != Some("s_cmp_eq_u32")
            || i3.name() != Some("s_cbranch_scc1")
        {
            continue;
        }
        let Fields::Smem { data: Some(Operand::Scalar { code: d, dwords: 4 }), offset: 544, .. } = i0.fields(native.wave64)
        else {
            continue;
        };
        let Fields::Sop { src, .. } = i2.fields(native.wave64) else {
            continue;
        };
        if src.as_slice() == [Operand::Scalar { code: d.saturating_add(3), dwords: 1 }, Operand::Const(128)]
            && i3.words.first().copied() == Some(0xbf85_0053)
        {
            return Some((i3.offset, 0xbf82_0053));
        }
    }
    None
}

/// The composite's screen overlay: after the load of the four dwords at 1152
/// and the compare of the fourth with 0, the `s_cbranch_scc1` over the blend
/// becomes an `s_branch` to the same place.
fn overlay_branch(native: &NativeProgram) -> Option<(usize, u32)> {
    if native.stage != HwStage::Ps {
        return None;
    }
    let insns = gfx10::decode(&native.code).ok()?;
    let load = insns.iter().position(|i| {
        i.name() == Some("s_buffer_load_dwordx4")
            && matches!(i.fields(native.wave64), Fields::Smem { data: Some(Operand::Scalar { dwords: 4, .. }), offset: 1152, .. })
    })?;
    let Fields::Smem { data: Some(Operand::Scalar { code: d, .. }), .. } = insns[load].fields(native.wave64) else {
        return None;
    };
    let weight = [Operand::Scalar { code: d.saturating_add(3), dwords: 1 }, Operand::Const(128)];
    let cmp = load
        + insns[load..].iter().position(|i| {
            i.name() == Some("s_cmp_eq_u32") && matches!(i.fields(native.wave64), Fields::Sop { ref src, .. } if src.as_slice() == weight)
        })?;
    for i in &insns[cmp + 1..] {
        match i.name() {
            Some("s_cbranch_scc1") => {
                let word = *i.words.first()?;
                return Some((i.offset, 0xbf82_0000 | (word & 0xffff)));
            }
            Some(name) if name.starts_with("v_") || name == "s_waitcnt" || name == "s_nop" => {}
            _ => return None,
        }
    }
    None
}

const ONE: u32 = 0xf2; // the inline constant 1.0
fn mul_by_one(vdst: u32, vsrc1: u32) -> u32 {
    0x0e00_0000 | (vdst << 17) | (vsrc1 << 9) | ONE
}

/// (vdst, vsrc1, src0 as a VGPR) of a one-word VOP2 `v_mul_legacy_f32`.
fn mul(i: &Instruction) -> Option<(u32, u32, u32)> {
    let &[w] = i.words.as_slice() else { return None };
    let src0 = w & 0x1ff;
    (i.name() == Some("v_mul_legacy_f32") && w >> 25 == 0x07 && src0 >= 256).then_some(((w >> 17) & 0xff, (w >> 9) & 0xff, src0 - 256))
}

/// The composite's screen gradient: a colour lerped on the pixel's height
/// (constants from 0x290) and one on its width (from 0x2d0) multiply the
/// scene's colour a channel at a time, six `v_mul_legacy_f32`; made
/// multiplies by 1.0.
fn composite_gradient_muls(native: &NativeProgram) -> Option<Vec<(usize, u32)>> {
    if native.stage != HwStage::Ps {
        return None;
    }
    let insns = gfx10::decode(&native.code).ok()?;
    let load16 = |i: &Instruction, at: i32| {
        i.name() == Some("s_buffer_load_dwordx16")
            && matches!(i.fields(native.wave64), Fields::Smem { data: Some(Operand::Scalar { dwords: 16, .. }), offset, .. } if offset == at)
    };
    let start = insns.iter().position(|i| load16(i, 0x290))?;
    let horizontal = start + insns[start..].iter().position(|i| load16(i, 0x2d0))?;
    let end = horizontal + insns[horizontal..].iter().position(|i| i.name() == Some("s_cbranch_scc1"))?;
    let last_writer = |k: usize, r: u32| (start..k).rev().find(|&j| writes_vgpr(&insns[j], r));
    let lerp_on = |k: usize, r: u32, uv: u32| {
        last_writer(k, r).is_some_and(|j| matches!(insns[j].words.as_slice(), &[w] if w >> 25 == 0x2b && (w >> 9) & 0xff == uv))
    };
    let mut firsts: Vec<(usize, u32, u32)> = Vec::new();
    let mut seconds: Vec<(usize, u32, u32, usize)> = Vec::new();
    for k in horizontal..end {
        let Some((d, s1, s0)) = mul(&insns[k]) else {
            continue;
        };
        let pair = [(s0, s1), (s1, s0)];
        if let Some(&(_, c)) = pair.iter().find(|&&(g, c)| lerp_on(k, g, 5) && !lerp_on(k, c, 5)) {
            firsts.push((k, d, c));
        } else if let Some((a, j)) = pair.iter().find_map(|&(a, h)| {
            let j = last_writer(k, a)?;
            (lerp_on(k, h, 4) && firsts.iter().any(|f| f.0 == j)).then_some((a, j))
        }) {
            seconds.push((k, d, a, j));
        }
    }
    if firsts.len() != 3 || seconds.len() != 3 {
        return None;
    }
    let mut paired: Vec<usize> = seconds.iter().map(|s| s.3).collect();
    paired.sort_unstable();
    paired.dedup();
    if paired.len() != 3 {
        return None;
    }
    Some(
        firsts
            .iter()
            .copied()
            .chain(seconds.iter().map(|&(k, d, a, _)| (k, d, a)))
            .map(|(k, d, src)| (insns[k].offset, mul_by_one(d, src)))
            .collect(),
    )
}

/// The local-exposure grid's copy of the gradient
/// (`CS_ComputeLuminanceBilateralGrid`): taken out with the composite's, or
/// the grid's blocks show where bright meets dark.
fn grid_gradient_muls(native: &NativeProgram) -> Option<Vec<(usize, u32)>> {
    if native.stage != HwStage::Cs {
        return None;
    }
    let insns = gfx10::decode(&native.code).ok()?;
    let last_writer = |k: usize, r: u32| (0..k).rev().find(|&j| writes_vgpr(&insns[j], r));
    let lerp_on = |k: usize, r: u32| {
        last_writer(k, r).and_then(|j| match insns[j].words.as_slice() {
            &[w] if w >> 25 == 0x2b => Some((w >> 9) & 0xff),
            _ => None,
        })
    };
    let sampled = |k: usize, r: u32| last_writer(k, r).is_some_and(|j| insns[j].words.first().is_some_and(|w| w >> 26 == 0x3c));
    let mut firsts: Vec<(usize, u32, u32, u32)> = Vec::new();
    let mut seconds: Vec<(usize, u32, u32, usize, u32)> = Vec::new();
    for k in 0..insns.len() {
        let Some((d, s1, s0)) = mul(&insns[k]) else {
            continue;
        };
        let pair = [(s0, s1), (s1, s0)];
        if let Some((c, x)) = pair.iter().find_map(|&(g, c)| Some((c, lerp_on(k, g).filter(|_| sampled(k, c))?))) {
            firsts.push((k, d, c, x));
        } else if let Some((a, j, y)) = pair.iter().find_map(|&(a, h)| {
            let j = last_writer(k, a)?;
            firsts.iter().any(|f| f.0 == j).then_some(())?;
            Some((a, j, lerp_on(k, h)?))
        }) {
            seconds.push((k, d, a, j, y));
        }
    }
    if firsts.len() != 3 || seconds.len() != 3 {
        return None;
    }
    let (x, y) = (firsts[0].3, seconds[0].4);
    if x == y || firsts.iter().any(|f| f.3 != x) || seconds.iter().any(|s| s.4 != y) {
        return None;
    }
    let mut paired: Vec<usize> = seconds.iter().map(|s| s.3).collect();
    paired.sort_unstable();
    paired.dedup();
    if paired.len() != 3 {
        return None;
    }
    Some(
        firsts
            .iter()
            .map(|&(k, d, c, _)| (k, d, c))
            .chain(seconds.iter().map(|&(k, d, a, _, _)| (k, d, a)))
            .map(|(k, d, src)| (insns[k].offset, mul_by_one(d, src)))
            .collect(),
    )
}

/// Whether `i` may write VGPR `r` (by encoding; memory loads counted as
/// writing four registers, so that a doubt never makes a match).
fn writes_vgpr(i: &Instruction, r: u32) -> bool {
    let Some(&w) = i.words.first() else {
        return false;
    };
    let w1 = i.words.get(1).copied().unwrap_or(0);
    let span = |base: u32, n: u32| (base..base + n).contains(&r);
    if w >> 31 == 0 {
        return match w >> 25 {
            0x3e => false,
            0x3f => (w >> 9) & 0xff != 2 && (w >> 17) & 0xff == r,
            _ => (w >> 17) & 0xff == r,
        };
    }
    match w >> 26 {
        0x35 => (w >> 16) & 0x3ff >= 0x100 && w & 0xff == r,
        0x33 => w & 0xff == r,
        0x32 => (w >> 18) & 0xff == r,
        0x3c => span((w1 >> 8) & 0xff, ((w >> 8) & 0xf).count_ones().max(1)),
        0x38 => span((w1 >> 8) & 0xff, 4),
        0x36 | 0x37 => span(w1 >> 24, 4),
        _ => false,
    }
}

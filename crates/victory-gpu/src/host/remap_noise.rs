//! An experiment (`VICTORY_REMAP_NOISE=<n>`; off unless set): `n` more
//! replaces in the card's page tables ahead of every submission, on a buffer
//! nothing reads. The title's own remaps are some 190 replaces a frame, and
//! the kernel makes the next graphics job wait for each (see
//! `docs/page-table-holds.md`): what more of them cost a frame says what
//! theirs do.
//!
//! A reserved buffer of `2n` tiles and a heap as large. Each call maps every
//! other tile of the buffer to a tile of the heap, the odd ones and the even
//! ones by turns, so that no mapping is the one already there and no two are
//! neighbours the driver could join.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC};

const TILE: u64 = 65536;

fn wanted() -> u32 {
    static N: OnceLock<u32> = OnceLock::new();
    *N.get_or_init(|| std::env::var("VICTORY_REMAP_NOISE").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(0).min(4096))
}

struct Noise {
    buffer: ID3D12Resource,
    heap: ID3D12Heap,
    at: Vec<D3D12_TILED_RESOURCE_COORDINATE>,
    sizes: Vec<D3D12_TILE_REGION_SIZE>,
    flags: Vec<D3D12_TILE_RANGE_FLAGS>,
    counts: Vec<u32>,
}

// SAFETY: made once and used by the submitting thread alone.
unsafe impl Send for Noise {}
// SAFETY: as above.
unsafe impl Sync for Noise {}

fn make(device: &ID3D12Device, n: u32) -> Option<Noise> {
    let bytes = u64::from(n) * 2 * TILE;
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: bytes,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_UNKNOWN,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    };
    let mut buffer: Option<ID3D12Resource> = None;
    let heap_desc = D3D12_HEAP_DESC {
        SizeInBytes: bytes,
        Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
        Alignment: 0,
        Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
    };
    let mut heap: Option<ID3D12Heap> = None;
    // SAFETY: plain creations; the out pointers are ours.
    let made = unsafe {
        device
            .CreateReservedResource(&raw const desc, D3D12_RESOURCE_STATE_COMMON, None, &mut buffer)
            .and_then(|()| device.CreateHeap::<ID3D12Heap>(&raw const heap_desc, &raw mut heap))
    };
    if let Err(e) = made {
        tracing::warn!(error = %e, "VICTORY_REMAP_NOISE: no buffer or heap; nothing is added");
        return None;
    }
    tracing::info!(n, "more replaces in the card's page tables ahead of every submission (VICTORY_REMAP_NOISE)");
    Some(Noise {
        buffer: buffer?,
        heap: heap?,
        at: (0..n).map(|i| D3D12_TILED_RESOURCE_COORDINATE { X: 2 * i, ..Default::default() }).collect(),
        sizes: vec![D3D12_TILE_REGION_SIZE { NumTiles: 1, ..Default::default() }; n as usize],
        flags: vec![D3D12_TILE_RANGE_FLAG_NONE; n as usize],
        counts: vec![1; n as usize],
    })
}

/// A submission is about to go to the card on `queue`.
pub(super) fn before_sending(device: &ID3D12Device, queue: &ID3D12CommandQueue) {
    let n = wanted();
    if n == 0 {
        return;
    }
    static NOISE: OnceLock<Option<Noise>> = OnceLock::new();
    let Some(noise) = NOISE.get_or_init(|| make(device, n)) else {
        return;
    };
    static TURN: AtomicU32 = AtomicU32::new(0);
    let turn = TURN.fetch_add(1, Ordering::Relaxed) & 1;
    let starts: Vec<u32> = (0..n).map(|i| 2 * i + turn).collect();
    // SAFETY: a live reserved buffer and a live heap of ours; `n` regions of
    // one tile each and `n` ranges of one tile each, within both, in arrays
    // of that length that live through the call.
    unsafe {
        queue.UpdateTileMappings(
            &noise.buffer,
            n,
            Some(noise.at.as_ptr()),
            Some(noise.sizes.as_ptr()),
            &noise.heap,
            n,
            Some(noise.flags.as_ptr()),
            Some(starts.as_ptr()),
            Some(noise.counts.as_ptr()),
            D3D12_TILE_MAPPING_FLAG_NONE,
        );
    }
}

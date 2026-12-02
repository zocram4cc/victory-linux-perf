use crate::frame_rate::Patched;
use crate::resolution::Site;

const STOCK_MB: u64 = 6236;
const STOCK_WINDOWS: u64 = 24 << 30;
const SMALLEST_MB: u64 = 3977;
const LARGEST_MB: u64 = 10240;

pub(crate) const POOL: Site = Site {
    at: 0x24796bc,
    what: "the title's page pool (Series X)",
    bytes: &[0x49, 0xbb, 0x00, 0x00, 0xc0, 0x85, 0x01, 0x00, 0x00, 0x00],
};

pub(crate) const WINDOWS: Site = Site {
    at: 0x1e1cfb5,
    what: "each of the title's two address windows for pool pages",
    bytes: &[
        0x34, 0x01, 0x0f, 0xb6, 0xf0, 0x48, 0x83, 0xce, 0x02, 0x48, 0xc1, 0xe6, 0x21,
    ],
};

pub fn asked_mb() -> Option<u64> {
    let spec = std::env::var("VICTORY_TITLE_POOL_MB").ok()?;
    let mb = parse_mb(&spec);
    if mb.is_none() {
        eprintln!(
            "VIctory: VICTORY_TITLE_POOL_MB={spec}: expected {SMALLEST_MB} to {LARGEST_MB} (the title's own is {STOCK_MB})"
        );
    }
    mb
}

pub(crate) fn parse_mb(spec: &str) -> Option<u64> {
    spec.trim()
        .parse::<u64>()
        .ok()
        .filter(|mb| (SMALLEST_MB..=LARGEST_MB).contains(mb))
}

pub(crate) fn windows_bytes(mb: u64) -> u64 {
    (mb * STOCK_WINDOWS)
        .div_ceil(STOCK_MB)
        .next_multiple_of(1 << 30)
        .max(STOCK_WINDOWS)
}

pub(crate) fn pool_code(mb: u64) -> Vec<u8> {
    let mut code = vec![0x49, 0xbb];
    code.extend((mb << 20).to_le_bytes());
    code
}

pub(crate) fn windows_code(bytes: u64) -> Vec<u8> {
    let mut code = vec![0x48, 0xbe];
    code.extend(bytes.to_le_bytes());
    code.extend([0x0f, 0x1f, 0x00]);
    code
}

#[cfg(windows)]
pub fn apply_asked(base: usize, size: usize, series_x: bool) {
    use crate::resolution::{matches, write};
    let Some(mb) = asked_mb() else {
        return;
    };
    if !series_x {
        tracing::warn!(mb, "title pool: VICTORY_TITLE_POOL_MB is for Series X; left as it is");
        println!("title pool: VICTORY_TITLE_POOL_MB is for Series X; left as it is");
        return;
    }
    let windows = windows_bytes(mb);
    let mut asked = vec![(&POOL, pool_code(mb))];
    if windows != STOCK_WINDOWS {
        asked.push((&WINDOWS, windows_code(windows)));
    }
    let value = format!("{mb} MiB, windows 2 x {} GiB", windows >> 30);
    let found = asked
        .iter()
        .map(|(site, _)| (site, unsafe { matches(base, size, site) }))
        .find(|(_, found)| *found != Patched::Done);
    if let Some((site, found)) = found {
        tracing::warn!(
            site = format_args!("{:#x}", site.at),
            what = site.what,
            ?found,
            "title pool: not patched, the title's bytes there are not the ones expected (another build?)"
        );
        println!(
            "title pool: {value}: not patched ({} at title+{:#x}: {found:?})",
            site.what, site.at
        );
        return;
    }
    for (site, code) in &asked {
        let done = unsafe { write(base, size, site, code) };
        tracing::info!(
            site = format_args!("{:#x}", site.at),
            what = site.what,
            value,
            ?done,
            "title pool: patched"
        );
        println!(
            "title pool: {} ({value}) at title+{:#x}: {done:?}",
            site.what, site.at
        );
    }
}

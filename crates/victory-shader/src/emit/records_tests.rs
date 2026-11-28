//! Records (`VICTORY_RECORDS`, coasting's port): what a shader translated with
//! records on reads and emits, and that the translations with records off are
//! the ones the port's base made. Lowering only: nothing runs on a device here.

use super::bitcode::{Arg, pred};
use super::lower::{self, Lowered};
use super::shader::{
    self, RECORD_UNCOVERED, RECORDS_REGION_MOST, RECORDS_REGIONS, RECORDS_RESERVED, USER_RECORDS,
};
#[cfg(windows)]
use super::validator;
use crate::native::{
    ComputeIo, HwStage, NativeProgram, ResourceType, RootParam, RootType, StageIo, UsedResource,
};
use crate::{ShaderError, io, ir, resource, structure};

/// The canonical slot the host keeps for the first records view (`records()`).
const RECORDS_FIRST: u32 = (1 << 21) - 1 - RECORDS_RESERVED;
/// The raw twins of the canonical slots (`raw_views()`).
const RAW_TWINS: u32 = 1 << 21;
/// `records() +` the first region read view, and the first region write view.
const READ_VIEWS: i64 = (RECORDS_FIRST + RECORDS_REGIONS) as i64;
const WRITE_VIEWS: i64 = (RECORDS_FIRST + RECORDS_REGIONS + RECORDS_REGION_MOST) as i64;

/// `s_mov_b32 s2, s0; s_mov_b32 s3, 0`: the table's base in s[2:3].
const TABLE_BASE: [u32; 2] = [0xBE82_0300, 0xBE83_0380];
/// `s_load_dwordx4 s[20:23], s[2:3], 64`: the UAV at table dword 16.
const UAV_LOAD: [u32; 2] = [0x3D << 26 | 2 << 18 | 20 << 6 | 1, 125 << 25 | 64];
/// `buffer_store_dword v4, off, s[20:23], 0`.
const STORE_V4: [u32; 2] = [0xE070_0000, 0x8005_0400];
/// `s_endpgm`.
const END: u32 = 0xBF81_0000;

/// `s_load_dword{,x2,x4,x8} s[dst..], s[base..], off`: `width` is the SMEM opcode.
fn s_load(width: u32, dst: u8, base: u8, off: u32) -> [u32; 2] {
    [
        0x3D << 26 | width << 18 | (dst as u32) << 6 | (base as u32 >> 1),
        125 << 25 | off,
    ]
}

/// A view of the table at user data 0, at dword `table_offset_dwords`.
fn table_view(kind: ResourceType, table_offset_dwords: u32, dwords: u8) -> UsedResource {
    UsedResource {
        kind,
        root: RootType::Table,
        table_offset_dwords,
        lower_bound: 0,
        stride: 0,
        dwords,
        user_data: 0,
        slot: 0,
    }
}

/// A buffer of 4-byte structured elements, as a table's view.
fn structured(kind: ResourceType, table_offset_dwords: u32) -> UsedResource {
    UsedResource {
        stride: 4,
        ..table_view(kind, table_offset_dwords, 4)
    }
}

/// A compute program of `words` whose table (at user data 0) holds `used`.
fn program(words: &[u32], used: Vec<UsedResource>) -> NativeProgram {
    NativeProgram {
        stage: HwStage::Cs,
        wave64: false,
        vgprs: 8,
        layout: vec![RootParam {
            root: RootType::Table,
            table_offset_dwords: 0,
            sgprs: 1,
            base_register: 0,
            user_data: 0,
            slot: 0,
        }],
        used,
        io: StageIo::Cs(ComputeIo {
            rsrc2: 2 << 1,
            threads: [1, 1, 1],
        }),
        code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
    }
}

/// A texture (eight dwords at table entry 0) read with `image_load`, its texel's
/// third channel stored to the UAV at table dword 16.
fn texture() -> NativeProgram {
    let mut w = TABLE_BASE.to_vec();
    w.extend(s_load(3, 8, 2, 0));
    w.extend(UAV_LOAD);
    w.extend([
        0x7E00_0280, // v_mov_b32 v0, 0
        0x7E02_0280, // v_mov_b32 v1, 0
        0xF000_3F88, // image_load v[2:5], v[0:1], s[8:15] dmask:0xf 2D
        0x0002_0200,
    ]);
    w.extend(STORE_V4);
    w.push(END);
    program(
        &w,
        vec![
            table_view(ResourceType::Srv, 0, 8),
            table_view(ResourceType::Uav, 16, 4),
        ],
    )
}

/// A constant buffer (four dwords at table entry 0) read at offset 0x10, the
/// value stored to the UAV.
fn constant_buffer() -> NativeProgram {
    let mut w = TABLE_BASE.to_vec();
    w.extend(s_load(2, 8, 2, 0));
    w.extend([
        0xF428_0404, // s_buffer_load_dwordx4 s[16:19], s[8:11], 0x10
        0xFA00_0010,
        0x7E08_0210, // v_mov_b32 v4, s16
    ]);
    w.extend(UAV_LOAD);
    w.extend(STORE_V4);
    w.push(END);
    program(
        &w,
        vec![
            table_view(ResourceType::Cbv, 0, 4),
            table_view(ResourceType::Uav, 16, 4),
        ],
    )
}

/// A raw buffer (four dwords at table entry 0) read at byte 4, the dword stored
/// to the UAV.
fn raw_buffer() -> NativeProgram {
    let mut w = TABLE_BASE.to_vec();
    w.extend(s_load(2, 8, 2, 0));
    w.extend([
        0xE030_0004, // buffer_load_dword v5, off, s[8:11], 0 offset:4
        0x8002_0500,
        0x7E0A_0505, // v_readfirstlane_b32 s5, v5
        0x7E08_0205, // v_mov_b32 v4, s5
    ]);
    w.extend(UAV_LOAD);
    w.extend(STORE_V4);
    w.push(END);
    program(
        &w,
        vec![
            table_view(ResourceType::Srv, 0, 4),
            table_view(ResourceType::Uav, 16, 4),
        ],
    )
}

/// A structured buffer (table entry 0) read at element 1 by index, the element
/// stored to the UAV.
fn structured_load() -> NativeProgram {
    let mut w = TABLE_BASE.to_vec();
    w.extend(s_load(2, 8, 2, 0));
    w.extend([
        0x7E00_0281, // v_mov_b32 v0, 1 (the element)
        0xE030_2000, // buffer_load_dword v1, v0, s[8:11], 0 idxen
        0x8002_0100,
        0x7E08_0301, // v_mov_b32 v4, v1
    ]);
    w.extend(UAV_LOAD);
    w.extend(STORE_V4);
    w.push(END);
    program(
        &w,
        vec![
            structured(ResourceType::Srv, 0),
            table_view(ResourceType::Uav, 16, 4),
        ],
    )
}

/// A structured buffer (table entry 0) stored at element 1 by index.
fn structured_store() -> NativeProgram {
    let mut w = TABLE_BASE.to_vec();
    w.extend(s_load(2, 8, 2, 0));
    w.extend([
        0x7E00_0281, // v_mov_b32 v0, 1 (the element)
        0x7E08_0287, // v_mov_b32 v4, 7
        0xE070_2000, // buffer_store_dword v4, v0, s[8:11], 0 idxen
        0x8002_0400,
    ]);
    w.push(END);
    program(&w, vec![structured(ResourceType::Uav, 0)])
}

/// A structured buffer (table entry 0) added to at element 1 by index.
fn structured_atomic() -> NativeProgram {
    let mut w = TABLE_BASE.to_vec();
    w.extend(s_load(2, 8, 2, 0));
    w.extend([
        0x7E02_0281, // v_mov_b32 v1, 1 (the element)
        0x7E04_0285, // v_mov_b32 v2, 5
        0xE0C8_2000, // buffer_atomic_add v2, v1, s[8:11], 0 idxen
        0x8002_0201,
    ]);
    w.push(END);
    program(&w, vec![structured(ResourceType::Uav, 0)])
}

/// A byte of a raw buffer (table entry 0) read at byte 3, the byte stored to the UAV.
fn byte_load() -> NativeProgram {
    let mut w = TABLE_BASE.to_vec();
    w.extend(s_load(2, 8, 2, 0));
    w.extend([
        0xE020_0000, // buffer_load_ubyte
        0x8002_0500,
        0x7E0A_0505,
        0x7E08_0205,
    ]);
    w.extend(UAV_LOAD);
    w.extend(STORE_V4);
    w.push(END);
    program(
        &w,
        vec![
            table_view(ResourceType::Srv, 0, 4),
            table_view(ResourceType::Uav, 16, 4),
        ],
    )
}

/// A table constant buffer read at a computed offset (a dynamic index), the
/// values stored to the UAV.
fn dynamic_cbv() -> NativeProgram {
    let mut w: Vec<u32> = vec![
        0xBE85_0380, 0xF408_0202, 0xFA00_0000, 0xF408_0302, 0xFA00_0020, 0xF428_0404, 0xFA00_0010,
        0xF420_0504, 0x0000_0000,
    ];
    for (out, s) in (16..21u32).enumerate() {
        w.push(0x7E00_0000 | 1 << 17 | 0x001 << 9 | s);
        w.push(0x38 << 26 | 0x1C << 18 | (4 * out as u32));
        w.push(0x80 << 24 | (12 >> 2) << 16 | 1 << 8);
    }
    w.push(END);
    let table = |kind: ResourceType, at: u32| UsedResource {
        kind,
        root: RootType::Table,
        table_offset_dwords: at,
        lower_bound: 0,
        stride: 4,
        dwords: 4,
        user_data: 4,
        slot: 1,
    };
    let layout = vec![
        RootParam {
            root: RootType::Constants,
            table_offset_dwords: 0,
            sgprs: 4,
            base_register: 0,
            user_data: 0,
            slot: 0,
        },
        RootParam {
            root: RootType::Table,
            table_offset_dwords: 0,
            sgprs: 1,
            base_register: 0,
            user_data: 4,
            slot: 1,
        },
    ];
    NativeProgram {
        stage: HwStage::Cs,
        wave64: false,
        vgprs: 4,
        layout,
        used: vec![table(ResourceType::Cbv, 0), table(ResourceType::Uav, 8)],
        io: StageIo::Cs(ComputeIo {
            rsrc2: 5 << 1,
            threads: [1, 1, 1],
        }),
        code: w.iter().flat_map(|x| x.to_le_bytes()).collect(),
    }
}

/// A table constant buffer read at a constant offset and nothing else: no UAV
/// store, whose own raw view would supply the twin the test looks for.
fn constant_buffer_only() -> NativeProgram {
    let mut w = TABLE_BASE.to_vec();
    w.extend(s_load(2, 8, 2, 0));
    w.extend([0xF428_0404, 0xFA00_0010]); // s_buffer_load_dwordx4 s[16:19], s[8:11], 0x10
    w.push(END);
    program(&w, vec![table_view(ResourceType::Cbv, 0, 4)])
}

/// Lowers `n` on this thread, with records at `records` (`None`: off), constant
/// buffers read raw when `raw`, and the raw twins from `twins` (0: none).
fn lower_native(
    n: &NativeProgram,
    records: Option<u32>,
    raw: bool,
    twins: u32,
) -> Result<Lowered, ShaderError> {
    shader::RECORDS_HERE.set(records);
    shader::CONSTANTS_RAW_HERE.set(Some(raw));
    shader::RAW_VIEWS_HERE.set(Some(twins));
    let lowered = (|| -> Result<Lowered, ShaderError> {
        let p = ir::build(&n.code, n.wave64, n.vgprs)?;
        let st = structure::structure(&p)?;
        let res = resource::track(&p, &n.layout, n.stage, Some(&st))?;
        let io = io::raise(&p, n)?;
        lower::lower(&lower::Parts {
            native: n,
            p: &p,
            st: &st,
            io: &io,
            res: &res,
            inputs: Vec::new(),
            outputs: Vec::new(),
            prims: Vec::new(),
            mesh_stride: 0,
        })
    })();
    shader::RECORDS_HERE.set(None);
    shader::CONSTANTS_RAW_HERE.set(None);
    shader::RAW_VIEWS_HERE.set(None);
    lowered
}

/// `n` with records on, as the host sets them: constant buffers raw, raw twins on.
fn on(n: &NativeProgram) -> Lowered {
    lower_native(n, Some(RECORDS_FIRST), true, RAW_TWINS).expect("translates with records on")
}

/// [`on`], with the fast inline constant buffer read (`VICTORY_FAST_INLINE_CBV=1`).
fn fast_on(n: &NativeProgram) -> Lowered {
    lower::TEST_FAST_CBV.set(Some(true));
    let l = on(n);
    lower::TEST_FAST_CBV.set(None);
    l
}

/// The instructions named `name` with the constant `k` among their operands.
fn count(l: &Lowered, name: &str, k: i64) -> usize {
    l.emitted
        .iter()
        .filter(|(n, a)| n.as_str() == name && a.contains(&Arg::Const(k)))
        .count()
}

/// The instruction `a` is, if it is one.
fn inst<'a>(l: &'a Lowered, a: &Arg) -> Option<&'a (String, Vec<Arg>)> {
    match a {
        Arg::Inst(i) => l.emitted.get(*i),
        Arg::Const(_) | Arg::Other => None,
    }
}

/// Whether `a` is an instruction named `name` with the constant `k` among its operands.
fn is(l: &Lowered, a: &Arg, name: &str, k: i64) -> bool {
    inst(l, a).is_some_and(|(n, args)| n.as_str() == name && args.contains(&Arg::Const(k)))
}

/// Whether some `name` instruction takes the constant `by` as its second operand
/// and an instruction that is [`is`] `of` with `k` as its first.
fn chained(l: &Lowered, name: &str, by: i64, of: &str, k: i64) -> bool {
    l.emitted.iter().any(|(n, a)| {
        n.as_str() == name
            && a.get(1) == Some(&Arg::Const(by))
            && a.first().is_some_and(|x| is(l, x, of, k))
    })
}

/// How many selects choose between the raw twin of a slot (`Add(_, RAW_TWINS)`)
/// and something else, on a condition the code computes (not a constant).
fn twin_selects(l: &Lowered) -> usize {
    let twin = i64::from(RAW_TWINS);
    l.emitted
        .iter()
        .filter(|(n, a)| {
            n.as_str() == "select"
                && matches!(a.first(), Some(Arg::Inst(_)))
                && a.get(1).is_some_and(|x| is(l, x, "Add", twin))
        })
        .count()
}

/// Whether the region's base is the address less the first page's bytes:
/// `lo - ((entry & 0xFFFF) << 16)`.
fn base_of_region(l: &Lowered) -> bool {
    l.emitted.iter().any(|(n, a)| {
        n.as_str() == "Sub"
            && a.get(1).is_some_and(|x| {
                is(l, x, "Shl", 16)
                    && inst(l, x)
                        .and_then(|(_, sa)| sa.first())
                        .is_some_and(|y| is(l, y, "And", 0xFFFF))
            })
    })
}

/// Validation where the DXIL validator is present (Windows), as the other emit
/// tests do.
#[cfg(windows)]
fn validate(l: &Lowered) {
    if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref())
    {
        v.validate(&mut l.dxil.clone()).unwrap();
    }
}

/// The lowered module is a DXBC container that reads the records view (the user
/// word the host fills with the bound title view heap's records slot), and makes
/// `address_views` raw accesses through a record's address.
fn assert_records(l: &Lowered, address_views: u32) {
    assert!(l.dxil.starts_with(b"DXBC"), "not a DXBC container");
    #[cfg(windows)]
    validate(l);
    assert!(
        l.user_data
            .iter()
            .any(|u| u.root == RootType::Other(USER_RECORDS)),
        "no records view word read: {:?}",
        l.user_data
    );
    assert_eq!(l.address_views, address_views, "address views");
}

#[test]
fn a_texture_through_a_table_reads_the_records_view() {
    let l = on(&texture());
    // The texture is read through its slot; the UAV store is the one address view.
    assert_records(&l, 1);
    assert!(
        count(&l, "And", -32) >= 1,
        "the record's locator is not masked to its 32-byte descriptor"
    );
}

#[test]
fn a_table_constant_buffer_reads_the_records_view() {
    assert_records(&on(&constant_buffer()), 2);
}

#[test]
fn a_raw_buffer_through_a_table_reads_the_records_view() {
    assert_records(&on(&raw_buffer()), 2);
}

#[test]
fn a_structured_buffer_through_a_table_reads_the_records_view() {
    let l = on(&structured_load());
    // The load and the store; the descriptor's count query is the load's view.
    assert_records(&l, 2);
    assert!(
        count(&l, "Add", READ_VIEWS) >= 1,
        "the indexed load does not read the region's read view"
    );
}

#[test]
fn a_raw_read_and_write_go_through_the_region_views_at_their_offsets() {
    let l = on(&raw_buffer());
    assert!(
        count(&l, "Add", READ_VIEWS) >= 1,
        "no region read view at records() + RECORDS_REGIONS + r"
    );
    assert!(
        count(&l, "Add", WRITE_VIEWS) >= 1,
        "no region write view at records() + RECORDS_REGIONS + RECORDS_REGION_MOST + r"
    );
}

#[test]
fn a_structured_count_is_the_record_length_over_the_stride() {
    let l = on(&structured_load());
    assert!(
        count(&l, "UDiv", 4) >= 1,
        "the descriptor's count is not the record's length over its 4-byte stride"
    );
}

#[test]
fn a_structured_store_and_atomic_are_raw_writes_at_their_byte_offsets() {
    for (name, n) in [("store", structured_store()), ("atomic", structured_atomic())] {
        let l = on(&n);
        assert_records(&l, 1);
        assert!(
            count(&l, "Mul", 4) >= 1,
            "{name}: the element index is not scaled to bytes by the stride"
        );
        assert!(
            count(&l, "Add", WRITE_VIEWS) >= 1,
            "{name}: no region write view"
        );
    }
}

#[test]
fn the_region_index_is_clamped_to_the_regions() {
    let l = on(&raw_buffer());
    let most = i64::from(RECORDS_REGION_MOST - 1);
    assert!(
        l.emitted.iter().any(|(n, a)| {
            n.starts_with("call ") && n.contains("binary.i32") && a.contains(&Arg::Const(most))
        }),
        "the region index is not clamped to the 32 region slots"
    );
}

#[test]
fn the_directory_is_read_at_the_page_and_the_base_is_the_offset_in_the_region() {
    let l = on(&raw_buffer());
    // The page is the address's 64 KiB block; its directory entry is one dword.
    assert!(
        chained(&l, "Shl", 2, "LShr", 16),
        "no directory read at (address >> 16) << 2"
    );
    assert!(
        base_of_region(&l),
        "the base is not the address less the region's first page's bytes"
    );
}

#[test]
fn a_directory_entry_with_no_region_in_its_high_half_is_no_region() {
    // The entry is (region + 1) << 16 | the first page: listed by its high half,
    // whatever its low half holds.
    let l = on(&raw_buffer());
    let ne = format!("cmp{}", pred::NE);
    assert!(
        l.emitted.iter().any(|(n, a)| {
            *n == ne
                && a.get(1) == Some(&Arg::Const(0))
                && a.first().is_some_and(|x| is(&l, x, "LShr", 16))
        }),
        "the directory entry is tested whole, not by its high half"
    );
}

#[test]
fn an_uncovered_record_reads_its_raw_twin_through_a_select() {
    let l = on(&raw_buffer());
    assert!(
        twin_selects(&l) >= 1,
        "no select of the raw twin (raw_views() + slot) for an UNCOVERED record"
    );
    assert!(
        count(&l, "And", i64::from(RECORD_UNCOVERED)) >= 1,
        "UNCOVERED is not read from word 3"
    );
}

#[test]
fn a_fast_inline_constant_buffer_reads_its_twin_when_it_is_uncovered() {
    let l = fast_on(&constant_buffer_only());
    assert_records(&l, 1);
    assert!(
        twin_selects(&l) >= 1,
        "the fast inline read takes the address of an UNCOVERED record"
    );
    assert!(
        count(&l, "And", i64::from(RECORD_UNCOVERED)) >= 1,
        "the fast inline read does not test UNCOVERED"
    );
}

#[test]
fn the_fast_inline_constant_buffer_switch_changes_the_translation() {
    let slow = on(&constant_buffer());
    let fast = fast_on(&constant_buffer());
    assert_records(&slow, 2);
    assert_records(&fast, 2);
    assert!(slow.dxil != fast.dxil, "the switch changes the translation");
}

/// Records off: the same programs read no records view and make no address views.
#[test]
fn records_off_reads_no_records_view() {
    for n in [
        texture(),
        constant_buffer(),
        raw_buffer(),
        structured_load(),
    ] {
        let l = lower_native(&n, None, false, 0).expect("translates with records off");
        assert!(l.dxil.starts_with(b"DXBC"));
        assert!(
            !l.user_data
                .iter()
                .any(|u| u.root == RootType::Other(USER_RECORDS)),
            "records view read with records off: {:?}",
            l.user_data
        );
        assert_eq!(l.address_views, 0, "address views with records off");
    }
}

/// FNV-1a over `bytes`: the translations' fingerprint in [`BASELINE`].
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The translations with records off as the port's base (bc9b78ec6) made them:
/// (program, constant buffers raw, raw twins, length of the DXIL, its FNV-1a).
const BASELINE: [(&str, bool, u32, usize, u64); 24] = [
    ("texture", false, 0, 2332, 0xed51_9fd7_1b32_daac),
    ("texture", false, RAW_TWINS, 2400, 0x1307_3d46_177d_d112),
    ("texture", true, 0, 2332, 0xed51_9fd7_1b32_daac),
    ("texture", true, RAW_TWINS, 2400, 0x1307_3d46_177d_d112),
    ("cbv", false, 0, 2164, 0xe032_5704_c3c9_8758),
    ("cbv", false, RAW_TWINS, 2224, 0x0907_3e02_2e53_5835),
    ("cbv", true, 0, 2164, 0xe032_5704_c3c9_8758),
    ("cbv", true, RAW_TWINS, 2296, 0x796d_5e4e_c4b2_a792),
    ("raw", false, 0, 2288, 0x77d2_31f9_509f_ac3c),
    ("raw", false, RAW_TWINS, 2364, 0x7eb7_f368_d878_c556),
    ("raw", true, 0, 2288, 0x77d2_31f9_509f_ac3c),
    ("raw", true, RAW_TWINS, 2364, 0x7eb7_f368_d878_c556),
    ("structured", false, 0, 2216, 0xf312_d40a_8e58_7955),
    ("structured", false, RAW_TWINS, 2296, 0xd23e_659f_97ef_e9c7),
    ("structured", true, 0, 2216, 0xf312_d40a_8e58_7955),
    ("structured", true, RAW_TWINS, 2296, 0xd23e_659f_97ef_e9c7),
    ("ubyte", false, 0, 2296, 0xd1b8_df88_e1af_59bf),
    ("ubyte", false, RAW_TWINS, 2372, 0xb051_da6d_7022_f0e5),
    ("ubyte", true, 0, 2296, 0xd1b8_df88_e1af_59bf),
    ("ubyte", true, RAW_TWINS, 2372, 0xb051_da6d_7022_f0e5),
    ("dyn_cbv", false, 0, 2360, 0x42c7_fe6d_e996_08f8),
    ("dyn_cbv", false, RAW_TWINS, 2424, 0x8719_ce44_109f_8ddb),
    ("dyn_cbv", true, 0, 2360, 0x42c7_fe6d_e996_08f8),
    ("dyn_cbv", true, RAW_TWINS, 2452, 0xbd83_b031_c47e_4181),
];

/// The baseline's programs, by name.
fn baseline_programs() -> Vec<(&'static str, NativeProgram)> {
    vec![
        ("texture", texture()),
        ("cbv", constant_buffer()),
        ("raw", raw_buffer()),
        ("structured", structured_load()),
        ("ubyte", byte_load()),
        ("dyn_cbv", dynamic_cbv()),
    ]
}

/// With records off the translations are the port's base's bytes, for constant
/// buffers read raw or not, with and without raw twins.
#[test]
fn records_off_translations_are_the_baseline_bytes() {
    let programs = baseline_programs();
    for (name, raw, twins, len, hash) in BASELINE {
        let (_, n) = programs
            .iter()
            .find(|(p, _)| *p == name)
            .expect("a baseline program");
        let l = lower_native(n, None, raw, twins).expect("translates with records off");
        assert_eq!(
            (l.dxil.len(), fnv(&l.dxil)),
            (len, hash),
            "{name}: constant buffers raw {raw}, raw twins {twins}"
        );
        assert_eq!(l.address_views, 0, "{name}: address views with records off");
    }
}

// SPDX-License-Identifier: Apache-2.0
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Card `W48-QRLIB-READER-SHAPES`: artifact shapes for the symbol readers.
//!
//! Exercises all 6 shapes from specification §L14.8 limitation 9:
//! 1. ELF shared objects without section headers (`e_shnum == 0`), read via
//!    `PT_DYNAMIC` + `PT_LOAD` (`DT_HASH` and `DT_GNU_HASH`), failing closed
//!    when any table or segment is missing or out of bounds.
//! 2. Universal (fat) Mach-O files and archives (`0xCAFEBABE`, `0xBEBAFECA`,
//!    `0xCAFEBABF`, `0xBFBAFECA`) -> `ArtifactRefusal::FatMachO`.
//! 3. COFF `/bigobj` and anonymous LTCG objects (`0x0000 0xFFFF`, `Version >= 1`)
//!    -> `ArtifactRefusal::CoffBigObjOrLtcg`.
//! 4. Thin archives (`!<thin>\n`) -> `ArtifactRefusal::ThinArchive`.
//! 5. LLVM bitcode archive members (`BC\xc0\xde` and `0x0B17C0DE`)
//!    -> `ArtifactRefusal::LlvmBitcodeMember`.
//! 6. Nested `ld` scripts: bounded up to `MAX_LD_SCRIPT_DEPTH` (4) with cycle
//!    detection (`LdScriptDepthExceeded`, `LdScriptCycle`).

use std::collections::BTreeMap;

use qcore_c_gateway::linkage::artifact::{
    ArtifactRefusal, FileKind, MAX_LD_SCRIPT_DEPTH, TargetFacts, read_artifact,
};
use qcore_c_gateway::linkage::{Binding, SymbolRefusal, resolve};

fn elf() -> TargetFacts {
    TargetFacts::from_triple("x86_64-pc-linux-gnu").unwrap()
}

fn mac() -> TargetFacts {
    TargetFacts::from_triple("x86_64-apple-macos11").unwrap()
}

fn win() -> TargetFacts {
    TargetFacts::from_triple("x86_64-pc-windows-msvc").unwrap()
}

fn files(entries: &[(&str, &[u8])]) -> impl Fn(&str) -> Result<Vec<u8>, String> + use<> {
    let map: BTreeMap<String, Vec<u8>> = entries
        .iter()
        .map(|(name, bytes)| ((*name).to_owned(), bytes.to_vec()))
        .collect();
    move |name: &str| {
        map.get(name)
            .cloned()
            .ok_or_else(|| format!("no file `{name}`"))
    }
}

/// Build a minimal `ar` archive containing the given `(name, data)` members.
fn build_ar_archive(members: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"!<arch>\n");
    for (name, data) in members {
        let mut header = [b' '; 60];
        let name_field = format!("{name}/");
        assert!(name_field.len() <= 16);
        header[..name_field.len()].copy_from_slice(name_field.as_bytes());
        // mtime, uid, gid, mode
        header[16..17].copy_from_slice(b"0");
        header[28..29].copy_from_slice(b"0");
        header[34..35].copy_from_slice(b"0");
        header[40..46].copy_from_slice(b"100644");
        let size_field = data.len().to_string();
        assert!(size_field.len() <= 10);
        header[48..48 + size_field.len()].copy_from_slice(size_field.as_bytes());
        header[58..60].copy_from_slice(b"`\n");
        out.extend_from_slice(&header);
        out.extend_from_slice(data);
        if data.len() % 2 == 1 {
            out.push(b'\n');
        }
    }
    out
}

#[derive(Clone, Copy)]
enum HashKind {
    SysV,
    Gnu,
    None,
}

/// Build a synthetic ELF64 LE `ET_DYN` shared object with **zero section headers**
/// (`e_shoff = 0, e_shnum = 0`) whose dynamic symbols live behind `PT_LOAD` + `PT_DYNAMIC`.
///
/// Symbols encoded:
/// - index 0: STN_UNDEF
/// - index 1: `qr_dyn_ext` (GLOBAL, UND)
/// - index 2: `qr_dyn_add` (GLOBAL, DEFAULT, defined in section 1)
/// - index 3: `qr_dyn_weak` (WEAK, DEFAULT, defined in section 1)
/// - index 4: `qr_dyn_hidden` (GLOBAL, HIDDEN, defined in section 1)
fn build_elf64_no_sections(hash_kind: HashKind, include_pt_dynamic: bool) -> Vec<u8> {
    const BASE_VADDR: u64 = 0x40_0000;
    const EHDR_SIZE: usize = 64;
    const PHDR_SIZE: usize = 56;
    let phnum: u16 = if include_pt_dynamic { 2 } else { 1 };

    // String table
    let mut strtab = Vec::new();
    strtab.push(0); // offset 0 = ""
    let off_soname = strtab.len() as u64;
    strtab.extend_from_slice(b"libqr_nosect.so.1\0");
    let off_ext = strtab.len() as u32;
    strtab.extend_from_slice(b"qr_dyn_ext\0");
    let off_add = strtab.len() as u32;
    strtab.extend_from_slice(b"qr_dyn_add\0");
    let off_weak = strtab.len() as u32;
    strtab.extend_from_slice(b"qr_dyn_weak\0");
    let off_hidden = strtab.len() as u32;
    strtab.extend_from_slice(b"qr_dyn_hidden\0");
    while strtab.len() % 8 != 0 {
        strtab.push(0);
    }

    // Symbol table: 5 Elf64_Sym entries (24 bytes each)
    let mut symtab = Vec::new();
    let mut push_sym = |st_name: u32, st_info: u8, st_other: u8, st_shndx: u16| {
        symtab.extend_from_slice(&st_name.to_le_bytes());
        symtab.push(st_info);
        symtab.push(st_other);
        symtab.extend_from_slice(&st_shndx.to_le_bytes());
        symtab.extend_from_slice(&0u64.to_le_bytes()); // st_value
        symtab.extend_from_slice(&0u64.to_le_bytes()); // st_size
    };
    push_sym(0, 0, 0, 0); // 0: STN_UNDEF
    push_sym(off_ext, (1 << 4) | 2, 0, 0); // 1: GLOBAL FUNC UNDEF
    push_sym(off_add, (1 << 4) | 2, 0, 1); // 2: GLOBAL FUNC DEFAULT
    push_sym(off_weak, (2 << 4) | 2, 0, 1); // 3: WEAK FUNC DEFAULT
    push_sym(off_hidden, (1 << 4) | 2, 2, 1); // 4: GLOBAL FUNC STV_HIDDEN

    // Hash table
    let mut hash_table = Vec::new();
    match hash_kind {
        HashKind::SysV => {
            // nbucket = 1, nchain = 5
            hash_table.extend_from_slice(&1u32.to_le_bytes());
            hash_table.extend_from_slice(&5u32.to_le_bytes());
            hash_table.extend_from_slice(&2u32.to_le_bytes()); // bucket[0]
            for chain in [0u32, 0, 3, 4, 0] {
                hash_table.extend_from_slice(&chain.to_le_bytes());
            }
        }
        HashKind::Gnu => {
            // nbuckets = 2, symoffset = 2, bloom_size = 1, bloom_shift = 6
            hash_table.extend_from_slice(&2u32.to_le_bytes()); // nbuckets
            hash_table.extend_from_slice(&2u32.to_le_bytes()); // symoffset
            hash_table.extend_from_slice(&1u32.to_le_bytes()); // bloom_size
            hash_table.extend_from_slice(&6u32.to_le_bytes()); // bloom_shift
            hash_table.extend_from_slice(&0u64.to_le_bytes()); // bloom[0] (64-bit word)
            // buckets: bucket[0] = 2 (sym 2), bucket[1] = 3 (syms 3 -> 4)
            hash_table.extend_from_slice(&2u32.to_le_bytes());
            hash_table.extend_from_slice(&3u32.to_le_bytes());
            // chains for indices 2, 3, 4:
            // idx 2: end-of-chain (bit 0 = 1)
            // idx 3: continues (bit 0 = 0)
            // idx 4: end-of-chain (bit 0 = 1)
            hash_table.extend_from_slice(&0x1234_5671u32.to_le_bytes());
            hash_table.extend_from_slice(&0xabcd_ef00u32.to_le_bytes());
            hash_table.extend_from_slice(&0xfeed_facfu32.to_le_bytes());
        }
        HashKind::None => {}
    }
    while hash_table.len() % 8 != 0 {
        hash_table.push(0);
    }

    let phoff = EHDR_SIZE as u64;
    let payload_start = EHDR_SIZE + (phnum as usize) * PHDR_SIZE;
    let strtab_off = payload_start as u64;
    let symtab_off = strtab_off + strtab.len() as u64;
    let hash_off = symtab_off + symtab.len() as u64;
    let dyn_off = hash_off + hash_table.len() as u64;

    let mut dyn_entries: Vec<(u64, u64)> = vec![
        (5, BASE_VADDR + strtab_off), // DT_STRTAB
        (10, strtab.len() as u64),    // DT_STRSZ
        (6, BASE_VADDR + symtab_off), // DT_SYMTAB
        (11, 24),                     // DT_SYMENT
        (14, off_soname),             // DT_SONAME
    ];
    match hash_kind {
        HashKind::SysV => dyn_entries.push((4, BASE_VADDR + hash_off)), // DT_HASH
        HashKind::Gnu => dyn_entries.push((0x6fff_fef5, BASE_VADDR + hash_off)), // DT_GNU_HASH
        HashKind::None => {}
    }
    dyn_entries.push((0, 0)); // DT_NULL

    let mut dyn_bytes = Vec::new();
    for (tag, val) in dyn_entries {
        dyn_bytes.extend_from_slice(&tag.to_le_bytes());
        dyn_bytes.extend_from_slice(&val.to_le_bytes());
    }

    let total_size = dyn_off + dyn_bytes.len() as u64;

    let mut out = vec![0u8; EHDR_SIZE];
    out[0..4].copy_from_slice(b"\x7fELF");
    out[4] = 2; // ELFCLASS64
    out[5] = 1; // ELFDATA2LSB
    out[6] = 1; // EV_CURRENT
    out[16..18].copy_from_slice(&3u16.to_le_bytes()); // ET_DYN
    out[18..20].copy_from_slice(&62u16.to_le_bytes()); // EM_X86_64
    out[20..24].copy_from_slice(&1u32.to_le_bytes()); // EV_CURRENT
    out[32..40].copy_from_slice(&phoff.to_le_bytes()); // e_phoff
    out[40..48].copy_from_slice(&0u64.to_le_bytes()); // e_shoff = 0 (NO SECTION HEADERS)
    out[52..54].copy_from_slice(&(EHDR_SIZE as u16).to_le_bytes()); // e_ehsize
    out[54..56].copy_from_slice(&(PHDR_SIZE as u16).to_le_bytes()); // e_phentsize
    out[56..58].copy_from_slice(&phnum.to_le_bytes()); // e_phnum
    out[58..60].copy_from_slice(&0u16.to_le_bytes()); // e_shentsize = 0
    out[60..62].copy_from_slice(&0u16.to_le_bytes()); // e_shnum = 0

    let push_phdr = |buf: &mut Vec<u8>, p_type: u32, p_offset: u64, p_vaddr: u64, p_filesz: u64| {
        buf.extend_from_slice(&p_type.to_le_bytes());
        buf.extend_from_slice(&5u32.to_le_bytes()); // PF_R | PF_X
        buf.extend_from_slice(&p_offset.to_le_bytes());
        buf.extend_from_slice(&p_vaddr.to_le_bytes());
        buf.extend_from_slice(&p_vaddr.to_le_bytes()); // p_paddr
        buf.extend_from_slice(&p_filesz.to_le_bytes());
        buf.extend_from_slice(&p_filesz.to_le_bytes()); // p_memsz
        buf.extend_from_slice(&0x1000u64.to_le_bytes()); // p_align
    };

    // PT_LOAD covering the whole file at BASE_VADDR
    push_phdr(&mut out, 1, 0, BASE_VADDR, total_size);
    if include_pt_dynamic {
        push_phdr(
            &mut out,
            2,
            dyn_off,
            BASE_VADDR + dyn_off,
            dyn_bytes.len() as u64,
        );
    }

    assert_eq!(out.len(), payload_start);
    out.extend_from_slice(&strtab);
    out.extend_from_slice(&symtab);
    out.extend_from_slice(&hash_table);
    out.extend_from_slice(&dyn_bytes);
    assert_eq!(out.len() as u64, total_size);
    out
}

// ---------------------------------------------------------------------------
// Shape 1: ELF shared object without section headers (`PT_DYNAMIC` fallback)
// ---------------------------------------------------------------------------

#[test]
fn elf_shared_object_without_sections_reads_via_pt_dynamic_sysv_hash() {
    let so = build_elf64_no_sections(HashKind::SysV, true);
    let read = read_artifact(
        "libqr_nosect.so",
        &files(&[("libqr_nosect.so", &so)]),
        &elf(),
    )
    .expect("PT_DYNAMIC shared object with DT_HASH must be read");
    assert!(read.dynamic);
    assert_eq!(read.files[0].kind, FileKind::SharedObject);
    assert_eq!(read.files[0].soname.as_deref(), Some("libqr_nosect.so.1"));

    let add = resolve(&read.table, "qr_dyn_add").unwrap();
    assert_eq!(add.binding, Binding::Global);
    let weak = resolve(&read.table, "qr_dyn_weak").unwrap();
    assert_eq!(weak.binding, Binding::Weak);
    assert!(matches!(
        resolve(&read.table, "qr_dyn_hidden"),
        Err(SymbolRefusal::LocalOnly { .. })
    ));
    assert!(matches!(
        resolve(&read.table, "qr_dyn_ext"),
        Err(SymbolRefusal::Undefined { .. })
    ));
}

#[test]
fn elf_shared_object_without_sections_reads_via_pt_dynamic_gnu_hash() {
    let so = build_elf64_no_sections(HashKind::Gnu, true);
    let read = read_artifact(
        "libqr_nosect_gnu.so",
        &files(&[("libqr_nosect_gnu.so", &so)]),
        &elf(),
    )
    .expect("PT_DYNAMIC shared object with DT_GNU_HASH must be read");
    assert_eq!(read.files[0].kind, FileKind::SharedObject);
    assert_eq!(read.files[0].soname.as_deref(), Some("libqr_nosect.so.1"));
    assert_eq!(
        resolve(&read.table, "qr_dyn_add").unwrap().binding,
        Binding::Global
    );
    assert_eq!(
        resolve(&read.table, "qr_dyn_weak").unwrap().binding,
        Binding::Weak
    );
    assert!(matches!(
        resolve(&read.table, "qr_dyn_hidden"),
        Err(SymbolRefusal::LocalOnly { .. })
    ));
}

#[test]
fn elf_shared_object_without_sections_fails_closed_when_dynamic_tables_missing_or_oob() {
    // Missing PT_DYNAMIC entirely
    let no_dyn = build_elf64_no_sections(HashKind::SysV, false);
    assert!(matches!(
        read_artifact("no_dyn.so", &files(&[("no_dyn.so", &no_dyn)]), &elf()),
        Err(ArtifactRefusal::Malformed { .. })
    ));

    // Missing both DT_HASH and DT_GNU_HASH
    let no_hash = build_elf64_no_sections(HashKind::None, true);
    assert!(matches!(
        read_artifact("no_hash.so", &files(&[("no_hash.so", &no_hash)]), &elf()),
        Err(ArtifactRefusal::Malformed { .. })
    ));

    // Truncated file (PT_LOAD filesz extends past EOF)
    let truncated = &build_elf64_no_sections(HashKind::SysV, true)[..128];
    assert!(matches!(
        read_artifact("trunc.so", &files(&[("trunc.so", truncated)]), &elf()),
        Err(ArtifactRefusal::Malformed { .. })
    ));
}

// ---------------------------------------------------------------------------
// Shape 2: Universal (fat) Mach-O files and archives
// ---------------------------------------------------------------------------

#[test]
fn universal_fat_macho_is_refused_with_distinct_variant_for_all_magics() {
    for (label, magic) in [
        ("fat_be32", 0xcafe_babeu32.to_be_bytes()),
        ("fat_le32", 0xbeba_fecau32.to_be_bytes()),
        ("fat_be64", 0xcafe_babfu32.to_be_bytes()),
        ("fat_le64", 0xbfba_fecau32.to_be_bytes()),
    ] {
        let mut fat = Vec::new();
        fat.extend_from_slice(&magic);
        fat.extend_from_slice(&2u32.to_be_bytes()); // nfat_arch = 2
        fat.extend_from_slice(&[0u8; 40]);
        let name = format!("lib{label}.dylib");
        assert_eq!(
            read_artifact(&name, &files(&[(&name, &fat)]), &mac()),
            Err(ArtifactRefusal::FatMachO { reference: name }),
            "fat Mach-O magic {label} must refuse with ArtifactRefusal::FatMachO"
        );
    }

    // Fat Mach-O inside an ar archive member
    let mut fat_member = Vec::new();
    fat_member.extend_from_slice(&0xcafe_babeu32.to_be_bytes());
    fat_member.extend_from_slice(&[0u8; 20]);
    let ar = build_ar_archive(&[("fat.o", &fat_member)]);
    assert_eq!(
        read_artifact("libfat.a", &files(&[("libfat.a", &ar)]), &mac()),
        Err(ArtifactRefusal::FatMachO {
            reference: "libfat.a(fat.o)".into()
        })
    );
}

// ---------------------------------------------------------------------------
// Shape 3: COFF `/bigobj` and anonymous LTCG objects
// ---------------------------------------------------------------------------

#[test]
fn coff_bigobj_and_ltcg_anonymous_objects_are_refused_with_distinct_variant() {
    // ANON_OBJECT_HEADER_BIGOBJ: Sig1 = 0x0000, Sig2 = 0xFFFF, Version = 2, Machine = 0x8664
    let mut bigobj = vec![0u8; 56];
    bigobj[0..2].copy_from_slice(&0x0000u16.to_le_bytes());
    bigobj[2..4].copy_from_slice(&0xffffu16.to_le_bytes());
    bigobj[4..6].copy_from_slice(&2u16.to_le_bytes());
    bigobj[6..8].copy_from_slice(&0x8664u16.to_le_bytes());
    let bigobj_lib = build_ar_archive(&[("big.obj", &bigobj)]);
    assert_eq!(
        read_artifact("big.lib", &files(&[("big.lib", &bigobj_lib)]), &win()),
        Err(ArtifactRefusal::CoffBigObjOrLtcg {
            reference: "big.lib(big.obj)".into()
        })
    );

    // ANON_OBJECT_HEADER (LTCG /GL): Sig1 = 0x0000, Sig2 = 0xFFFF, Version = 1, Machine = 0x8664
    let mut ltcg = vec![0u8; 40];
    ltcg[0..2].copy_from_slice(&0x0000u16.to_le_bytes());
    ltcg[2..4].copy_from_slice(&0xffffu16.to_le_bytes());
    ltcg[4..6].copy_from_slice(&1u16.to_le_bytes());
    ltcg[6..8].copy_from_slice(&0x8664u16.to_le_bytes());
    let ltcg_lib = build_ar_archive(&[("ltcg.obj", &ltcg)]);
    assert_eq!(
        read_artifact("ltcg.lib", &files(&[("ltcg.lib", &ltcg_lib)]), &win()),
        Err(ArtifactRefusal::CoffBigObjOrLtcg {
            reference: "ltcg.lib(ltcg.obj)".into()
        })
    );

    // Bare anonymous object passed directly
    assert_eq!(
        read_artifact("bare_big.obj", &files(&[("bare_big.obj", &bigobj)]), &win()),
        Err(ArtifactRefusal::CoffBigObjOrLtcg {
            reference: "bare_big.obj".into()
        })
    );
}

// ---------------------------------------------------------------------------
// Shape 4: Thin archives (`!<thin>\n`)
// ---------------------------------------------------------------------------

#[test]
fn thin_archive_is_refused_with_distinct_variant() {
    let thin = b"!<thin>\n//                                              16        `\nexternal_member.o\n";
    assert_eq!(
        read_artifact("libthin.a", &files(&[("libthin.a", thin)]), &elf()),
        Err(ArtifactRefusal::ThinArchive {
            reference: "libthin.a".into()
        })
    );
}

// ---------------------------------------------------------------------------
// Shape 5: LLVM bitcode archive members (`BC\xc0\xde` and wrapper `0x0B17C0DE`)
// ---------------------------------------------------------------------------

#[test]
fn llvm_bitcode_archive_members_are_refused_with_distinct_variant() {
    let raw_bc = b"BC\xc0\xde\x35\x14\x00\x00\x05\x00\x00\x00";
    let ar_raw = build_ar_archive(&[("lto.o", raw_bc)]);
    assert_eq!(
        read_artifact("liblto.a", &files(&[("liblto.a", &ar_raw)]), &elf()),
        Err(ArtifactRefusal::LlvmBitcodeMember {
            reference: "liblto.a(lto.o)".into()
        })
    );

    let wrapped_bc = [0xdeu8, 0xc0, 0x17, 0x0b, 0, 0, 0, 0, 20, 0, 0, 0];
    let ar_wrapped = build_ar_archive(&[("lto_wrap.o", &wrapped_bc)]);
    assert_eq!(
        read_artifact(
            "liblto_wrap.a",
            &files(&[("liblto_wrap.a", &ar_wrapped)]),
            &mac()
        ),
        Err(ArtifactRefusal::LlvmBitcodeMember {
            reference: "liblto_wrap.a(lto_wrap.o)".into()
        })
    );
}

// ---------------------------------------------------------------------------
// Shape 6: Bounded nested `ld` scripts with cycle detection
// ---------------------------------------------------------------------------

#[test]
fn nested_ld_scripts_up_to_max_depth_succeed_and_pin_every_script() {
    assert_eq!(MAX_LD_SCRIPT_DEPTH, 4);
    let so = build_elf64_no_sections(HashKind::SysV, true);
    let s1 = b"GROUP ( /lib/s2.ld )";
    let s2 = b"INPUT ( AS_NEEDED ( /lib/s3.ld ) )";
    let s3 = b"GROUP ( /lib/s4.ld )";
    let s4 = b"INPUT ( /lib/libqr_nosect.so )";
    let loader = files(&[
        ("/lib/s1.ld", s1),
        ("/lib/s2.ld", s2),
        ("/lib/s3.ld", s3),
        ("/lib/s4.ld", s4),
        ("/lib/libqr_nosect.so", &so),
    ]);
    let read = read_artifact("/lib/s1.ld", &loader, &elf())
        .expect("4-level nested ld script must succeed");
    assert!(read.dynamic);
    let kinds: Vec<FileKind> = read.files.iter().map(|f| f.kind).collect();
    assert_eq!(
        kinds,
        [
            FileKind::LdScript,
            FileKind::LdScript,
            FileKind::LdScript,
            FileKind::LdScript,
            FileKind::SharedObject,
        ]
    );
    // `AS_NEEDED` on `/lib/s3.ld` propagates to `/lib/s4.ld` and `/lib/libqr_nosect.so`.
    assert!(!read.files[0].as_needed);
    assert!(!read.files[1].as_needed);
    assert!(read.files[2].as_needed);
    assert!(read.files[3].as_needed);
    assert!(read.files[4].as_needed);
    assert_eq!(
        resolve(&read.table, "qr_dyn_add").unwrap().binding,
        Binding::Global
    );
}

#[test]
fn nested_ld_script_exceeding_max_depth_is_refused() {
    let so = build_elf64_no_sections(HashKind::SysV, true);
    let loader = files(&[
        ("/lib/s1.ld", b"GROUP ( /lib/s2.ld )"),
        ("/lib/s2.ld", b"GROUP ( /lib/s3.ld )"),
        ("/lib/s3.ld", b"GROUP ( /lib/s4.ld )"),
        ("/lib/s4.ld", b"GROUP ( /lib/s5.ld )"),
        ("/lib/s5.ld", b"GROUP ( /lib/libqr_nosect.so )"),
        ("/lib/libqr_nosect.so", &so),
    ]);
    assert_eq!(
        read_artifact("/lib/s1.ld", &loader, &elf()),
        Err(ArtifactRefusal::LdScriptDepthExceeded {
            reference: "/lib/s5.ld".into(),
            depth: 5,
            max_depth: MAX_LD_SCRIPT_DEPTH,
        })
    );
}

#[test]
fn cyclic_ld_scripts_are_refused_with_cycle_path() {
    // Direct self-cycle
    let self_loader = files(&[("/lib/self.ld", b"GROUP ( /lib/self.ld )")]);
    assert_eq!(
        read_artifact("/lib/self.ld", &self_loader, &elf()),
        Err(ArtifactRefusal::LdScriptCycle {
            reference: "/lib/self.ld".into(),
            cycle: vec!["/lib/self.ld".into(), "/lib/self.ld".into()],
        })
    );

    // Indirect 3-node cycle: a -> b -> c -> a
    let cycle_loader = files(&[
        ("/lib/a.ld", b"GROUP ( /lib/b.ld )"),
        ("/lib/b.ld", b"GROUP ( /lib/c.ld )"),
        ("/lib/c.ld", b"GROUP ( /lib/a.ld )"),
    ]);
    assert_eq!(
        read_artifact("/lib/a.ld", &cycle_loader, &elf()),
        Err(ArtifactRefusal::LdScriptCycle {
            reference: "/lib/a.ld".into(),
            cycle: vec![
                "/lib/a.ld".into(),
                "/lib/b.ld".into(),
                "/lib/c.ld".into(),
                "/lib/a.ld".into(),
            ],
        })
    );
}

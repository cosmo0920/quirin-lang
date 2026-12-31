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

//! ELF: relocatable objects (`.symtab`) and shared objects (`.dynsym` with
//! `.gnu.version`/`.gnu.version_d`, and `DT_SONAME`).
//!
//! Both classes (32/64-bit) and both byte orders are read. Shared objects
//! without section headers (`e_shnum == 0` or `e_shoff == 0`) are read through
//! `PT_DYNAMIC` and `PT_LOAD` program headers (`DT_SYMTAB`, `DT_STRTAB`,
//! `DT_STRSZ`, `DT_HASH`/`DT_GNU_HASH`, optional `DT_SONAME` and
//! `DT_VERSYM`/`DT_VERDEF`), failing closed if any table or segment is missing
//! or out of bounds (`W48-QRLIB-READER-SHAPES`).

use super::bytes::{Bytes, Endian, ReadError, checked_extent};
use super::{Binding, Definition, SymbolRecord, SymbolTable, SymbolVersion};

const SHT_SYMTAB: u32 = 2;
const SHT_DYNAMIC: u32 = 6;
const SHT_DYNSYM: u32 = 11;
const SHT_GNU_VERDEF: u32 = 0x6fff_fffd;
const SHT_GNU_VERSYM: u32 = 0x6fff_ffff;

const ET_REL: u16 = 1;
const ET_DYN: u16 = 3;

const STB_LOCAL: u8 = 0;
const STB_GLOBAL: u8 = 1;
const STB_WEAK: u8 = 2;
const STB_GNU_UNIQUE: u8 = 10;

const STT_SECTION: u8 = 3;
const STT_FILE: u8 = 4;
const STT_GNU_IFUNC: u8 = 10;

const SHN_UNDEF: u16 = 0;

const STV_HIDDEN: u8 = 2;
const STV_INTERNAL: u8 = 1;

const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;

const DT_NULL: u64 = 0;
const DT_HASH: u64 = 4;
const DT_STRTAB: u64 = 5;
const DT_SYMTAB: u64 = 6;
const DT_STRSZ: u64 = 10;
const DT_SYMENT: u64 = 11;
const DT_SONAME: u64 = 14;
const DT_GNU_HASH: u64 = 0x6fff_fef5;
const DT_VERSYM: u64 = 0x6fff_fff0;
const DT_VERDEF: u64 = 0x6fff_fffc;
const DT_VERDEFNUM: u64 = 0x6fff_fffd;

const VERSYM_HIDDEN: u16 = 0x8000;

/// Whether `data` starts with the ELF magic.
#[must_use]
pub fn is_elf(data: &[u8]) -> bool {
    data.starts_with(b"\x7fELF")
}

/// The kind of ELF file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElfKind {
    Relocatable,
    Shared,
}

#[derive(Clone, Copy)]
struct Header {
    wide: bool,
    endian: Endian,
    kind: u16,
    machine: u16,
    phoff: u64,
    phentsize: u64,
    phnum: u64,
    shoff: u64,
    shentsize: u64,
    shnum: u64,
}

#[derive(Clone, Copy, Debug)]
struct ProgramHeader {
    kind: u32,
    offset: u64,
    vaddr: u64,
    filesz: u64,
}

#[derive(Clone, Copy, Debug)]
struct Section {
    kind: u32,
    offset: u64,
    size: u64,
    link: u32,
    entsize: u64,
}

fn header(bytes: &Bytes<'_>) -> Result<Header, ReadError> {
    if !is_elf(bytes.data()) {
        return Err(ReadError::new(
            "ELF header",
            "the `\\x7fELF` magic is absent",
        ));
    }
    let wide = match bytes.u8(4)? {
        1 => false,
        2 => true,
        other => {
            return Err(ReadError::new(
                "ELF header",
                format!("class {other} is neither ELF32 nor ELF64"),
            ));
        }
    };
    let endian = match bytes.u8(5)? {
        1 => Endian::Little,
        2 => Endian::Big,
        other => {
            return Err(ReadError::new(
                "ELF header",
                format!("data encoding {other} is neither little- nor big-endian"),
            ));
        }
    };
    let kind = bytes.u16(16, endian)?;
    let machine = bytes.u16(18, endian)?;
    let (phoff, phentsize, phnum, shoff, shentsize, shnum) = if wide {
        (
            bytes.u64(32, endian)?,
            u64::from(bytes.u16(54, endian)?),
            u64::from(bytes.u16(56, endian)?),
            bytes.u64(40, endian)?,
            u64::from(bytes.u16(58, endian)?),
            u64::from(bytes.u16(60, endian)?),
        )
    } else {
        (
            u64::from(bytes.u32(28, endian)?),
            u64::from(bytes.u16(42, endian)?),
            u64::from(bytes.u16(44, endian)?),
            u64::from(bytes.u32(32, endian)?),
            u64::from(bytes.u16(46, endian)?),
            u64::from(bytes.u16(48, endian)?),
        )
    };
    Ok(Header {
        wide,
        endian,
        kind,
        machine,
        phoff,
        phentsize,
        phnum,
        shoff,
        shentsize,
        shnum,
    })
}

fn program_headers(bytes: &Bytes<'_>, header: &Header) -> Result<Vec<ProgramHeader>, ReadError> {
    if header.phnum == 0 || header.phoff == 0 {
        return Err(ReadError::new(
            "ELF program headers",
            "the file has no program headers",
        ));
    }
    let minimum = if header.wide { 56 } else { 32 };
    if header.phentsize < minimum {
        return Err(ReadError::new(
            "ELF program headers",
            format!(
                "program header size {} is below {minimum}",
                header.phentsize
            ),
        ));
    }
    let extent = checked_extent("ELF program headers", header.phnum, header.phentsize)?;
    bytes.slice(header.phoff, extent)?;
    let mut headers = Vec::with_capacity(header.phnum as usize);
    let e = header.endian;
    for index in 0..header.phnum {
        let at = header.phoff + index * header.phentsize;
        let ph = if header.wide {
            ProgramHeader {
                kind: bytes.u32(at, e)?,
                offset: bytes.u64(at + 8, e)?,
                vaddr: bytes.u64(at + 16, e)?,
                filesz: bytes.u64(at + 32, e)?,
            }
        } else {
            ProgramHeader {
                kind: bytes.u32(at, e)?,
                offset: u64::from(bytes.u32(at + 4, e)?),
                vaddr: u64::from(bytes.u32(at + 8, e)?),
                filesz: u64::from(bytes.u32(at + 16, e)?),
            }
        };
        headers.push(ph);
    }
    Ok(headers)
}

fn vaddr_slice<'a>(
    bytes: &Bytes<'a>,
    loads: &[ProgramHeader],
    vaddr: u64,
    size: u64,
    what: &'static str,
) -> Result<Bytes<'a>, ReadError> {
    for seg in loads {
        let Some(seg_end) = seg.vaddr.checked_add(seg.filesz) else {
            continue;
        };
        if vaddr >= seg.vaddr && (vaddr < seg_end || (size == 0 && vaddr == seg_end)) {
            let rel = vaddr - seg.vaddr;
            let end_rel = rel.checked_add(size).ok_or_else(|| {
                ReadError::new(what, format!("virtual range at {vaddr:#x} overflows"))
            })?;
            if end_rel > seg.filesz {
                return Err(ReadError::new(
                    what,
                    format!(
                        "{size} byte(s) at vaddr {vaddr:#x} extend past PT_LOAD filesz {}",
                        seg.filesz
                    ),
                ));
            }
            let file_off = seg.offset.checked_add(rel).ok_or_else(|| {
                ReadError::new(what, format!("file offset for vaddr {vaddr:#x} overflows"))
            })?;
            return Ok(Bytes::new(bytes.slice(file_off, size)?, what));
        }
    }
    Err(ReadError::new(
        what,
        format!("vaddr {vaddr:#x} lies in no PT_LOAD segment"),
    ))
}

fn vaddr_tail<'a>(
    bytes: &Bytes<'a>,
    loads: &[ProgramHeader],
    vaddr: u64,
    what: &'static str,
) -> Result<Bytes<'a>, ReadError> {
    for seg in loads {
        let Some(seg_end) = seg.vaddr.checked_add(seg.filesz) else {
            continue;
        };
        if vaddr >= seg.vaddr && vaddr < seg_end {
            let rel = vaddr - seg.vaddr;
            let avail = seg.filesz - rel;
            let file_off = seg.offset.checked_add(rel).ok_or_else(|| {
                ReadError::new(what, format!("file offset for vaddr {vaddr:#x} overflows"))
            })?;
            return Ok(Bytes::new(bytes.slice(file_off, avail)?, what));
        }
    }
    Err(ReadError::new(
        what,
        format!("vaddr {vaddr:#x} lies in no PT_LOAD segment"),
    ))
}

fn sysv_hash_sym_count(
    bytes: &Bytes<'_>,
    loads: &[ProgramHeader],
    header: &Header,
    hash_vaddr: u64,
) -> Result<u64, ReadError> {
    let raw = vaddr_tail(bytes, loads, hash_vaddr, "ELF DT_HASH")?;
    let e = header.endian;
    let nbucket = u64::from(raw.u32(0, e)?);
    let nchain = u64::from(raw.u32(4, e)?);
    let entries = nbucket
        .checked_add(nchain)
        .ok_or_else(|| ReadError::new("ELF DT_HASH", "nbucket + nchain overflows"))?;
    let table_bytes = checked_extent("ELF DT_HASH", entries, 4)?
        .checked_add(8)
        .ok_or_else(|| ReadError::new("ELF DT_HASH", "hash table size overflows"))?;
    raw.slice(0, table_bytes)?;
    Ok(nchain)
}

fn gnu_hash_sym_count(
    bytes: &Bytes<'_>,
    loads: &[ProgramHeader],
    header: &Header,
    gnu_hash_vaddr: u64,
) -> Result<u64, ReadError> {
    let raw = vaddr_tail(bytes, loads, gnu_hash_vaddr, "ELF DT_GNU_HASH")?;
    let e = header.endian;
    let nbuckets = u64::from(raw.u32(0, e)?);
    let symoffset = u64::from(raw.u32(4, e)?);
    let bloom_size = u64::from(raw.u32(8, e)?);
    let _bloom_shift = raw.u32(12, e)?;
    let word_size = if header.wide { 8 } else { 4 };
    let bloom_bytes = checked_extent("ELF DT_GNU_HASH", bloom_size, word_size)?;
    let buckets_off = 16u64
        .checked_add(bloom_bytes)
        .ok_or_else(|| ReadError::new("ELF DT_GNU_HASH", "bloom filter size overflows"))?;
    let buckets_bytes = checked_extent("ELF DT_GNU_HASH", nbuckets, 4)?;
    let chains_off = buckets_off
        .checked_add(buckets_bytes)
        .ok_or_else(|| ReadError::new("ELF DT_GNU_HASH", "bucket array size overflows"))?;
    raw.slice(buckets_off, buckets_bytes)?;
    let mut max_sym = 0u64;
    for index in 0..nbuckets {
        let bucket = u64::from(raw.u32(buckets_off + index * 4, e)?);
        if bucket > max_sym {
            max_sym = bucket;
        }
    }
    if max_sym == 0 {
        return Ok(symoffset);
    }
    if max_sym < symoffset {
        return Err(ReadError::new(
            "ELF DT_GNU_HASH",
            format!("bucket symbol index {max_sym} is below symoffset {symoffset}"),
        ));
    }
    let mut sym_idx = max_sym;
    loop {
        let chain_idx = sym_idx - symoffset;
        let entry_off = chains_off
            .checked_add(checked_extent("ELF DT_GNU_HASH", chain_idx, 4)?)
            .ok_or_else(|| ReadError::new("ELF DT_GNU_HASH", "chain offset overflows"))?;
        let chain_val = raw.u32(entry_off, e)?;
        if chain_val & 1 != 0 {
            return sym_idx
                .checked_add(1)
                .ok_or_else(|| ReadError::new("ELF DT_GNU_HASH", "symbol count overflows"));
        }
        sym_idx = sym_idx
            .checked_add(1)
            .ok_or_else(|| ReadError::new("ELF DT_GNU_HASH", "symbol index overflows"))?;
    }
}

fn decode_symbols(
    raw: &Bytes<'_>,
    strings: &Bytes<'_>,
    header: &Header,
    step: u64,
    count: u64,
) -> Result<Vec<RawSymbol>, ReadError> {
    let mut out = Vec::with_capacity(count as usize);
    let e = header.endian;
    for index in 0..count {
        let at = index * step;
        let (name, info, other, shndx) = if header.wide {
            (
                raw.u32(at, e)?,
                raw.u8(at + 4)?,
                raw.u8(at + 5)?,
                raw.u16(at + 6, e)?,
            )
        } else {
            (
                raw.u32(at, e)?,
                raw.u8(at + 12)?,
                raw.u8(at + 13)?,
                raw.u16(at + 14, e)?,
            )
        };
        out.push(RawSymbol {
            name: strings.c_string(u64::from(name))?.to_owned(),
            info,
            other,
            shndx,
        });
    }
    Ok(out)
}

fn sections(bytes: &Bytes<'_>, header: &Header) -> Result<Vec<Section>, ReadError> {
    if header.shnum == 0 || header.shoff == 0 {
        return Err(ReadError::new(
            "ELF section headers",
            "the file has no section headers; reading exports through the dynamic segment alone is not done",
        ));
    }
    let minimum = if header.wide { 64 } else { 40 };
    if header.shentsize < minimum {
        return Err(ReadError::new(
            "ELF section headers",
            format!(
                "section header size {} is below {minimum}",
                header.shentsize
            ),
        ));
    }
    checked_extent("ELF section headers", header.shnum, header.shentsize)?;
    let mut sections = Vec::with_capacity(header.shnum as usize);
    for index in 0..header.shnum {
        let at = header.shoff + index * header.shentsize;
        let e = header.endian;
        let section = if header.wide {
            Section {
                kind: bytes.u32(at + 4, e)?,
                offset: bytes.u64(at + 24, e)?,
                size: bytes.u64(at + 32, e)?,
                link: bytes.u32(at + 40, e)?,
                entsize: bytes.u64(at + 56, e)?,
            }
        } else {
            Section {
                kind: bytes.u32(at + 4, e)?,
                offset: u64::from(bytes.u32(at + 16, e)?),
                size: u64::from(bytes.u32(at + 20, e)?),
                link: bytes.u32(at + 24, e)?,
                entsize: u64::from(bytes.u32(at + 36, e)?),
            }
        };
        sections.push(section);
    }
    Ok(sections)
}

/// One raw symbol.
struct RawSymbol {
    name: String,
    info: u8,
    other: u8,
    shndx: u16,
}

fn symbols(
    bytes: &Bytes<'_>,
    header: &Header,
    sections: &[Section],
    table: &Section,
) -> Result<Vec<RawSymbol>, ReadError> {
    let entsize = if header.wide { 24 } else { 16 };
    if table.entsize != 0 && table.entsize < entsize {
        return Err(ReadError::new(
            "ELF symbol table",
            format!("entry size {} is below {entsize}", table.entsize),
        ));
    }
    let step = if table.entsize == 0 {
        entsize
    } else {
        table.entsize
    };
    let strings = sections.get(table.link as usize).ok_or_else(|| {
        ReadError::new("ELF symbol table", "its string table link names no section")
    })?;
    let strings = Bytes::new(
        bytes.slice(strings.offset, strings.size)?,
        "ELF string table",
    );
    let raw = Bytes::new(bytes.slice(table.offset, table.size)?, "ELF symbol table");
    let count = table.size / step;
    decode_symbols(&raw, &strings, header, step, count)
}

fn classify(symbol: &RawSymbol, shared: bool) -> Option<Definition> {
    let bind = symbol.info >> 4;
    let kind = symbol.info & 0xf;
    if symbol.name.is_empty() || kind == STT_SECTION || kind == STT_FILE {
        return None;
    }
    let visibility = symbol.other & 0x3;
    if symbol.shndx == SHN_UNDEF {
        return match bind {
            STB_GLOBAL | STB_WEAK | STB_GNU_UNIQUE => Some(Definition::Undefined),
            _ => None,
        };
    }
    let binding = match bind {
        STB_GLOBAL | STB_GNU_UNIQUE => Binding::Global,
        STB_WEAK => Binding::Weak,
        STB_LOCAL => return Some(Definition::Local),
        _ => return Some(Definition::Local),
    };
    // A hidden or internal symbol of a shared object is not exported; in a
    // relocatable object it still links statically, so it stays defined.
    if shared && (visibility == STV_HIDDEN || visibility == STV_INTERNAL) {
        return Some(Definition::Local);
    }
    Some(Definition::Defined {
        binding,
        ifunc: kind == STT_GNU_IFUNC,
    })
}

/// The file kind, the machine and whether it is 64-bit.
///
/// # Errors
///
/// A malformed header.
pub fn identify(data: &[u8]) -> Result<(ElfKind, u16, bool), ReadError> {
    let bytes = Bytes::new(data, "ELF file");
    let header = header(&bytes)?;
    let kind = match header.kind {
        ET_REL => ElfKind::Relocatable,
        ET_DYN => ElfKind::Shared,
        other => {
            return Err(ReadError::new(
                "ELF header",
                format!("file type {other} is neither a relocatable object nor a shared object"),
            ));
        }
    };
    Ok((kind, header.machine, header.wide))
}

/// The symbols of a relocatable object (`.symtab`), with `origin` recorded on
/// every record.
///
/// # Errors
///
/// A malformed file, or one that is not `ET_REL`.
pub fn object_symbols(data: &[u8], origin: &str) -> Result<SymbolTable, ReadError> {
    let bytes = Bytes::new(data, "ELF object");
    let header = header(&bytes)?;
    if header.kind != ET_REL {
        return Err(ReadError::new(
            "ELF object",
            format!("{origin} is not a relocatable object"),
        ));
    }
    let sections = sections(&bytes, &header)?;
    let mut table = SymbolTable::default();
    // An object with no `.symtab` defines nothing a link can use: stripped.
    for section in sections.iter().filter(|s| s.kind == SHT_SYMTAB) {
        for symbol in symbols(&bytes, &header, &sections, section)? {
            if let Some(definition) = classify(&symbol, false) {
                table.records.push(SymbolRecord {
                    name: symbol.name,
                    definition,
                    version: None,
                    origin: origin.to_owned(),
                    indexed: None,
                    import: None,
                });
            }
        }
    }
    Ok(table)
}

/// What a shared object exports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharedObject {
    pub soname: Option<String>,
    pub table: SymbolTable,
}

/// The dynamic symbols of a shared object (`.dynsym`), each with its version
/// when `.gnu.version` gives one, and the `DT_SONAME`.
///
/// # Errors
///
/// A malformed file, one that is not `ET_DYN`, or one with no `.dynsym`.
pub fn shared_object(data: &[u8], origin: &str) -> Result<SharedObject, ReadError> {
    let bytes = Bytes::new(data, "ELF shared object");
    let header = header(&bytes)?;
    if header.kind != ET_DYN {
        return Err(ReadError::new(
            "ELF shared object",
            format!("{origin} is not a shared object"),
        ));
    }
    if header.shnum == 0 || header.shoff == 0 {
        return shared_object_from_dynamic(&bytes, &header, origin);
    }
    let sections = sections(&bytes, &header)?;
    let dynsym = sections
        .iter()
        .find(|s| s.kind == SHT_DYNSYM)
        .ok_or_else(|| {
            ReadError::new(
                "ELF shared object",
                format!("{origin} has no `.dynsym`, so it exports nothing"),
            )
        })?;
    let raw = symbols(&bytes, &header, &sections, dynsym)?;
    let versions = version_names(&bytes, &header, &sections)?;
    let versym = sections.iter().find(|s| s.kind == SHT_GNU_VERSYM);
    let e = header.endian;
    let mut table = SymbolTable::default();
    for (index, symbol) in raw.into_iter().enumerate() {
        let Some(definition) = classify(&symbol, true) else {
            continue;
        };
        let version = match (versym, &definition) {
            (Some(versym), Definition::Defined { .. }) => {
                let value =
                    Bytes::new(bytes.slice(versym.offset, versym.size)?, "ELF .gnu.version")
                        .u16(index as u64 * 2, e)?;
                let hidden = value & VERSYM_HIDDEN != 0;
                let number = value & !VERSYM_HIDDEN;
                if number <= 1 {
                    // 0 is local, 1 is the unversioned global scope.
                    if number == 0 {
                        continue;
                    }
                    None
                } else {
                    let name = versions.iter().find(|(n, _)| *n == number).map(|(_, name)| name.clone()).ok_or_else(|| {
                        ReadError::new(
                            "ELF .gnu.version",
                            format!("`{}` names version index {number}, which `.gnu.version_d` does not define", symbol.name),
                        )
                    })?;
                    Some(SymbolVersion {
                        name,
                        default: !hidden,
                    })
                }
            }
            _ => None,
        };
        table.records.push(SymbolRecord {
            name: symbol.name,
            definition,
            version,
            origin: origin.to_owned(),
            indexed: None,
            import: None,
        });
    }
    Ok(SharedObject {
        soname: soname(&bytes, &header, &sections)?,
        table,
    })
}

/// `(index, name)` of every version `.gnu.version_d` defines.
fn version_names(
    bytes: &Bytes<'_>,
    header: &Header,
    sections: &[Section],
) -> Result<Vec<(u16, String)>, ReadError> {
    let Some(verdef) = sections.iter().find(|s| s.kind == SHT_GNU_VERDEF) else {
        return Ok(Vec::new());
    };
    let strings = sections.get(verdef.link as usize).ok_or_else(|| {
        ReadError::new(
            "ELF .gnu.version_d",
            "its string table link names no section",
        )
    })?;
    let strings = Bytes::new(
        bytes.slice(strings.offset, strings.size)?,
        "ELF string table",
    );
    let raw = Bytes::new(
        bytes.slice(verdef.offset, verdef.size)?,
        "ELF .gnu.version_d",
    );
    let e = header.endian;
    let mut out = Vec::new();
    let mut at = 0u64;
    // At most one entry per 20 bytes: a bound on a malformed `vd_next` chain.
    for _ in 0..=(verdef.size / 20) {
        let index = raw.u16(at + 4, e)?;
        let aux = u64::from(raw.u32(at + 12, e)?);
        let next = u64::from(raw.u32(at + 16, e)?);
        let name = raw.u32(at + aux, e)?;
        out.push((index, strings.c_string(u64::from(name))?.to_owned()));
        if next == 0 {
            return Ok(out);
        }
        at += next;
    }
    Err(ReadError::new(
        "ELF .gnu.version_d",
        "the version definition chain does not terminate",
    ))
}

fn shared_object_from_dynamic(
    bytes: &Bytes<'_>,
    header: &Header,
    origin: &str,
) -> Result<SharedObject, ReadError> {
    let phs = program_headers(bytes, header)?;
    let loads: Vec<ProgramHeader> = phs
        .iter()
        .copied()
        .filter(|ph| ph.kind == PT_LOAD)
        .collect();
    if loads.is_empty() {
        return Err(ReadError::new(
            "ELF PT_DYNAMIC",
            format!("{origin} has no PT_LOAD program headers to map dynamic tables"),
        ));
    }
    let dyn_ph = phs
        .iter()
        .find(|ph| ph.kind == PT_DYNAMIC)
        .ok_or_else(|| {
            ReadError::new(
                "ELF PT_DYNAMIC",
                format!("{origin} has no section headers and no PT_DYNAMIC program header"),
            )
        })?;
    let dyn_raw = Bytes::new(
        bytes.slice(dyn_ph.offset, dyn_ph.filesz)?,
        "ELF PT_DYNAMIC",
    );
    let e = header.endian;
    let dyn_step = if header.wide { 16 } else { 8 };
    let mut dt_symtab: Option<u64> = None;
    let mut dt_strtab: Option<u64> = None;
    let mut dt_strsz: Option<u64> = None;
    let mut dt_syment: Option<u64> = None;
    let mut dt_hash: Option<u64> = None;
    let mut dt_gnu_hash: Option<u64> = None;
    let mut dt_soname: Option<u64> = None;
    let mut dt_versym: Option<u64> = None;
    let mut dt_verdef: Option<u64> = None;
    let mut dt_verdefnum: Option<u64> = None;
    let mut at = 0u64;
    while at + dyn_step <= dyn_ph.filesz {
        let (tag, value) = if header.wide {
            (dyn_raw.u64(at, e)?, dyn_raw.u64(at + 8, e)?)
        } else {
            (
                u64::from(dyn_raw.u32(at, e)?),
                u64::from(dyn_raw.u32(at + 4, e)?),
            )
        };
        if tag == DT_NULL {
            break;
        }
        match tag {
            DT_SYMTAB => dt_symtab = Some(value),
            DT_STRTAB => dt_strtab = Some(value),
            DT_STRSZ => dt_strsz = Some(value),
            DT_SYMENT => dt_syment = Some(value),
            DT_HASH => dt_hash = Some(value),
            DT_GNU_HASH => dt_gnu_hash = Some(value),
            DT_SONAME => dt_soname = Some(value),
            DT_VERSYM => dt_versym = Some(value),
            DT_VERDEF => dt_verdef = Some(value),
            DT_VERDEFNUM => dt_verdefnum = Some(value),
            _ => {}
        }
        at += dyn_step;
    }
    let symtab_vaddr = dt_symtab.ok_or_else(|| {
        ReadError::new(
            "ELF PT_DYNAMIC",
            format!("{origin} has no DT_SYMTAB entry in PT_DYNAMIC"),
        )
    })?;
    let strtab_vaddr = dt_strtab.ok_or_else(|| {
        ReadError::new(
            "ELF PT_DYNAMIC",
            format!("{origin} has no DT_STRTAB entry in PT_DYNAMIC"),
        )
    })?;
    let strsz = dt_strsz.ok_or_else(|| {
        ReadError::new(
            "ELF PT_DYNAMIC",
            format!("{origin} has no DT_STRSZ entry in PT_DYNAMIC"),
        )
    })?;
    let entsize = if header.wide { 24 } else { 16 };
    let step = match dt_syment {
        Some(v) if v < entsize => {
            return Err(ReadError::new(
                "ELF DT_SYMENT",
                format!("entry size {v} is below {entsize}"),
            ));
        }
        Some(v) => v,
        None => entsize,
    };
    let sym_count = if let Some(hash_vaddr) = dt_hash {
        sysv_hash_sym_count(bytes, &loads, header, hash_vaddr)?
    } else if let Some(gnu_hash_vaddr) = dt_gnu_hash {
        gnu_hash_sym_count(bytes, &loads, header, gnu_hash_vaddr)?
    } else {
        return Err(ReadError::new(
            "ELF PT_DYNAMIC",
            format!(
                "{origin} has neither DT_HASH nor DT_GNU_HASH, so DT_SYMTAB length is unknown"
            ),
        ));
    };
    let strings = vaddr_slice(bytes, &loads, strtab_vaddr, strsz, "ELF DT_STRTAB")?;
    let symtab_bytes = checked_extent("ELF DT_SYMTAB", sym_count, step)?;
    let symtab_raw = vaddr_slice(bytes, &loads, symtab_vaddr, symtab_bytes, "ELF DT_SYMTAB")?;
    let raw = decode_symbols(&symtab_raw, &strings, header, step, sym_count)?;
    let versions = if let Some(verdef_vaddr) = dt_verdef {
        let count = dt_verdefnum.ok_or_else(|| {
            ReadError::new(
                "ELF DT_VERDEF",
                "DT_VERDEF is present without DT_VERDEFNUM",
            )
        })?;
        let verdef_raw = vaddr_tail(bytes, &loads, verdef_vaddr, "ELF DT_VERDEF")?;
        let mut out = Vec::with_capacity(count as usize);
        let mut vat = 0u64;
        for i in 0..count {
            let index = verdef_raw.u16(vat + 4, e)?;
            let aux = u64::from(verdef_raw.u32(vat + 12, e)?);
            let next = u64::from(verdef_raw.u32(vat + 16, e)?);
            let name_off = verdef_raw.u32(vat + aux, e)?;
            out.push((index, strings.c_string(u64::from(name_off))?.to_owned()));
            if next == 0 {
                if i + 1 != count {
                    return Err(ReadError::new(
                        "ELF DT_VERDEF",
                        "DT_VERDEF chain ended before DT_VERDEFNUM entries",
                    ));
                }
                break;
            }
            vat = vat
                .checked_add(next)
                .ok_or_else(|| ReadError::new("ELF DT_VERDEF", "vd_next overflows"))?;
        }
        out
    } else {
        Vec::new()
    };
    let versym = if let Some(versym_vaddr) = dt_versym {
        let vs_bytes = checked_extent("ELF DT_VERSYM", sym_count, 2)?;
        Some(vaddr_slice(
            bytes,
            &loads,
            versym_vaddr,
            vs_bytes,
            "ELF DT_VERSYM",
        )?)
    } else {
        None
    };
    let mut table = SymbolTable::default();
    for (index, symbol) in raw.into_iter().enumerate() {
        let Some(definition) = classify(&symbol, true) else {
            continue;
        };
        let version = match (&versym, &definition) {
            (Some(versym), Definition::Defined { .. }) => {
                let value = versym.u16(index as u64 * 2, e)?;
                let hidden = value & VERSYM_HIDDEN != 0;
                let number = value & !VERSYM_HIDDEN;
                if number <= 1 {
                    if number == 0 {
                        continue;
                    }
                    None
                } else {
                    let name = versions
                        .iter()
                        .find(|(n, _)| *n == number)
                        .map(|(_, name)| name.clone())
                        .ok_or_else(|| {
                            ReadError::new(
                                "ELF DT_VERSYM",
                                format!(
                                    "`{}` names version index {number}, which DT_VERDEF does not define",
                                    symbol.name
                                ),
                            )
                        })?;
                    Some(SymbolVersion {
                        name,
                        default: !hidden,
                    })
                }
            }
            _ => None,
        };
        table.records.push(SymbolRecord {
            name: symbol.name,
            definition,
            version,
            origin: origin.to_owned(),
            indexed: None,
            import: None,
        });
    }
    let soname = match dt_soname {
        Some(offset) => Some(strings.c_string(offset)?.to_owned()),
        None => None,
    };
    Ok(SharedObject { soname, table })
}

fn soname(
    bytes: &Bytes<'_>,
    header: &Header,
    sections: &[Section],
) -> Result<Option<String>, ReadError> {
    let Some(dynamic) = sections.iter().find(|s| s.kind == SHT_DYNAMIC) else {
        return Ok(None);
    };
    let strings = sections
        .get(dynamic.link as usize)
        .ok_or_else(|| ReadError::new("ELF .dynamic", "its string table link names no section"))?;
    let strings = Bytes::new(
        bytes.slice(strings.offset, strings.size)?,
        "ELF string table",
    );
    let raw = Bytes::new(bytes.slice(dynamic.offset, dynamic.size)?, "ELF .dynamic");
    let e = header.endian;
    let step = if header.wide { 16 } else { 8 };
    let mut at = 0u64;
    while at + step <= dynamic.size {
        let (tag, value) = if header.wide {
            (raw.u64(at, e)?, raw.u64(at + 8, e)?)
        } else {
            (u64::from(raw.u32(at, e)?), u64::from(raw.u32(at + 4, e)?))
        };
        if tag == DT_NULL {
            break;
        }
        if tag == DT_SONAME {
            return Ok(Some(strings.c_string(value)?.to_owned()));
        }
        at += step;
    }
    Ok(None)
}

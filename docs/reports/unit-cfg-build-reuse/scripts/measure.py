#!/usr/bin/env python3
"""Measurement only: log every CFG build's inputs (digests) and time in a side tree (never the card tree).
   measure.py SIDE_TREE  -- env UCBR_LOG=FILE turns it on. Columns: pass, function, caller, tokens, env, flags, own, slot, premise, depth, ok, seconds."""
import sys
from pathlib import Path
src = Path(sys.argv[1]) / "crates/qcore-c-gateway/src"
def sub(file, old, new, count=1):
    p = src / file; t = p.read_text(); assert old in t, (file, old); p.write_text(t.replace(old, new, count))
(src / "ucbr_log.rs").write_text('''//! measurement only
use std::{cell::{Cell, RefCell}, io::Write, time::Instant};
use std::hash::Hasher;
thread_local! { static ROWS: RefCell<String> = const { RefCell::new(String::new()) }; static DEPTH: Cell<usize> = const { Cell::new(0) }; }
pub fn on() -> bool { static F: std::sync::OnceLock<bool> = std::sync::OnceLock::new(); *F.get_or_init(|| std::env::var_os("UCBR_LOG").is_some()) }
struct H(std::collections::hash_map::DefaultHasher);
impl Write for H { fn write(&mut self, b: &[u8]) -> std::io::Result<usize> { self.0.write(b); Ok(b.len()) } fn flush(&mut self) -> std::io::Result<()> { Ok(()) } }
pub fn digest<T: serde::Serialize + ?Sized>(v: &T) -> String { let mut w = std::io::BufWriter::new(H(std::collections::hash_map::DefaultHasher::new())); serde_json::to_writer(&mut w, v).unwrap(); let h = w.into_inner().ok().unwrap(); format!("{:016x}", h.0.finish()) }
pub fn build<T, E>(function: &str, caller: &std::panic::Location, key: impl FnOnce() -> String, work: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
  if !on() { return work(); }
  let key = key(); let depth = DEPTH.get(); DEPTH.set(depth + 1);
  let start = Instant::now(); let result = work(); let took = start.elapsed().as_secs_f64(); DEPTH.set(depth);
  ROWS.with(|r| r.borrow_mut().push_str(&format!("B\\t{function}\\t{}:{}\\t{key}\\t{depth}\\t{}\\t{took:.4}\\n", caller.file().rsplit('/').next().unwrap(), caller.line(), result.is_ok())));
  result }
pub struct Pass(String, Instant);
pub fn pass(entry: &str) -> Pass { Pass(entry.to_owned(), Instant::now()) }
impl Drop for Pass { fn drop(&mut self) { if !on() { return; }
  let rows = ROWS.with(|r| std::mem::take(&mut *r.borrow_mut()));
  if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(std::env::var_os("UCBR_LOG").unwrap()) { let _ = f.write_all(format!("{rows}P\\t{}\\t{:.1}\\n", self.0, self.1.elapsed().as_secs_f64()).as_bytes()); } } }
''')
sub("lib.rs", "mod address_arrow_place;", "pub mod ucbr_log;\nmod address_arrow_place;")
for name in ["pub(crate) fn build_function_cfg(", "pub(crate) fn build_derived_return_cfg(", "pub(crate) fn build_reallocated_return_cfg(", "pub(crate) fn build_function_cfg_under_own_contract(", "\nfn build_function_cfg_with("]:
    lead = "\n" if name.startswith("\n") else ""
    n = name.strip("\n"); sub("legacy_c.rs", lead + n, lead + "#[track_caller]\n" + n)
p = src / "legacy_c.rs"; t = p.read_text()
i = t.index("\nfn build_function_cfg_with("); a = t.index("{\n", i) + 2; b = t.index("\nfn build_function_cfg_unscoped(", a); e = t.rindex("    result\n}\n", a, b) + len("    result\n")
body = t[a:e]
key = '''    let caller = std::panic::Location::caller();
    crate::ucbr_log::build(function, caller, || format!("{}\\t{}\\t{}{}\\t{}\\t{}\\t{}", crate::ucbr_log::digest(tokens), crate::ucbr_log::digest(contracts), u8::from(admit_derived_returns), u8::from(admit_reallocated_returns), own.map_or("-".to_owned(), |o| crate::ucbr_log::digest(o)), keep_or_deliver::ucbr_slot(), crate::legacy_summary::effective_type::ucbr_active(function)), || {
'''
t = t[:a] + key + body + "    })\n" + t[e:]
k = "    let (dialect, request) = typed_context;\n"; j = t.index(k, t.index("fn analyze_translation_unit_under_holds(")) + len(k)
t = t[:j] + "    let _ucbr = crate::ucbr_log::pass(entry);\n" + t[j:]
p.write_text(t)
q = src / "legacy_keep_or_deliver.rs"; q.write_text(q.read_text() + '\npub(crate) fn ucbr_slot() -> String { VALIDATING.with(|s| s.borrow().as_ref().map_or("-".to_owned(), |(f, p)| format!("{f}/{p}"))) }\n')
q = src / "legacy_effective_type.rs"; q.write_text(q.read_text() + '\npub(crate) fn ucbr_active(function: &str) -> bool { active_for(function) }\n')

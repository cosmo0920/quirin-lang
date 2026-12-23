#!/usr/bin/env python3
"""Measurement only: insert function-level timers into a side tree (never the card tree).
   timers.py SIDE_TREE   -- env AUS_TIMERS=FILE turns them on."""
import sys, re
from pathlib import Path
src = Path(sys.argv[1]) / "crates/qcore-c-gateway/src"
(src / "aus_timer.rs").write_text('''//! measurement only
use std::{cell::RefCell, collections::BTreeMap, io::Write, time::{Duration, Instant}};
type Key = (&'static str, String);
thread_local! { static T: RefCell<BTreeMap<Key, (u64, Duration)>> = const { RefCell::new(BTreeMap::new()) }; }
pub struct Span(Option<(Key, Instant)>);
fn on() -> bool { static F: std::sync::OnceLock<bool> = std::sync::OnceLock::new(); *F.get_or_init(|| std::env::var_os("AUS_TIMERS").is_some()) }
pub fn span(label: &'static str, name: &str) -> Span { Span(on().then(|| ((label, name.to_owned()), Instant::now()))) }
impl Drop for Span { fn drop(&mut self) { if let Some((k, s)) = self.0.take() { let e = s.elapsed(); T.with(|t| { let mut t = t.borrow_mut(); let v = t.entry(k).or_default(); v.0 += 1; v.1 += e; }); } } }
pub fn begin(entry: &str) { static SEEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
  if on() && entry.starts_with("rd_") && SEEN.swap(true, std::sync::atomic::Ordering::SeqCst) && std::env::var_os("AUS_STOP").is_some() {
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(std::env::var_os("AUS_TIMERS").unwrap()) { let _ = f.write_all(b"SECOND_PASS\\t\\t\\t0\\t0\\n"); }
    std::process::exit(0); } }
pub fn dump(title: &str) { if !on() { return; }
  let rows = T.with(|t| std::mem::take(&mut *t.borrow_mut()));
  if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(std::env::var_os("AUS_TIMERS").unwrap()) {
    let mut s = String::new();
    for ((l, n), (c, d)) in rows { s.push_str(&format!("{title}\\t{l}\\t{n}\\t{c}\\t{:.3}\\n", d.as_secs_f64())); }
    let _ = f.write_all(s.as_bytes()); } }
''')
def sub(file, old, new, count=1):
    p = src / file; t = p.read_text()
    assert old in t, (file, old)
    p.write_text(t.replace(old, new, count))
def body(file, sig_re, label, name):
    p = src / file; t = p.read_text()
    m = re.search(sig_re + r"[^;{]*\{\n", t)
    assert m, (file, sig_re)
    p.write_text(t[:m.end()] + f'    let _aus = crate::aus_timer::span("{label}", {name});\n' + t[m.end():])
sub("lib.rs", "mod address_arrow_place;", "pub mod aus_timer;\nmod address_arrow_place;")
body("legacy_c.rs", r"\nfn build_function_cfg_with\(", "build_cfg", "function")
body("legacy_c.rs", r"\nfn analyze_defined_function\(", "row", "function")
body("legacy_transfer.rs", r"\npub\(crate\) fn analyze_cfg_with_entry\(", "analyze_cfg", "&cfg.function.clone()")
body("legacy_checked_spec.rs", r"\npub\(crate\) fn settle\(", "checked_settle", '""')
body("legacy_refuted_contract.rs", r"\npub\(crate\) fn settle\(", "refuted_settle", '""')
body("legacy_summary.rs", r"\npub\(crate\) fn derive_custody_summaries\(", "derive", '""')
body("legacy_summary.rs", r"\nfn infer_validated_summary\(", "infer_validated", "function")
sub("legacy_summary.rs", "            for name in pending {\n", "            for name in pending {\n                let _aus = crate::aus_timer::span(\"component_member\", &name);\n")
p = src / "legacy_c.rs"; t = p.read_text()
i = t.index("fn analyze_translation_unit_under_holds("); k = "    let (dialect, request) = typed_context;\n"; j = t.index(k, i) + len(k)
t = t[:j] + "    crate::aus_timer::begin(entry);\n    let _aus_dump = AusDump(entry.to_owned(), std::time::Instant::now());\n" + t[j:]
assert "AusDump(entry" in t
t += '''
struct AusDump(String, std::time::Instant);
impl Drop for AusDump { fn drop(&mut self) { crate::aus_timer::dump(&format!("{}@{:.1}s", self.0, self.1.elapsed().as_secs_f64())); } }
'''
p.write_text(t)

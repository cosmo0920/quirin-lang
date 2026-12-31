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

//! Card `SCALAR-CALL-RECURSION-TERMINATION-MEASURE`: a checked termination
//! measure for a recursive scalar-calls function no closed run bounds (one of a
//! library module, or one the closed entry run never invokes). Its arguments
//! are unknown, so the bound must hold for every value of its parameters.
//!
//! The rule (Lean `QCore.ScalarCallRecursion`, "The termination measure"):
//!
//! * the function calls itself directly and is in no larger cycle;
//! * one parameter `n` of a fixed-width integer type is the **measure**: every
//!   self-call passes `n - k` at `n`'s own position, `k` a positive constant.
//!   Locals are immutable and never shadow, so the slot read is the argument
//!   the function was entered with; a value rebound to another local is not it;
//! * every self-call is **dominated by guards** on `n`. A guard is a completed
//!   call `g(n)` — `match g(n)`'s `Ok` arm, or a statement whose whole
//!   expression is `g(n)?` — of a one-parameter function `g` whose body ends
//!   by returning `q + c`, `c + q`, `q - c`, `c / q` or `c % q`. The checked
//!   operation raises exactly outside an interval of `q` (or at zero), so
//!   completion proves `n` inside it. The guards must place `n - k` inside the type, so the decrement
//!   neither wraps nor faults, signed or unsigned;
//! * **the depth is capped.** Termination alone bounds no stack: an `i32`
//!   measure may descend 2^31 times. The guards' interval `[low, high]` bounds
//!   the nested frames by `(high - low) / k + 2` ([`measured_frames`]), and
//!   the frames of a function with those of its deepest callees must stay
//!   within [`MAX_DEPTH`], the bound the route puts on an acyclic call chain.
//!
//! The rule bounds nesting, not the number of invocations or the bytes of a
//! frame.
use crate::scalar_calls::{
    MAX_DEPTH, Pattern, TBlock, TEnd, TExpr, TFunction, TKind, TStatement, Type,
};
use crate::scalar_types::Op;
use std::collections::BTreeSet;

/// What a guard function computes from its one parameter `q`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guard {
    /// `q + c` or `c + q`.
    Add(i128),
    /// `q - c`.
    Sub(i128),
    /// `c / q` or `c % q`.
    Divisor,
}

/// The part of `[low, high]` in which `guard` completes, for a type whose
/// values are `[min, max]` (Lean `narrow`, bound by decision vectors). A
/// divisor guard excludes zero, which an interval states only at an end.
#[must_use]
pub fn narrow(guard: Guard, min: i128, max: i128, low: i128, high: i128) -> (i128, i128) {
    match guard {
        Guard::Add(c) => (low.max(min - c), high.min(max - c)),
        Guard::Sub(c) => (low.max(min + c), high.min(max + c)),
        Guard::Divisor => (
            if low == 0 { 1 } else { low },
            if high == 0 { -1 } else { high },
        ),
    }
}

/// The nested frames a self-recursion makes at most when each self-call lowers
/// the measure by at least `step` and is made only with the measure in
/// `[low, high]`; `0` refuses: a step that does not decrease, an empty
/// interval, or a decrement that may leave the type below `min` (Lean
/// `measuredFrames`, bound by decision vectors).
#[must_use]
pub fn measured_frames(step: i128, low: i128, high: i128, min: i128) -> i128 {
    if step < 1 || high < low || low - step < min {
        0
    } else {
        (high - low) / step + 2
    }
}

/// Why a function has no measured depth, and the function at fault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Unmeasured {
    pub function: usize,
    pub reason: String,
}

/// One self-call: its decrement and the interval its guards leave the measure.
struct Site {
    step: i128,
    low: i128,
    high: i128,
}

/// The nested frames of the self-recursive function `id`, over its best
/// measure parameter.
fn own_frames(typed: &[TFunction], id: usize) -> Result<i128, String> {
    let f = &typed[id];
    let mut calls = Vec::new();
    self_calls(&f.body, id, &mut calls);
    let mut unguarded = false;
    let mut best: Option<i128> = None;
    for (slot, ty) in f.parameters.iter().enumerate() {
        let Type::Scalar(scalar) = ty else { continue };
        // `isize`/`usize` have no width of their own.
        if !scalar.is_integer() || scalar.is_target_width() {
            continue;
        }
        let Ok((min, max)) = scalar.range(None) else {
            continue;
        };
        if calls.is_empty() || !calls.iter().all(|args| step(args, slot).is_some()) {
            continue;
        }
        let mut walk = Walk {
            typed,
            id,
            slot,
            min,
            max,
            sites: Vec::new(),
        };
        walk.block(&f.body, (min, max));
        let frames = frames_of(&walk.sites, min);
        if frames == 0 {
            unguarded = true;
        } else {
            best = Some(best.map_or(frames, |b| b.min(frames)));
        }
    }
    best.ok_or_else(|| {
        if unguarded {
            "no guard on its measure dominates every recursive call and keeps the decrement inside the type (`match g(n)`'s `Ok` arm or `g(n)?`, where `g` returns `n + C`, `n - C` or `C / n`)".into()
        } else {
            "it has no measure: no fixed-width integer parameter `n` is passed as `n - K`, `K` a positive constant, at its own position in every recursive call".into()
        }
    })
}

/// The frames over every site: each must be sound alone, then the least step
/// and the hull of the intervals bound them together (Lean `framesOf`).
fn frames_of(sites: &[Site], min: i128) -> i128 {
    if sites
        .iter()
        .any(|s| measured_frames(s.step, s.low, s.high, min) == 0)
    {
        return 0;
    }
    let step = sites.iter().map(|s| s.step).min();
    let low = sites.iter().map(|s| s.low).min();
    let high = sites.iter().map(|s| s.high).max();
    match (step, low, high) {
        (Some(step), Some(low), Some(high)) => measured_frames(step, low, high, min),
        _ => 0,
    }
}

/// The constant a self-call lowers parameter `slot` by, when its argument at
/// that position is `slot - constant` with a positive constant.
fn step(args: &[TExpr], slot: usize) -> Option<i128> {
    let TKind::Binary(Op::Sub, n, k) = &args.get(slot)?.kind else {
        return None;
    };
    (n.kind == TKind::Local(slot))
        .then_some(k.constant)
        .flatten()
        .filter(|k| *k >= 1)
}

fn block_exprs<'a>(b: &'a TBlock, visit: &mut impl FnMut(&'a TExpr)) {
    for s in &b.statements {
        match s {
            TStatement::Match(m) => {
                visit(&m.call);
                for arm in &m.arms {
                    block_exprs(&arm.body, visit);
                }
            }
            TStatement::MatchError(m) => {
                for arm in m.arms() {
                    block_exprs(arm, visit);
                }
            }
            _ => {
                if let Some(e) = statement_expr(s) {
                    visit(e);
                }
            }
        }
    }
    match &b.end {
        TEnd::Return(e) => e.iter().for_each(visit),
        TEnd::Raise(_) | TEnd::Continue => {}
        TEnd::Match(m) => {
            visit(&m.call);
            for arm in &m.arms {
                block_exprs(&arm.body, visit);
            }
        }
        TEnd::MatchError(m) => {
            for arm in m.arms() {
                block_exprs(arm, visit);
            }
        }
    }
}
fn statement_expr(s: &TStatement) -> Option<&TExpr> {
    match s {
        TStatement::Let(_, e)
        | TStatement::Evaluate(e)
        | TStatement::Print(e)
        | TStatement::Line(_, e)
        | TStatement::Write(_, _, e) => Some(e),
        TStatement::Flush | TStatement::Match(_) | TStatement::MatchError(_) => None,
    }
}
/// The arguments of every call of `id` in `e`, nested ones included.
fn expr_calls<'a>(e: &'a TExpr, id: usize, out: &mut Vec<&'a [TExpr]>) {
    match &e.kind {
        TKind::Literal(_) | TKind::Local(_) => {}
        TKind::Neg(x) | TKind::Convert(x) | TKind::Try(x) | TKind::Field(x, _) => {
            expr_calls(x, id, out);
        }
        TKind::Binary(_, a, b) | TKind::Compare(_, a, b) => {
            expr_calls(a, id, out);
            expr_calls(b, id, out);
        }
        TKind::Construct(args) => args.iter().for_each(|a| expr_calls(a, id, out)),
        TKind::Call(callee, args) => {
            args.iter().for_each(|a| expr_calls(a, id, out));
            if *callee == id {
                out.push(args);
            }
        }
    }
}
fn self_calls<'a>(b: &'a TBlock, id: usize, out: &mut Vec<&'a [TExpr]>) {
    block_exprs(b, &mut |e| expr_calls(e, id, out));
}

/// The self-calls of a body with the interval of the measure at each: the
/// parameter's type, narrowed by every guard that completed before the call
/// on its path (Lean `sites`).
struct Walk<'a> {
    typed: &'a [TFunction],
    id: usize,
    slot: usize,
    min: i128,
    max: i128,
    sites: Vec<Site>,
}
impl Walk<'_> {
    fn expr(&mut self, e: &TExpr, (low, high): (i128, i128)) {
        let mut calls = Vec::new();
        expr_calls(e, self.id, &mut calls);
        for args in calls {
            self.sites.push(Site {
                // No decrement is a step of 0, which `measured_frames` refuses.
                step: step(args, self.slot).unwrap_or(0),
                low,
                high,
            });
        }
    }
    /// The interval once the guard call `e` completed; unchanged for any
    /// other expression.
    fn completed(&self, e: &TExpr, (low, high): (i128, i128)) -> (i128, i128) {
        let TKind::Call(callee, args) = &e.kind else {
            return (low, high);
        };
        match (args.as_slice(), guard_of(&self.typed[*callee])) {
            ([arg], Some(guard)) if arg.kind == TKind::Local(self.slot) => {
                narrow(guard, self.min, self.max, low, high)
            }
            _ => (low, high),
        }
    }
    fn block(&mut self, b: &TBlock, mut interval: (i128, i128)) {
        for s in &b.statements {
            if let TStatement::Match(m) = s {
                self.expr(&m.call, interval);
                for arm in &m.arms {
                    let inside = match arm.pattern {
                        Pattern::Ok(_) => self.completed(&m.call, interval),
                        Pattern::Err(_) => interval,
                    };
                    self.block(&arm.body, inside);
                }
                continue;
            }
            if let TStatement::MatchError(m) = s {
                for arm in m.arms() {
                    self.block(arm, interval);
                }
                continue;
            }
            let Some(e) = statement_expr(s) else { continue };
            self.expr(e, interval);
            // Only a whole-expression `g(n)?`: the next statement runs only
            // when it completed.
            if let TKind::Try(call) = &e.kind {
                interval = self.completed(call, interval);
            }
        }
        match &b.end {
            TEnd::Return(Some(e)) => self.expr(e, interval),
            TEnd::Return(None) | TEnd::Raise(_) | TEnd::Continue => {}
            TEnd::Match(m) => {
                self.expr(&m.call, interval);
                for arm in &m.arms {
                    let inside = match arm.pattern {
                        Pattern::Ok(_) => self.completed(&m.call, interval),
                        // The guard raised: it proves nothing used here.
                        Pattern::Err(_) => interval,
                    };
                    self.block(&arm.body, inside);
                }
            }
            TEnd::MatchError(m) => {
                for arm in m.arms() {
                    self.block(arm, interval);
                }
            }
        }
    }
}

/// The guard a one-parameter function is: its result is one checked operation
/// of that parameter and a constant, so it completes only when the operation
/// does. Statements before the `return` cannot change the parameter.
fn guard_of(f: &TFunction) -> Option<Guard> {
    let TEnd::Return(Some(e)) = &f.body.end else {
        return None;
    };
    let TKind::Binary(op, a, b) = &e.kind else {
        return None;
    };
    let is_parameter = |e: &TExpr| e.kind == TKind::Local(0);
    match op {
        Op::Add if is_parameter(a) => b.constant.map(Guard::Add),
        Op::Add if is_parameter(b) => a.constant.map(Guard::Add),
        Op::Sub if is_parameter(a) => b.constant.map(Guard::Sub),
        Op::Div | Op::Rem if is_parameter(b) => a.constant.map(|_| Guard::Divisor),
        _ => None,
    }
}

/// The static frame depth of functions over the call graph, a self-recursive
/// function weighing its measured frames (Lean `stack_within_weight`).
pub(crate) struct Depths<'a> {
    typed: &'a [TFunction],
    graph: &'a [BTreeSet<usize>],
    recursive: &'a BTreeSet<usize>,
    mutual: &'a BTreeSet<usize>,
    done: Vec<Option<usize>>,
}
impl<'a> Depths<'a> {
    pub fn new(
        typed: &'a [TFunction],
        graph: &'a [BTreeSet<usize>],
        recursive: &'a BTreeSet<usize>,
        mutual: &'a BTreeSet<usize>,
    ) -> Self {
        Self {
            typed,
            graph,
            recursive,
            mutual,
            done: vec![None; graph.len()],
        }
    }
    /// The frames `id` and everything below it nest at most, entered with any
    /// arguments, or why no bound within [`MAX_DEPTH`] is proved.
    pub fn of(&mut self, id: usize) -> Result<usize, Unmeasured> {
        if let Some(depth) = self.done[id] {
            return Ok(depth);
        }
        let refuse = |reason: String| Unmeasured {
            function: id,
            reason,
        };
        // Refused before any callee is read, so the walk below is acyclic.
        if self.mutual.contains(&id) {
            return Err(refuse(
                "it is in a cycle of several functions, and a measure covers a direct self-call only (mutual recursion has none)".into(),
            ));
        }
        let own = if self.recursive.contains(&id) {
            own_frames(self.typed, id).map_err(refuse)?
        } else {
            1
        };
        let too_deep = |frames: i128| {
            refuse(format!(
                "its proved bound is {frames} nested frames with its callees', above the route's {MAX_DEPTH}; termination does not bound stack use, so guard the measure from above (`g(n)?`, where `g` returns `n + C` and raises over the cap)"
            ))
        };
        let own = usize::try_from(own)
            .ok()
            .filter(|own| *own <= MAX_DEPTH)
            .ok_or_else(|| too_deep(own))?;
        let mut below = 0;
        for callee in self.graph[id].iter().filter(|callee| **callee != id) {
            below = below.max(self.of(*callee)?);
        }
        let depth = own + below;
        if depth > MAX_DEPTH {
            return Err(too_deep(depth as i128));
        }
        self.done[id] = Some(depth);
        Ok(depth)
    }
}

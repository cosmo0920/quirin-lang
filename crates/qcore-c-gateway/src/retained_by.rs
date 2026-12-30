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

//! Card **CALLEE-RETENTION-CLASS1**, stage (b) (gateway rule 12t): whether a
//! pointer a callee retains outlives its holder, decided from what the caller
//! can see (contract spec §C04.14).
//!
//! USER DECISION 2026-10-05: the caller keeps custody of a retained pointer
//! `P`, but must establish that `P`'s object outlives the holder, or that the
//! holder is destroyed or reset before `P` is released; otherwise the result
//! is `Pending` or `Unknown`, never `Safe`. Route G decides "outlives" from
//! exactly these facts, and refuses everything else (`Unknown`, the named
//! reason [`UNDECIDED`]):
//!
//! * **A static `P`** (a string literal) outlives every holder.
//! * **A frame holder**: `&L` for `L` one automatic, non-pointer, non-array
//!   object of the calling function that the body names only as a whole
//!   `&L` actual of a retaining or resetting callee. `L`'s storage ends when
//!   the function returns, and no copy of what it holds is ever made. A `P`
//!   the caller of this function supplied (an unrebound formal this body
//!   holds no custody of) outlives the frame. A `P` this body tracks (one
//!   known live identity) is recorded as held by `L` until `L` is reset or
//!   the function returns.
//! * **A tracked heap holder**: a name bound to one known live identity this
//!   body tracks. Whatever it retains is recorded as held until the holder is
//!   reset or released; a holder still holding at an exit (returned, stored,
//!   leaked) outlives the frame, and the exit refuses.
//! * **Everything else is undecided**: a holder the caller supplied (a
//!   formal, a member reached through one), the `global` holder or a static
//!   object for a non-static `P`, an unresolved, ambiguous or derived actual.
//!
//! While a record says `P` is held, a release or a transfer of `P` is refused
//! ([`RELEASED_WHILE_HELD`]): a pointer left dangling in a live holder is a
//! hazard only if the holder reads it, so it is never accused (no `Unsafe`).
//!
//! The Lean model is `QCore.RetainedBy`; [`DECISION_VECTORS`] and
//! [`TRACE_VECTORS`] are shared with it.
//!
//! Card **FB-EVENT-LOOP-RETENTION-AND-REGISTRATION** (USER DECISIONS
//! 2026-10-16, "Tracked holder path" and "R3: quant state"): a holder reached
//! through a member of an unrebound caller formal is a **path holder**
//! ([`Holder::Path`]); a retention there is recorded as held by that path and,
//! like a tracked holder, refuses at an exit unless a removal of exactly that
//! registration (`quant live #H: #holds(P) |-> #absent;`, [`Event::Remove`])
//! drops it first. A removal drops only the exactly matching record; an
//! unmatched removal drops nothing. A pointer into a member of an object
//! (`&X->f`) is held as that interior ([`HeldObject::SiteInterior`]), and a
//! release of the object while an interior is held refuses as a release of a
//! held object does. The Lean model is `QCore.RetentionPath`, bound by
//! [`PATH_DECISION_VECTORS`] and [`PATH_TRACE_VECTORS`].
//!
//! Card **RETENTION-UNMATCHED-REMOVAL-POISONS** (USER DECISION 2026-10-17,
//! "Yes, small fix card now"): Monkey's `_mk_event_del` clears the event's
//! registered status even through a loop that does not hold it, so a later
//! removal through the right loop does nothing. A removal therefore drops
//! only the exactly matching record that is not poisoned, and **poisons**
//! every other record whose held object it may name ([`remove`]); a poisoned
//! record ends only when its holder ends ([`end_holder`]: the loop's destroy,
//! a released tracked holder, a declared reset), refuses at an exit as
//! [`POISONED`], and a release of its object while it is held refuses.

/// The prefix a retaining callee's custody contract is installed under for
/// one classification (reserved: a source spelling it is escaped first).
pub(crate) const RETAINED_PREFIX: &str = "qcore_retained__";

/// The stable reason key of a retention whose lifetime the body does not
/// decide.
pub const UNDECIDED: &str = "retention-undecided";

/// The stable reason key of a release or transfer of a pointer a live holder
/// still retains.
pub const RELEASED_WHILE_HELD: &str = "retention-released-while-held";

/// Card **REFCOUNT-REFERENCE-RETURNING-DECLARATIONS** (rule 13e,
/// P-RETAINED-PREDEFINED): C11 6.4.2.2's predefined identifier and its two
/// GNU spellings. Each denotes a static array, so, like a string literal, it
/// outlives every holder (`variadic_nested`'s T6 reads them the same way).
pub const PREDEFINED_IDENTIFIERS: &[&str] = &["__func__", "__FUNCTION__", "__PRETTY_FUNCTION__"];

/// The minted name of `callee`'s custody contract.
pub(crate) fn retained_name(callee: &str) -> String {
    format!("{RETAINED_PREFIX}{callee}")
}

/// The callee a minted name stands for.
pub(crate) fn retained_callee(name: &str) -> Option<&str> {
    name.strip_prefix(RETAINED_PREFIX)
}

/// What the retained pointer's actual denotes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Retained {
    /// Storage of static duration: a string literal, a predefined
    /// identifier, or (card FQ-13, [`AddressDeclaration::FileScopeStatic`])
    /// `&G`, `G` an unshadowed file-scope object of static storage duration.
    Static,
    /// The object an unrebound formal designates, which this body holds no
    /// custody of: the caller supplied it, so it outlives this frame.
    CallerObject(String),
    /// One known live identity this body tracks.
    Tracked(usize),
    /// Card FB-EVENT-LOOP-RETENTION-AND-REGISTRATION: a member of one known
    /// live identity this body tracks (`&X->f`), the members outermost first.
    TrackedInterior(usize, Vec<String>),
    /// Anything else.
    Other,
    /// Card **RETENTION-NULL-CONSTANT-ACTUAL** (rule 12t, amended in place):
    /// a null pointer constant (after the cast reading,
    /// [`null_pointer_constant`]). It designates no object, so nothing is
    /// retained: the call decides with no record, whatever the holder.
    Nothing,
}

/// Card **FB-EVENT-LOOP-RETENTION-AND-REGISTRATION**: what a path holder
/// starts at.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PathRoot {
    /// An unrebound formal of the calling function, which this body names
    /// only through member accesses.
    Formal(String),
}

/// What the holder's actual denotes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Holder {
    /// `&L`, `L` an automatic object of this frame named only at holder
    /// positions.
    Frame(String),
    /// One known live identity this body tracks.
    Tracked(usize),
    /// The `global` holder, or storage of static duration.
    Global,
    /// Card FB-EVENT-LOOP-RETENTION-AND-REGISTRATION: the object a member
    /// path below a formal holds (`coll->evl`), resolved at the call.
    Path(PathRoot, Vec<String>),
    /// Anything else, a caller-supplied holder included.
    Foreign,
}

/// What a recorded retention keys on.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HeldObject {
    /// A tracked identity: its release or transfer is refused while held.
    Site(usize),
    /// A caller's object: this body cannot release it, so only the exit
    /// check reads it. Card FB-EVENT-LOOP-RETENTION-AND-REGISTRATION: an
    /// interior of a caller's object is named by its dotted path
    /// (`coll.event`).
    Name(String),
    /// Card FB-EVENT-LOOP-RETENTION-AND-REGISTRATION: a member of a tracked
    /// identity. Its release or transfer is refused as the identity's.
    SiteInterior(usize, Vec<String>),
}

impl HeldObject {
    /// The tracked identity the record keeps alive, if any: a release or a
    /// transfer of it while held refuses.
    #[must_use]
    pub fn site(&self) -> Option<usize> {
        match self {
            Self::Site(site) | Self::SiteInterior(site, _) => Some(*site),
            Self::Name(_) => None,
        }
    }
}

/// What holds a recorded retention.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HeldBy {
    /// An automatic object of this frame: dies at every exit.
    Frame(String),
    /// A tracked identity: holds until reset or released.
    Site(usize),
    /// Card FB-EVENT-LOOP-RETENTION-AND-REGISTRATION: the object at a member
    /// path below a formal; holds until a removal of exactly this record or a
    /// reset of that same path, and outlives the frame.
    Path(PathRoot, Vec<String>),
}

/// Card **RETENTION-UNMATCHED-REMOVAL-POISONS**: the stable reason key of a
/// record a removal through another (or an undecided) holder poisoned, still
/// held at an exit.
pub const POISONED: &str = "retention-removal-poisoned";

/// One recorded retention: what is held, and by what.
pub type Record = (HeldObject, HeldBy);

/// The decision at one retaining call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    /// The retained object outlives the holder: nothing to record.
    Outlives,
    /// Recorded until the holder is reset, released or dies.
    Record(HeldObject, HeldBy),
    /// Undecided: the call refuses ([`UNDECIDED`]).
    Undecided,
}

/// Rule 12t's decision table.
#[must_use]
pub fn decide(retained: &Retained, holder: &Holder) -> Decision {
    match (retained, holder) {
        (Retained::Static | Retained::Nothing, _) => Decision::Outlives,
        (Retained::Other, _) | (_, Holder::Foreign | Holder::Global) => Decision::Undecided,
        (Retained::CallerObject(_), Holder::Frame(_)) => Decision::Outlives,
        (Retained::CallerObject(name), Holder::Tracked(site)) => {
            Decision::Record(HeldObject::Name(name.clone()), HeldBy::Site(*site))
        }
        (Retained::Tracked(site), Holder::Frame(name)) => {
            Decision::Record(HeldObject::Site(*site), HeldBy::Frame(name.clone()))
        }
        (Retained::Tracked(site), Holder::Tracked(holder)) => {
            Decision::Record(HeldObject::Site(*site), HeldBy::Site(*holder))
        }
        // Card FB-EVENT-LOOP-RETENTION-AND-REGISTRATION: an interior is held
        // as the identity's member; a path holder records like a tracked one.
        (Retained::TrackedInterior(site, fields), holder) => {
            let object = HeldObject::SiteInterior(*site, fields.clone());
            match holder {
                Holder::Frame(name) => Decision::Record(object, HeldBy::Frame(name.clone())),
                Holder::Tracked(holder) => Decision::Record(object, HeldBy::Site(*holder)),
                Holder::Path(root, fields) => {
                    Decision::Record(object, HeldBy::Path(root.clone(), fields.clone()))
                }
                Holder::Global | Holder::Foreign => Decision::Undecided,
            }
        }
        (Retained::CallerObject(name), Holder::Path(root, fields)) => Decision::Record(
            HeldObject::Name(name.clone()),
            HeldBy::Path(root.clone(), fields.clone()),
        ),
        (Retained::Tracked(site), Holder::Path(root, fields)) => Decision::Record(
            HeldObject::Site(*site),
            HeldBy::Path(root.clone(), fields.clone()),
        ),
    }
}

/// Card **FB-EVENT-LOOP-RETENTION-AND-REGISTRATION** (rule 12t), corrected
/// by card **RETENTION-UNMATCHED-REMOVAL-POISONS**: what a removal names. Each
/// side is `None` when its actual is not one a record keys on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemovalKey {
    /// The held object the removal names.
    pub object: Option<HeldObject>,
    /// The holder it removes from.
    pub holder: Option<HeldBy>,
}

/// The removal of `retained` from `holder`, each side decided or not.
#[must_use]
pub fn removal_key(retained: &Retained, holder: &Holder) -> RemovalKey {
    let object = match retained {
        Retained::CallerObject(name) => Some(HeldObject::Name(name.clone())),
        Retained::Tracked(site) => Some(HeldObject::Site(*site)),
        Retained::TrackedInterior(site, fields) => {
            Some(HeldObject::SiteInterior(*site, fields.clone()))
        }
        Retained::Static | Retained::Other | Retained::Nothing => None,
    };
    let holder = match holder {
        Holder::Frame(name) => Some(HeldBy::Frame(name.clone())),
        Holder::Tracked(site) => Some(HeldBy::Site(*site)),
        Holder::Path(root, fields) => Some(HeldBy::Path(root.clone(), fields.clone())),
        Holder::Global | Holder::Foreign => None,
    };
    RemovalKey { object, holder }
}

/// Card **RETENTION-UNMATCHED-REMOVAL-POISONS**: whether a removal naming
/// `object` (`None`: undecided) may clear the status of `held`'s object. Only
/// two distinct tracked identities are known to be distinct objects; a
/// caller's object may be any other caller's object or a tracked one.
#[must_use]
pub fn may_name(object: Option<&HeldObject>, held: &HeldObject) -> bool {
    match object {
        None => true,
        Some(object) => match (object.site(), held.site()) {
            (Some(left), Some(right)) => left == right,
            _ => true,
        },
    }
}

/// Card **RETENTION-UNMATCHED-REMOVAL-POISONS** (rule 12t): one removal over
/// the records. The exactly matching record drops unless it is poisoned;
/// every record still held whose object the removal may name is poisoned.
pub fn remove(
    held: &mut std::collections::BTreeSet<Record>,
    poisoned: &mut std::collections::BTreeSet<Record>,
    key: &RemovalKey,
) {
    if let (Some(object), Some(holder)) = (&key.object, &key.holder) {
        let record = (object.clone(), holder.clone());
        if !poisoned.contains(&record) {
            held.remove(&record);
        }
    }
    for record in held.iter() {
        if may_name(key.object.as_ref(), &record.0) {
            poisoned.insert(record.clone());
        }
    }
}

/// Card **RETENTION-UNMATCHED-REMOVAL-POISONS** (rule 12t): a holder that
/// ends (a loop's destroy, a released tracked holder, a declared reset) holds
/// nothing any more, poisoned records included.
pub fn end_holder(
    held: &mut std::collections::BTreeSet<Record>,
    poisoned: &mut std::collections::BTreeSet<Record>,
    by: &HeldBy,
) {
    held.retain(|(_, holder)| holder != by);
    poisoned.retain(|(_, holder)| holder != by);
}

/// Card **RETENTION-NULL-CONSTANT-ACTUAL** (rule 12t, amended in place):
/// whether a retained actual, as spelled, is a null pointer: matched
/// enclosing parentheses and any number of leading pointer casts `( T * )`
/// (a type name of identifiers and `*`, ending in `*`) stripped, then `0`,
/// `NULL` or `nullptr`. The preprocessed `NULL` is `( ( void * ) 0 )`, a
/// C11 6.3.2.3p3 null pointer constant; a pointer cast of one is a null
/// pointer (6.3.2.3p4), which designates no object either. Structural:
/// nothing is evaluated, and every other spelling (a local, a formal, a call
/// result that may be null, `(void *) 1`, an integer cast) is not one.
#[must_use]
pub fn null_pointer_constant(words: &[&str]) -> bool {
    let mut words = words;
    loop {
        if words.len() >= 2 && words[0] == "(" && matching_close(words, 0) == Some(words.len() - 1)
        {
            words = &words[1..words.len() - 1];
            continue;
        }
        if words.first() == Some(&"(")
            && let Some(close) = matching_close(words, 0)
            && close >= 2
            && close + 1 < words.len()
            && words[close - 1] == "*"
            && words[1..close].iter().all(|word| {
                *word == "*"
                    || (!word.is_empty()
                        && word
                            .chars()
                            .all(|character| character.is_ascii_alphanumeric() || character == '_')
                        && !word.starts_with(|character: char| character.is_ascii_digit()))
            })
        {
            words = &words[close + 1..];
            continue;
        }
        return matches!(words, ["0" | "NULL" | "nullptr"]);
    }
}

/// The index of the `)` closing the `(` at `open`.
fn matching_close(words: &[&str], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (index, word) in words.iter().enumerate().skip(open) {
        match *word {
            "(" => depth += 1,
            ")" => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

/// Card **RETENTION-NULL-CONSTANT-ACTUAL**: `nullDecisionVectors` of
/// `QCore.RetentionNullConstant`: a null pointer constant decides outright
/// in every holder class (rule 12t's table otherwise unchanged).
pub const NULL_DECISION_VECTORS: &[(&str, &str, &str)] = &[
    ("nothing", "frame", "outlives"),
    ("nothing", "tracked", "outlives"),
    ("nothing", "global", "outlives"),
    ("nothing", "foreign", "outlives"),
    ("nothing", "path", "outlives"),
];

/// Card **RETENTION-NULL-CONSTANT-ACTUAL**: the spellings the reading
/// decides, and whether each is a null pointer (the brief's controls: a null
/// constant retains nothing; a local, a formal or a call result that may be
/// null is not one).
pub const NULL_SPELLING_VECTORS: &[(&str, bool)] = &[
    ("0", true),
    ("NULL", true),
    ("( ( void * ) 0 )", true),
    ("( void * ) 0", true),
    ("( char * ) ( void * ) 0", true),
    ("( ( struct x * ) 0 )", true),
    ("nullptr", true),
    ("p", false),
    ("( void * ) p", false),
    ("( void * ) 1", false),
    ("( int ) 0", false),
    ("f ( )", false),
    ("( void * ) f ( 0 )", false),
    ("1 - 1", false),
    ("( ) 0", false),
];

/// Card **FQ-13** (`RETENTION-FILE-SCOPE-OBJECT-ADDRESS`, rule 12t, amended
/// in place): the object a retained `&NAME` actual's name denotes in the
/// calling function, read from its Clang declaration (`QCore.RetentionStaticObject`'s
/// `Declaration`). Only [`AddressDeclaration::FileScopeStatic`] is read as
/// static storage; every other class is decided as before (the old reading
/// of such an actual is `Other`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AddressDeclaration {
    /// Every reference of `NAME` in the function denotes a file-scope object
    /// of static storage duration (C11 6.2.4p3), and the function declares
    /// nothing named `NAME`.
    FileScopeStatic,
    /// A file-scope `_Thread_local` / `__thread` object: per thread, so it
    /// does not outlive a holder another thread may read.
    FileScopeThread,
    /// The function declares something named `NAME` (a formal, a local of any
    /// storage class, a block-scope `extern`): shadowed or local.
    Local,
    /// A reference that does not denote an object (a function).
    NotAnObject,
    /// No reference, references to different declarations, or no AST.
    Unresolved,
}

impl AddressDeclaration {
    /// The retained class the reading gives.
    #[must_use]
    pub fn retained(self) -> Retained {
        match self {
            AddressDeclaration::FileScopeStatic => Retained::Static,
            _ => Retained::Other,
        }
    }
}

/// Card **FQ-13**: the name of a retained actual spelled `&NAME`, matched
/// parentheses erased around the whole and around `NAME` (`( & G )`,
/// `& ( G )`); `None` for every other spelling (a member `&G.f`, a subscript,
/// a cast, a call). Structural: the declaration is read separately.
#[must_use]
pub fn static_object_address<'a>(words: &[&'a str]) -> Option<&'a str> {
    let ["&", rest @ ..] = erase_parentheses(words) else {
        return None;
    };
    match erase_parentheses(rest) {
        [name] if is_plain_identifier(name) && !matches!(*name, "NULL" | "nullptr") => Some(name),
        _ => None,
    }
}

fn erase_parentheses<'s, 'a>(mut words: &'s [&'a str]) -> &'s [&'a str] {
    while words.len() >= 2 && words[0] == "(" && matching_close(words, 0) == Some(words.len() - 1) {
        words = &words[1..words.len() - 1];
    }
    words
}

fn is_plain_identifier(word: &str) -> bool {
    !word.is_empty()
        && word
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
        && !word.starts_with(|character: char| character.is_ascii_digit())
}

/// Card **FQ-13**: `staticObjectDecisionVectors` of
/// `QCore.RetentionStaticObject`: declaration class, holder class, decision.
/// A file-scope static object decides outright in every holder class; every
/// other declaration class is refused as before.
pub const STATIC_OBJECT_DECISION_VECTORS: &[(&str, &str, &str)] = &[
    ("file-scope-static", "frame", "outlives"),
    ("file-scope-static", "tracked", "outlives"),
    ("file-scope-static", "global", "outlives"),
    ("file-scope-static", "foreign", "outlives"),
    ("file-scope-static", "path", "outlives"),
    ("file-scope-thread", "frame", "undecided"),
    ("file-scope-thread", "tracked", "undecided"),
    ("file-scope-thread", "global", "undecided"),
    ("file-scope-thread", "foreign", "undecided"),
    ("file-scope-thread", "path", "undecided"),
    ("local", "frame", "undecided"),
    ("local", "tracked", "undecided"),
    ("local", "global", "undecided"),
    ("local", "foreign", "undecided"),
    ("local", "path", "undecided"),
    ("not-an-object", "global", "undecided"),
    ("not-an-object", "foreign", "undecided"),
    ("unresolved", "global", "undecided"),
    ("unresolved", "foreign", "undecided"),
];

/// Card **FQ-13**: the spellings the structural reading accepts, with the
/// name it reads (`None`: not an `&NAME` spelling, decided as before).
pub const STATIC_OBJECT_SPELLING_VECTORS: &[(&str, Option<&str>)] = &[
    ("& G", Some("G")),
    ("( & G )", Some("G")),
    ("( ( & G ) )", Some("G")),
    ("& ( G )", Some("G")),
    ("( & ( ( G ) ) )", Some("G")),
    ("G", None),
    ("& G . f", None),
    ("& G -> f", None),
    ("& G [ 0 ]", None),
    ("( void * ) & G", None),
    ("& ( void * ) G", None),
    ("& * p", None),
    ("& f ( )", None),
    ("& & G", None),
    ("& 0", None),
    ("& NULL", None),
    ("( & G ) + 1", None),
];

/// The refusal of an undecided retention.
#[must_use]
pub fn undecided_description(callee: &str, retained: &str, holder: &str) -> String {
    format!(
        "call to `{callee}` retains `{retained}` in `{holder}`, whose lifetime this body does not \
         decide against it ({UNDECIDED})"
    )
}

/// Card **FQ-34** / **RETENTION-DESCRIPTOR-UNDECIDED-PENDING**: the refusal of
/// an undecided retention of a descriptor (`resource_retained_by` of a
/// `resource_kind(fd, descriptor)` `i32`, contract specification §C04.14
/// "Retained descriptors"). When both the retained descriptor and the holder
/// are spelled, [`named_undecided_retention`] reads it as a named
/// lifetime-review hold (`Pending`, never `Safe`).
#[must_use]
pub fn descriptor_undecided_description(callee: &str, retained: &str, holder: &str) -> String {
    format!(
        "call to `{callee}` retains descriptor `{retained}` in `{holder}`, whose lifetime this \
         body does not decide against it ({UNDECIDED})"
    )
}

/// Card **FQ-41** (`RETENTION-UNDECIDED-PENDING`) and card
/// **RETENTION-DESCRIPTOR-UNDECIDED-PENDING** (rule 12t amended in place): the
/// callee, retained actual and holder a call-site refusal of an undecided
/// retention names, when `description` is exactly [`undecided_description`] or
/// [`descriptor_undecided_description`] and both the retained actual and the
/// holder are spelled. `None` for everything else: an actual the reader could
/// not read (`?`), an exit refusal ([`exit_description`],
/// [`poisoned_exit_description`]), a release while held, an overwrite refusal
/// of rules 70 or 116, and any text that merely resembles one.
///
/// USER DECISION 2026-10-05 (contract specification §C04.14, verbatim): "the
/// caller keeps custody but must establish that `P`'s object outlives the
/// holder (or the holder is reset or destroyed first), otherwise Pending or
/// Unknown, never Safe". A refusal this function reads is the one whose
/// outlives obligation a person can resolve by one named act, a review that
/// the named holder does not outlive the named object or descriptor (or is
/// reset or destroyed before it is released); the gateway classifies it
/// `Pending` (`legacy_verdict::is_held_call`). Every other retention refusal
/// stays `Unknown`. The Lean model is `QCore.RetentionUndecidedPending`.
#[must_use]
pub fn named_undecided_retention(description: &str) -> Option<(&str, &str, &str)> {
    let rest = description.strip_prefix("call to `")?;
    let rest = rest.strip_suffix(&format!(
        "`, whose lifetime this body does not decide against it ({UNDECIDED})"
    ))?;
    let (callee, rest) = rest.split_once("` retains ")?;
    let rest = rest
        .strip_prefix('`')
        .or_else(|| rest.strip_prefix("descriptor `"))?;
    let (retained, holder) = rest.split_once("` in `")?;
    let named = |text: &str| !text.is_empty() && text != "?" && !text.contains('`');
    (named(callee) && named(retained) && named(holder)).then_some((callee, retained, holder))
}

thread_local! {
    /// Card FQ-41: set only inside [`with_retention_reviews_accepted`].
    static REVIEWS_ACCEPTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Card **FQ-41**: run `f` as the analysis the named human act would produce,
/// a review accepting that every named holder does not outlive the object it
/// retains. Only `legacy_review_standing` uses it, for the second analysis it
/// joins onto a `Pending` row; nothing is ever published from it.
pub(crate) fn with_retention_reviews_accepted<T>(f: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            REVIEWS_ACCEPTED.with(|accepted| accepted.set(self.0));
        }
    }
    let _restore = Restore(REVIEWS_ACCEPTED.with(|accepted| accepted.replace(true)));
    f()
}

/// Card **FQ-41**: whether `description`, a refusal about to be recorded, is a
/// named retention hold whose review the current analysis accepts
/// ([`with_retention_reviews_accepted`]). Under acceptance the retention is
/// discharged as an outliving one (no record) instead of refused; outside it
/// this is always `false`.
#[must_use]
pub(crate) fn review_accepted(description: &str) -> bool {
    crate::legacy_c::cfg_reuse::unkeyed_read();
    REVIEWS_ACCEPTED.with(std::cell::Cell::get) && named_undecided_retention(description).is_some()
}

/// Card **R130-INSTANCE-TRAIT** (contract specification §C04.23.4): the
/// holder of a retention a custody trait's registration states, spelled with
/// its trace: the owner's actual, the trait, the owner's list the created
/// instance is linked into, and the instance member that keeps the pointer.
#[must_use]
pub fn registration_holder_description(
    owner: &str,
    trait_name: &str,
    list: &str,
    slot: &str,
) -> String {
    format!(
        "{owner} (registration via {trait_name}: the instance linked into {owner}->{list} keeps \
         it as ->{slot})"
    )
}

/// The refusal of a release or transfer of a held object.
#[must_use]
pub fn released_while_held_description(name: &str) -> String {
    format!(
        "`{name}` is released or transferred while a live holder retains it ({RELEASED_WHILE_HELD})"
    )
}

/// The refusal of an exit at which a tracked holder still retains something.
#[must_use]
pub fn exit_description(name: &str) -> String {
    format!("a holder retaining `{name}` may outlive this function's frame ({UNDECIDED})")
}

/// Card **CB-4-VTABLE-EXIT-RELEASE** (rule 12t amended; USER DIRECTION
/// 2026-12-14, "We have some custody breakage paths so we need to fix
/// them"): whether the leak of a live identity at an exit is withheld behind
/// the exit refusal of the record that holds it (`QCore.RetentionPathExitLeak`,
/// `withholds`). Only a tracked identity held by a path holder (the object at a
/// member path below a caller's formal: an inline setter's
/// `ctx->plugin_context = settings`, read by rule 70) qualifies. Whether that
/// holder took custody is exactly what the record leaves undecided, so the exit
/// refuses (`retention-undecided`) and accuses no leak for that identity. Every
/// other record keeps its leak: a frame holder dies with the frame, a tracked
/// holder is this body's own object, and an interior or a caller's object is
/// not the identity's custody. `proven` is a forwarded-lifetime proof, which
/// lifts the refusal and therefore never withholds.
#[must_use]
pub fn exit_withholds_leak(object: &HeldObject, by: &HeldBy, proven: bool) -> bool {
    !proven && matches!((object, by), (HeldObject::Site(_), HeldBy::Path(..)))
}

/// `exitLeakVectors` of `QCore.RetentionPathExitLeak`: held object class,
/// holder class, whether the identity's leak is withheld at the exit.
pub const EXIT_LEAK_VECTORS: &[(&str, &str, bool)] = &[
    ("site", "path", true),
    ("site", "site", false),
    ("site", "frame", false),
    ("interior", "path", false),
    ("name", "path", false),
];

/// Card **RETENTION-UNMATCHED-REMOVAL-POISONS**: the refusal of an exit at
/// which a poisoned record is still held.
#[must_use]
pub fn poisoned_exit_description(name: &str) -> String {
    format!(
        "a holder retaining `{name}` may outlive this function's frame: a removal through \
         another or an undecided holder cleared its registration status, so no later removal \
         ends it ({POISONED})"
    )
}

/// One event of a path, for the shared trace vectors: what the transfer
/// does to the records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// A retaining call with its decision.
    Retain(Decision),
    /// A release or transfer of a tracked identity.
    Release(usize),
    /// A reset of a frame holder.
    ResetFrame(String),
    /// A reset of a tracked holder.
    ResetSite(usize),
    /// A release of a tracked holder.
    ReleaseHolder(usize),
    /// Card FB-EVENT-LOOP-RETENTION-AND-REGISTRATION: a removal of one
    /// registration; card RETENTION-UNMATCHED-REMOVAL-POISONS: it poisons
    /// every other record it may name ([`remove`]).
    Remove(RemovalKey),
    /// Card RETENTION-UNMATCHED-REMOVAL-POISONS: the holder's destroy (a
    /// loop's, at any holder): it ends every record held there.
    Destroy(HeldBy),
}

/// The outcome of a path: `Safe` only when no event refused and no tracked
/// holder still holds at the exit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Safe,
    Refused,
}

/// Replay one path's events over the records, as route G's transfer does.
#[must_use]
pub fn replay(events: &[Event]) -> Outcome {
    let mut held: std::collections::BTreeSet<Record> = std::collections::BTreeSet::new();
    let mut poisoned: std::collections::BTreeSet<Record> = std::collections::BTreeSet::new();
    for event in events {
        match event {
            Event::Retain(Decision::Outlives) => {}
            Event::Retain(Decision::Undecided) => return Outcome::Refused,
            Event::Retain(Decision::Record(object, by)) => {
                held.insert((object.clone(), by.clone()));
            }
            Event::Release(site) => {
                if held.iter().any(|(object, _)| object.site() == Some(*site)) {
                    return Outcome::Refused;
                }
                // A released holder holds nothing any more.
                end_holder(&mut held, &mut poisoned, &HeldBy::Site(*site));
            }
            Event::ResetFrame(name) => {
                end_holder(&mut held, &mut poisoned, &HeldBy::Frame(name.clone()));
            }
            Event::ResetSite(site) | Event::ReleaseHolder(site) => {
                end_holder(&mut held, &mut poisoned, &HeldBy::Site(*site));
            }
            Event::Remove(key) => remove(&mut held, &mut poisoned, key),
            Event::Destroy(by) => end_holder(&mut held, &mut poisoned, by),
        }
    }
    // A frame holder dies at the exit; a tracked or path holder still holding
    // outlives the frame.
    if held
        .iter()
        .any(|(_, by)| matches!(by, HeldBy::Site(_) | HeldBy::Path(..)))
    {
        Outcome::Refused
    } else {
        Outcome::Safe
    }
}

/// `decisionVectors` of `QCore.RetainedBy`, row by row: retained class,
/// holder class, whether the call records, refuses or decides outright.
pub const DECISION_VECTORS: &[(&str, &str, &str)] = &[
    ("static", "frame", "outlives"),
    ("static", "tracked", "outlives"),
    ("static", "global", "outlives"),
    ("static", "foreign", "outlives"),
    ("caller", "frame", "outlives"),
    ("caller", "tracked", "record"),
    ("caller", "global", "undecided"),
    ("caller", "foreign", "undecided"),
    ("tracked", "frame", "record"),
    ("tracked", "tracked", "record"),
    ("tracked", "global", "undecided"),
    ("tracked", "foreign", "undecided"),
    ("other", "frame", "undecided"),
    ("other", "tracked", "undecided"),
    ("other", "global", "undecided"),
    ("other", "foreign", "undecided"),
];

/// `traceVectors` of `QCore.RetainedBy`: the brief's controls as event
/// paths, and whether each is `Safe`.
pub const TRACE_VECTORS: &[(&str, bool)] = &[
    // P (site 1) held by the frame holder L, L reset, then P released.
    ("frame-reset-then-release", true),
    // P released while L still holds it.
    ("release-before-reset", false),
    // P held by a tracked holder (site 2) that is released first.
    ("holder-released-then-release", true),
    // The tracked holder outlives P: P released while held.
    ("holder-outlives-p", false),
    // The tracked holder still holds at the exit.
    ("holder-at-exit", false),
    // A frame holder dies at the exit with P still live.
    ("frame-dies-at-exit", true),
    // A string literal in the global holder.
    ("static-in-global", true),
    // A tracked P in the global holder.
    ("tracked-in-global", false),
    // A caller-supplied holder.
    ("unknown-holder", false),
];

/// The event path a [`TRACE_VECTORS`] row names.
#[must_use]
pub fn trace(name: &str) -> Vec<Event> {
    let frame = || Holder::Frame("L".into());
    match name {
        "frame-reset-then-release" => vec![
            Event::Retain(decide(&Retained::Tracked(1), &frame())),
            Event::ResetFrame("L".into()),
            Event::Release(1),
        ],
        "release-before-reset" => vec![
            Event::Retain(decide(&Retained::Tracked(1), &frame())),
            Event::Release(1),
            Event::ResetFrame("L".into()),
        ],
        "holder-released-then-release" => vec![
            Event::Retain(decide(&Retained::Tracked(1), &Holder::Tracked(2))),
            Event::ReleaseHolder(2),
            Event::Release(1),
        ],
        "holder-outlives-p" => vec![
            Event::Retain(decide(&Retained::Tracked(1), &Holder::Tracked(2))),
            Event::Release(1),
            Event::ReleaseHolder(2),
        ],
        "holder-at-exit" => vec![Event::Retain(decide(
            &Retained::CallerObject("src".into()),
            &Holder::Tracked(2),
        ))],
        "frame-dies-at-exit" => vec![Event::Retain(decide(&Retained::Tracked(1), &frame()))],
        "static-in-global" => vec![Event::Retain(decide(&Retained::Static, &Holder::Global))],
        "tracked-in-global" => vec![Event::Retain(decide(
            &Retained::Tracked(1),
            &Holder::Global,
        ))],
        "unknown-holder" => vec![Event::Retain(decide(
            &Retained::CallerObject("src".into()),
            &Holder::Foreign,
        ))],
        _ => Vec::new(),
    }
}

/// `pathDecisionVectors` of `QCore.RetentionPath`: retained class, holder
/// class, decision, for the classes card FB-EVENT-LOOP-RETENTION-AND-REGISTRATION
/// adds (a path holder; an interior of a tracked identity).
pub const PATH_DECISION_VECTORS: &[(&str, &str, &str)] = &[
    ("static", "path", "outlives"),
    ("caller", "path", "record"),
    ("tracked", "path", "record"),
    ("interior", "path", "record"),
    ("other", "path", "undecided"),
    ("interior", "frame", "record"),
    ("interior", "tracked", "record"),
    ("interior", "global", "undecided"),
    ("interior", "foreign", "undecided"),
];

/// `pathTraceVectors` of `QCore.RetentionPath`: the card's controls as event
/// paths, and whether each is `Safe`.
pub const PATH_TRACE_VECTORS: &[(&str, bool)] = &[
    // A caller's object registered at a path and still held at the exit.
    ("path-held-at-exit", false),
    // Registered at a path, then removed from exactly that path.
    ("path-removed", true),
    // Removed from another path: the record stays.
    ("path-removed-elsewhere", false),
    // A removal whose object is undecided drops nothing.
    ("path-removal-undecided", false),
    // A removal with no record is the identity.
    ("removal-without-record", true),
    // An interior held by a tracked loop; the object released while held.
    ("interior-released-while-held", false),
    // The tracked loop released first (destroyed before deregistration):
    // the record ends with it, and the object's release decides.
    ("loop-destroyed-then-release", true),
    // Two registrations at one path; removing one leaves the other.
    ("one-of-two-removed", false),
    // Card RETENTION-UNMATCHED-REMOVAL-POISONS: the old sequence. Removed
    // through another path (poisoned), then through its own: still held.
    ("unmatched-then-matched", false),
    // The same with a tracked object and a tracked loop, then the object's
    // release: refused (released while held).
    ("unmatched-matched-release", false),
    // Removed through its own loop, then released: decides.
    ("matched-then-release", true),
    // The loop destroyed, then the object released: decides.
    ("destroy-then-release", true),
    // Poisoned, then its loop destroyed, then released: decides.
    ("poisoned-destroyed-release", true),
    // A path record poisoned, then the path's loop destroyed: decides.
    ("poisoned-path-destroyed", true),
    // A removal whose holder is undecided poisons the record of its object.
    ("undecided-holder-poisons", false),
    // A removal whose object is undecided poisons every record.
    ("undecided-object-poisons", false),
    // A removal of another tracked identity poisons nothing.
    ("other-identity-untouched", true),
];

/// The event path a [`PATH_TRACE_VECTORS`] row names.
#[must_use]
pub fn path_trace(name: &str) -> Vec<Event> {
    let path = || Holder::Path(PathRoot::Formal("coll".into()), vec!["evl".into()]);
    let other = || Holder::Path(PathRoot::Formal("config".into()), vec!["evl".into()]);
    let caller = || Retained::CallerObject("coll.event".into());
    let interior = || Retained::TrackedInterior(1, vec!["event".into()]);
    match name {
        "path-held-at-exit" => vec![Event::Retain(decide(&caller(), &path()))],
        "path-removed" => vec![
            Event::Retain(decide(&caller(), &path())),
            Event::Remove(removal_key(&caller(), &path())),
        ],
        "path-removed-elsewhere" => vec![
            Event::Retain(decide(&caller(), &path())),
            Event::Remove(removal_key(&caller(), &other())),
        ],
        "path-removal-undecided" => vec![
            Event::Retain(decide(&caller(), &path())),
            Event::Remove(removal_key(&Retained::Other, &path())),
        ],
        "removal-without-record" => vec![Event::Remove(removal_key(&caller(), &path()))],
        "interior-released-while-held" => vec![
            Event::Retain(decide(&interior(), &Holder::Tracked(2))),
            Event::Release(1),
            Event::ReleaseHolder(2),
        ],
        "loop-destroyed-then-release" => vec![
            Event::Retain(decide(&interior(), &Holder::Tracked(2))),
            Event::ReleaseHolder(2),
            Event::Release(1),
        ],
        "one-of-two-removed" => vec![
            Event::Retain(decide(&caller(), &path())),
            Event::Retain(decide(
                &Retained::CallerObject("coll.timer".into()),
                &path(),
            )),
            Event::Remove(removal_key(&caller(), &path())),
        ],
        "unmatched-then-matched" => vec![
            Event::Retain(decide(&caller(), &path())),
            Event::Remove(removal_key(&caller(), &other())),
            Event::Remove(removal_key(&caller(), &path())),
        ],
        "unmatched-matched-release" => vec![
            Event::Retain(decide(&interior(), &Holder::Tracked(2))),
            Event::Remove(removal_key(&interior(), &Holder::Tracked(3))),
            Event::Remove(removal_key(&interior(), &Holder::Tracked(2))),
            Event::Release(1),
            Event::ReleaseHolder(2),
            Event::ReleaseHolder(3),
        ],
        "matched-then-release" => vec![
            Event::Retain(decide(&interior(), &Holder::Tracked(2))),
            Event::Remove(removal_key(&interior(), &Holder::Tracked(2))),
            Event::Release(1),
            Event::ReleaseHolder(2),
        ],
        "destroy-then-release" => vec![
            Event::Retain(decide(&interior(), &Holder::Tracked(2))),
            Event::Destroy(HeldBy::Site(2)),
            Event::Release(1),
        ],
        "poisoned-destroyed-release" => vec![
            Event::Retain(decide(&interior(), &Holder::Tracked(2))),
            Event::Remove(removal_key(&interior(), &Holder::Tracked(3))),
            Event::Destroy(HeldBy::Site(2)),
            Event::Release(1),
            Event::ReleaseHolder(3),
        ],
        "poisoned-path-destroyed" => vec![
            Event::Retain(decide(&caller(), &path())),
            Event::Remove(removal_key(&caller(), &other())),
            Event::Destroy(HeldBy::Path(
                PathRoot::Formal("coll".into()),
                vec!["evl".into()],
            )),
        ],
        "undecided-holder-poisons" => vec![
            Event::Retain(decide(&caller(), &path())),
            Event::Remove(removal_key(&caller(), &Holder::Foreign)),
            Event::Remove(removal_key(&caller(), &path())),
        ],
        "undecided-object-poisons" => vec![
            Event::Retain(decide(&caller(), &path())),
            Event::Remove(removal_key(&Retained::Other, &path())),
            Event::Remove(removal_key(&caller(), &path())),
        ],
        "other-identity-untouched" => vec![
            Event::Retain(decide(&interior(), &Holder::Tracked(2))),
            Event::Remove(removal_key(
                &Retained::TrackedInterior(4, vec!["event".into()]),
                &Holder::Tracked(3),
            )),
            Event::Remove(removal_key(&interior(), &Holder::Tracked(2))),
            Event::Release(1),
        ],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn retained(name: &str) -> Retained {
        match name {
            "static" => Retained::Static,
            "caller" => Retained::CallerObject("p".into()),
            "tracked" => Retained::Tracked(1),
            _ => Retained::Other,
        }
    }

    fn holder(name: &str) -> Holder {
        match name {
            "frame" => Holder::Frame("L".into()),
            "tracked" => Holder::Tracked(2),
            "global" => Holder::Global,
            _ => Holder::Foreign,
        }
    }

    /// Card CB-4-VTABLE-EXIT-RELEASE: `EXIT_LEAK_VECTORS` bind the exit's
    /// withholding to `QCore.RetentionPathExitLeak.exitLeakVectors`, and a
    /// forwarded-lifetime proof never withholds.
    #[test]
    fn exit_leak_vectors_bind_the_withholding() {
        let object = |name: &str| match name {
            "site" => HeldObject::Site(1),
            "interior" => HeldObject::SiteInterior(1, vec!["f".into()]),
            _ => HeldObject::Name("p".into()),
        };
        let by = |name: &str| match name {
            "path" => HeldBy::Path(PathRoot::Formal("ctx".into()), vec!["m".into()]),
            "site" => HeldBy::Site(2),
            _ => HeldBy::Frame("L".into()),
        };
        for (o, b, withheld) in EXIT_LEAK_VECTORS {
            assert_eq!(
                exit_withholds_leak(&object(o), &by(b), false),
                *withheld,
                "{o} {b}"
            );
            assert!(!exit_withholds_leak(&object(o), &by(b), true), "{o} {b}");
        }
    }

    #[test]
    fn decision_vectors_bind_the_table() {
        for (p, h, expected) in DECISION_VECTORS {
            let label = match decide(&retained(p), &holder(h)) {
                Decision::Outlives => "outlives",
                Decision::Record(..) => "record",
                Decision::Undecided => "undecided",
            };
            assert_eq!(label, *expected, "{p} {h}");
        }
    }

    #[test]
    fn trace_vectors_bind_the_replay() {
        for (name, safe) in TRACE_VECTORS {
            let outcome = replay(&trace(name));
            assert_eq!(outcome == Outcome::Safe, *safe, "{name}");
        }
    }

    #[test]
    fn path_vectors_bind_the_table_and_the_replay() {
        let retained = |name: &str| match name {
            "static" => Retained::Static,
            "caller" => Retained::CallerObject("p".into()),
            "tracked" => Retained::Tracked(1),
            "interior" => Retained::TrackedInterior(1, vec!["event".into()]),
            _ => Retained::Other,
        };
        let holder = |name: &str| match name {
            "path" => Holder::Path(PathRoot::Formal("h".into()), vec!["evl".into()]),
            "frame" => Holder::Frame("L".into()),
            "tracked" => Holder::Tracked(2),
            "global" => Holder::Global,
            _ => Holder::Foreign,
        };
        for (p, h, expected) in PATH_DECISION_VECTORS {
            let label = match decide(&retained(p), &holder(h)) {
                Decision::Outlives => "outlives",
                Decision::Record(..) => "record",
                Decision::Undecided => "undecided",
            };
            assert_eq!(label, *expected, "{p} {h}");
        }
        for (name, safe) in PATH_TRACE_VECTORS {
            assert!(!path_trace(name).is_empty(), "{name}");
            assert_eq!(replay(&path_trace(name)) == Outcome::Safe, *safe, "{name}");
        }
    }

    /// Card RETENTION-NULL-CONSTANT-ACTUAL: the shared decision vectors, the
    /// spellings, and that a null constant leaves every path's records as
    /// they were (a retention of nothing is the identity).
    #[test]
    fn null_vectors_bind_the_table_and_the_reading() {
        let holder = |name: &str| match name {
            "path" => Holder::Path(PathRoot::Formal("h".into()), vec!["evl".into()]),
            "frame" => Holder::Frame("L".into()),
            "tracked" => Holder::Tracked(2),
            "global" => Holder::Global,
            _ => Holder::Foreign,
        };
        for (p, h, expected) in NULL_DECISION_VECTORS {
            assert_eq!(*p, "nothing");
            assert_eq!(*expected, "outlives");
            assert_eq!(decide(&Retained::Nothing, &holder(h)), Decision::Outlives);
        }
        for (spelling, null) in NULL_SPELLING_VECTORS {
            let words = spelling.split_whitespace().collect::<Vec<_>>();
            assert_eq!(null_pointer_constant(&words), *null, "{spelling}");
        }
        // Every other class's decision is unchanged by the reading.
        for (p, h, expected) in DECISION_VECTORS {
            let label = match decide(&retained(p), &holder(h)) {
                Decision::Outlives => "outlives",
                Decision::Record(..) => "record",
                Decision::Undecided => "undecided",
            };
            assert_eq!(label, *expected, "{p} {h}");
        }
        // A null retention between two events of a path changes nothing.
        for (name, _) in TRACE_VECTORS {
            let events = trace(name);
            for at in 0..=events.len() {
                let mut with = events.clone();
                with.insert(
                    at,
                    Event::Retain(decide(&Retained::Nothing, &Holder::Foreign)),
                );
                assert_eq!(replay(&with), replay(&events), "{name} at {at}");
            }
        }
        // A removal naming a null constant keys on no object, as before.
        assert_eq!(
            removal_key(&Retained::Nothing, &Holder::Tracked(2)).object,
            None
        );
    }

    /// Card FQ-13: the shared decision vectors through
    /// [`AddressDeclaration::retained`], the spellings, and that a static
    /// object's retention leaves every path's records as they were.
    #[test]
    fn static_object_vectors_bind_the_table_and_the_reading() {
        let declaration = |name: &str| match name {
            "file-scope-static" => AddressDeclaration::FileScopeStatic,
            "file-scope-thread" => AddressDeclaration::FileScopeThread,
            "local" => AddressDeclaration::Local,
            "not-an-object" => AddressDeclaration::NotAnObject,
            "unresolved" => AddressDeclaration::Unresolved,
            other => panic!("unknown declaration class {other}"),
        };
        let holder = |name: &str| match name {
            "path" => Holder::Path(PathRoot::Formal("h".into()), vec!["evl".into()]),
            "frame" => Holder::Frame("L".into()),
            "tracked" => Holder::Tracked(2),
            "global" => Holder::Global,
            _ => Holder::Foreign,
        };
        for (d, h, expected) in STATIC_OBJECT_DECISION_VECTORS {
            let label = match decide(&declaration(d).retained(), &holder(h)) {
                Decision::Outlives => "outlives",
                Decision::Record(..) => "record",
                Decision::Undecided => "undecided",
            };
            assert_eq!(label, *expected, "{d} {h}");
        }
        for (spelling, name) in STATIC_OBJECT_SPELLING_VECTORS {
            let words = spelling.split_whitespace().collect::<Vec<_>>();
            assert_eq!(static_object_address(&words), *name, "{spelling}");
        }
        for (name, _) in TRACE_VECTORS {
            let events = trace(name);
            for at in 0..=events.len() {
                let mut with = events.clone();
                with.insert(
                    at,
                    Event::Retain(decide(
                        &AddressDeclaration::FileScopeStatic.retained(),
                        &Holder::Global,
                    )),
                );
                assert_eq!(replay(&with), replay(&events), "{name} at {at}");
            }
        }
        assert_eq!(
            removal_key(
                &AddressDeclaration::FileScopeStatic.retained(),
                &Holder::Global
            )
            .object,
            None
        );
    }

    #[test]
    fn minted_names_round_trip() {
        assert_eq!(retained_callee(&retained_name("f")), Some("f"));
        assert_eq!(retained_callee("f"), None);
    }
}

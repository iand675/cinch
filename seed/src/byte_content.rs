//! Persistent byte contents for the checked-Core observer, not a body evaluator.
//!
//! The caller must first authenticate the actual checked declaration/primitive
//! and discharge its arithmetic bounds. This module supplies no source-name
//! contracts. Observation handles are scoped and epoch-pinned; historical
//! values used by a real copy remain immutable after their source is written.

use crate::core::LocalId;
use crate::types::{ITerm, IdxOp};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_SCOPE: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct RootId(usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ContentId { scope: u64, index: usize }

/// Never serialize an observation handle as a portable body or interface fact.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Snapshot {
    scope: u64,
    root: RootId,
    epoch: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ByteValue {
    /// A value already checked at U8 by the enclosing Core interpreter.
    Scalar(ITerm),
    /// An immutable read from a historical value, not a new read of its root.
    Read { contents: ContentId, index: ITerm },
}

#[derive(Clone, Debug)]
pub(crate) enum Contents {
    Unknown { root: RootId, version: u64 },
    Zero,
    Literal(Vec<ByteValue>),
    Slice { source: ContentId, start: ITerm },
    Replace { before: ContentId, at: ITerm, source: ContentId },
}

#[derive(Clone, Debug)]
struct ContentNode {
    length: ITerm,
    value: Contents,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Isolation {
    MayAlias,
    Fresh,
    Escaped,
}

#[derive(crate::StackClone, Debug)]
struct Root {
    length: ITerm,
    contents: ContentId,
    epoch: u64,
    isolation: Isolation,
}

/// Branches may clone state, but MUST share the arena/event supply. A write
/// in two sibling branches must never allocate the same observation epoch.
#[derive(Clone, Debug)]
pub(crate) struct ByteState {
    scope: u64,
    roots: HashMap<RootId, Root>,
    aliases: HashMap<LocalId, RootId>,
}

/// The single arena belongs to one checked proof context. It is deliberately
/// not Clone: forks share provenance, immutable values and fresh event IDs.
#[derive(Debug)]
pub(crate) struct ByteArena {
    scope: u64,
    next_root: usize,
    next_epoch: u64,
    contents: Vec<ContentNode>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ContentError {
    Exhausted,
    DuplicateBinding,
    WrongScope,
    UnknownBuffer,
    StaleObservation,
    EscapedBuffer,
    BoundsNotProved,
    InvalidContent,
}

/// Each answer must come from the enclosing checked arithmetic/evidence
/// context. The domain never upgrades an unknown comparison to a fact.
pub(crate) trait ByteBounds {
    fn equal(&self, left: &ITerm, right: &ITerm) -> bool;
    fn at_most(&self, left: &ITerm, right: &ITerm) -> bool;
    fn below(&self, left: &ITerm, right: &ITerm) -> bool;
}

fn plus(left: &ITerm, right: &ITerm) -> ITerm {
    ITerm::Bin(IdxOp::Add, Box::new(left.clone()), Box::new(right.clone())).normalize()
}

fn minus(left: &ITerm, right: &ITerm) -> ITerm {
    ITerm::Bin(IdxOp::Sub, Box::new(left.clone()), Box::new(right.clone())).normalize()
}

impl ByteArena {
    #[crate::grows_stack]
    pub(crate) fn new() -> Result<Self, ContentError> {
        let scope = NEXT_SCOPE.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map_err(|_| ContentError::Exhausted)?;
        Ok(Self { scope, next_root: 0, next_epoch: 1, contents: Vec::new() })
    }

    pub(crate) fn state(&self) -> ByteState {
        ByteState { scope: self.scope, roots: HashMap::new(), aliases: HashMap::new() }
    }

    fn check_state(&self, state: &ByteState) -> Result<(), ContentError> {
        if state.scope == self.scope { Ok(()) } else { Err(ContentError::WrongScope) }
    }

    fn epoch(&mut self) -> Result<u64, ContentError> {
        let current = self.next_epoch;
        self.next_epoch = current.checked_add(1).ok_or(ContentError::Exhausted)?;
        Ok(current)
    }

    fn node(&self, id: ContentId) -> Result<&ContentNode, ContentError> {
        if id.scope != self.scope { return Err(ContentError::WrongScope); }
        self.contents.get(id.index).ok_or(ContentError::InvalidContent)
    }

    pub(crate) fn describe(&self, id: ContentId) -> Result<(&ITerm, &Contents), ContentError> {
        let node = self.node(id)?;
        Ok((&node.length, &node.value))
    }

    fn validate_value(&self, value: &ByteValue) -> Result<(), ContentError> {
        match value {
            ByteValue::Read { contents, .. } => { self.node(*contents)?; Ok(()) }
            ByteValue::Scalar(ITerm::Num(n)) => match n.parse::<u8>() {
                Ok(_) => Ok(()),
                Err(_) => Err(ContentError::BoundsNotProved),
            },
            ByteValue::Scalar(_) => Ok(()),
        }
    }

    #[crate::grows_stack]
    fn push(&mut self, length: ITerm, value: Contents) -> ContentId {
        let id = ContentId { scope: self.scope, index: self.contents.len() };
        self.contents.push(ContentNode { length, value });
        id
    }

    fn bounded_length(length: &ITerm, facts: &impl ByteBounds) -> bool {
        facts.at_most(&ITerm::num(0), length)
            && facts.at_most(length, &ITerm::num(i64::MAX as i128))
    }

    fn root_id(&mut self) -> Result<RootId, ContentError> {
        let id = RootId(self.next_root);
        self.next_root = self.next_root.checked_add(1).ok_or(ContentError::Exhausted)?;
        Ok(id)
    }

    fn bind_root(&mut self, state: &mut ByteState, local: LocalId, root: RootId, length: ITerm,
                 contents: ContentId, isolation: Isolation) -> Result<Snapshot, ContentError> {
        if state.aliases.contains_key(&local) { return Err(ContentError::DuplicateBinding); }
        state.roots.insert(root, Root { length, contents, epoch: 0, isolation });
        state.aliases.insert(local, root);
        Ok(Snapshot { scope: self.scope, root, epoch: 0 })
    }

    /// Inputs can alias one another. Distinct local IDs are not a separation proof.
    pub(crate) fn input(&mut self, state: &mut ByteState, local: LocalId, length: ITerm,
                        facts: &impl ByteBounds) -> Result<Snapshot, ContentError> {
        self.check_state(state)?;
        if !Self::bounded_length(&length, facts) { return Err(ContentError::BoundsNotProved); }
        let root = self.root_id()?;
        let contents = self.push(length.clone(), Contents::Unknown { root, version: 0 });
        self.bind_root(state, local, root, length, contents, Isolation::MayAlias)
    }

    /// Exact fresh bytesNew ABI: normal return has independent zeroed storage.
    pub(crate) fn zeroed(&mut self, state: &mut ByteState, local: LocalId, length: ITerm,
                         facts: &impl ByteBounds) -> Result<Snapshot, ContentError> {
        self.check_state(state)?;
        if !Self::bounded_length(&length, facts) { return Err(ContentError::BoundsNotProved); }
        let root = self.root_id()?;
        let contents = self.push(length.clone(), Contents::Zero);
        self.bind_root(state, local, root, length, contents, Isolation::Fresh)
    }

    /// Use only after actual bounded from-u8s execution established these U8s.
    /// In particular, this is NOT an unconditional law over arbitrary Lists.
    pub(crate) fn literal(&mut self, state: &mut ByteState, local: LocalId, bytes: Vec<ByteValue>)
        -> Result<Snapshot, ContentError>
    {
        self.check_state(state)?;
        if bytes.len() as u128 > i64::MAX as u128 { return Err(ContentError::BoundsNotProved); }
        for value in &bytes { self.validate_value(value)?; }
        let root = self.root_id()?;
        let length = ITerm::num(bytes.len() as i128);
        let contents = self.push(length.clone(), Contents::Literal(bytes));
        self.bind_root(state, local, root, length, contents, Isolation::Fresh)
    }

    pub(crate) fn alias(&self, state: &mut ByteState, local: LocalId, existing: LocalId)
        -> Result<(), ContentError>
    {
        self.check_state(state)?;
        let root = *state.aliases.get(&existing).ok_or(ContentError::UnknownBuffer)?;
        if state.aliases.get(&local).is_some_and(|prior| *prior != root) {
            return Err(ContentError::DuplicateBinding);
        }
        state.aliases.insert(local, root);
        Ok(())
    }

    pub(crate) fn snapshot(&self, state: &ByteState, local: LocalId) -> Result<Snapshot, ContentError> {
        self.check_state(state)?;
        let id = *state.aliases.get(&local).ok_or(ContentError::UnknownBuffer)?;
        let root = state.roots.get(&id).ok_or(ContentError::UnknownBuffer)?;
        if root.isolation == Isolation::Escaped { return Err(ContentError::EscapedBuffer); }
        Ok(Snapshot { scope: self.scope, root: id, epoch: root.epoch })
    }

    pub(crate) fn observe(&self, state: &ByteState, snapshot: Snapshot) -> Result<ContentId, ContentError> {
        self.check_state(state)?;
        if snapshot.scope != self.scope { return Err(ContentError::WrongScope); }
        let root = state.roots.get(&snapshot.root).ok_or(ContentError::UnknownBuffer)?;
        if root.epoch != snapshot.epoch { return Err(ContentError::StaleObservation); }
        if root.isolation == Isolation::Escaped { return Err(ContentError::EscapedBuffer); }
        Ok(root.contents)
    }

    /// Length survives contents writes and raw-address escape.
    pub(crate) fn length<'a>(&self, state: &'a ByteState, local: LocalId) -> Result<&'a ITerm, ContentError> {
        self.check_state(state)?;
        let id = state.aliases.get(&local).ok_or(ContentError::UnknownBuffer)?;
        Ok(&state.roots.get(id).ok_or(ContentError::UnknownBuffer)?.length)
    }

    fn checked_range(&self, contents: ContentId, start: &ITerm, count: &ITerm, facts: &impl ByteBounds)
        -> Result<(), ContentError>
    {
        let length = &self.node(contents)?.length;
        if !facts.at_most(&ITerm::num(0), start) || !facts.at_most(&ITerm::num(0), count)
            || !facts.at_most(&plus(start, count), length)
        { return Err(ContentError::BoundsNotProved); }
        Ok(())
    }

    /// Create a value slice, not an aliasing mutable ByteView. Callers must
    /// retain root+offset separately for a real source ByteView alias.
    fn slice_value(&mut self, mut source: ContentId, mut start: ITerm, count: ITerm,
                   facts: &impl ByteBounds) -> Result<ContentId, ContentError> {
        self.checked_range(source, &start, &count, facts)?;
        loop {
            let node = self.node(source)?;
            if facts.equal(&start, &ITerm::num(0)) && facts.equal(&count, &node.length) { return Ok(source); }
            match &node.value {
                Contents::Slice { source: inner, start: base } => {
                    start = plus(base, &start);
                    source = *inner;
                }
                Contents::Replace { before, at, source: inserted } => {
                    let end = plus(&start, &count);
                    let inserted_end = plus(at, &self.node(*inserted)?.length);
                    if facts.at_most(&end, at) || facts.at_most(&inserted_end, &start) {
                        source = *before;
                    } else if facts.at_most(at, &start) && facts.at_most(&end, &inserted_end) {
                        start = minus(&start, at);
                        source = *inserted;
                    } else { break; }
                }
                _ => break,
            }
        }
        Ok(self.push(count, Contents::Slice { source, start }))
    }

    pub(crate) fn copied_slice(&mut self, state: &mut ByteState, local: LocalId,
                               source: Snapshot, start: ITerm, count: ITerm, facts: &impl ByteBounds)
        -> Result<Snapshot, ContentError>
    {
        let contents = self.observe(state, source)?;
        let value = self.slice_value(contents, start, count.clone(), facts)?;
        let root = self.root_id()?;
        self.bind_root(state, local, root, count, value, Isolation::Fresh)
    }

    fn invalidate_may_alias(&mut self, state: &mut ByteState, written: Option<RootId>) -> Result<(), ContentError> {
        let event = self.epoch()?;
        for (id, root) in &mut state.roots {
            if Some(*id) != written && (written.is_none() || root.isolation != Isolation::Fresh) {
                root.epoch = event;
                root.contents = self.push(root.length.clone(), Contents::Unknown { root: *id, version: event });
            }
        }
        Ok(())
    }

    /// Read the complete RHS before updating any destination: overlapping copy
    /// is memmove, not forward propagation through a partially updated root.
    pub(crate) fn copy(&mut self, state: &mut ByteState, destination: LocalId, at: ITerm,
                       source: Snapshot, start: ITerm, count: ITerm, facts: &impl ByteBounds)
        -> Result<Snapshot, ContentError>
    {
        let old_source = self.observe(state, source)?;
        let destination_snapshot = self.snapshot(state, destination)?;
        let old_destination = self.observe(state, destination_snapshot)?;
        self.checked_range(old_source, &start, &count, facts)?;
        self.checked_range(old_destination, &at, &count, facts)?;
        if facts.equal(&count, &ITerm::num(0)) { return Ok(destination_snapshot); }
        let value = self.slice_value(old_source, start, count, facts)?;
        let root = state.roots.get(&destination_snapshot.root).ok_or(ContentError::UnknownBuffer)?;
        let isolation = root.isolation;
        let length = root.length.clone();
        let contents = if facts.equal(&at, &ITerm::num(0)) && facts.equal(&self.node(value)?.length, &length) {
            value
        } else { self.push(length, Contents::Replace { before: old_destination, at, source: value }) };
        let epoch = self.epoch()?;
        let root = state.roots.get_mut(&destination_snapshot.root).ok_or(ContentError::UnknownBuffer)?;
        root.contents = contents;
        root.epoch = epoch;
        if isolation != Isolation::Fresh { self.invalidate_may_alias(state, Some(destination_snapshot.root))?; }
        self.snapshot(state, destination)
    }

    pub(crate) fn write(&mut self, state: &mut ByteState, destination: LocalId, index: ITerm,
                        byte: ByteValue, facts: &impl ByteBounds) -> Result<Snapshot, ContentError> {
        self.validate_value(&byte)?;
        let old = self.snapshot(state, destination)?;
        let old_contents = self.observe(state, old)?;
        self.checked_range(old_contents, &index, &ITerm::num(1), facts)?;
        let value = self.push(ITerm::num(1), Contents::Literal(vec![byte]));
        let root = state.roots.get(&old.root).ok_or(ContentError::UnknownBuffer)?;
        let isolation = root.isolation;
        let contents = self.push(root.length.clone(), Contents::Replace { before: old_contents, at: index, source: value });
        let epoch = self.epoch()?;
        let root = state.roots.get_mut(&old.root).ok_or(ContentError::UnknownBuffer)?;
        root.contents = contents;
        root.epoch = epoch;
        if isolation != Isolation::Fresh { self.invalidate_may_alias(state, Some(old.root))?; }
        self.snapshot(state, destination)
    }

    pub(crate) fn unknown_write(&mut self, state: &mut ByteState) -> Result<(), ContentError> {
        self.check_state(state)?;
        self.invalidate_may_alias(state, None)
    }

    pub(crate) fn opaque_call(&mut self, state: &mut ByteState) -> Result<(), ContentError> {
        self.check_state(state)?;
        // Unknown code may capture a buffer or return an alias as well as write.
        for root in state.roots.values_mut() { root.isolation = Isolation::Escaped; }
        self.unknown_write(state)
    }

    /// An untracked escaping address cannot create ongoing readonly authority.
    pub(crate) fn escape(&mut self, state: &mut ByteState, local: LocalId) -> Result<(), ContentError> {
        self.check_state(state)?;
        let root = *state.aliases.get(&local).ok_or(ContentError::UnknownBuffer)?;
        let fresh = state.roots.get(&root).ok_or(ContentError::UnknownBuffer)?.isolation == Isolation::Fresh;
        let event = self.epoch()?;
        for (id, entry) in &mut state.roots {
            if *id == root || (!fresh && entry.isolation != Isolation::Fresh) {
                entry.isolation = Isolation::Escaped;
                entry.epoch = event;
                entry.contents = self.push(entry.length.clone(), Contents::Unknown { root: *id, version: event });
            }
        }
        Ok(())
    }

    pub(crate) fn read(&self, state: &ByteState, snapshot: Snapshot, index: ITerm,
                       facts: &impl ByteBounds) -> Result<ByteValue, ContentError> {
        let mut contents = self.observe(state, snapshot)?;
        let mut index = index;
        self.checked_range(contents, &index, &ITerm::num(1), facts)?;
        loop {
            let node = self.node(contents)?;
            match &node.value {
                Contents::Zero => return Ok(ByteValue::Scalar(ITerm::num(0))),
                Contents::Literal(values) => {
                    if let ITerm::Num(number) = &index {
                        if let Ok(at) = number.parse::<usize>() {
                            return values.get(at).cloned().ok_or(ContentError::BoundsNotProved);
                        }
                    }
                    return Ok(ByteValue::Read { contents, index });
                }
                Contents::Slice { source, start } => { index = plus(start, &index); contents = *source; }
                Contents::Replace { before, at, source } => {
                    let end = plus(at, &self.node(*source)?.length);
                    if facts.below(&index, at) || facts.at_most(&end, &index) { contents = *before; }
                    else if facts.at_most(at, &index) && facts.below(&index, &end) {
                        index = minus(&index, at); contents = *source;
                    } else { return Ok(ByteValue::Read { contents, index }); }
                }
                Contents::Unknown { root, version } => {
                    // The pair is an immutable historical input value. It is
                    // intentionally not reinterpreted using the current root.
                    let _ = (root, version);
                    return Ok(ByteValue::Read { contents, index });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Ground;
    fn number(term: &ITerm) -> Option<i128> {
        match term.normalize() { ITerm::Num(n) => n.parse().ok(), _ => None }
    }
    impl ByteBounds for Ground {
        fn equal(&self, a: &ITerm, b: &ITerm) -> bool { a == b || matches!((number(a), number(b)), (Some(x), Some(y)) if x == y) }
        fn at_most(&self, a: &ITerm, b: &ITerm) -> bool { self.equal(a,b) || matches!((number(a), number(b)), (Some(x), Some(y)) if x <= y) }
        fn below(&self, a: &ITerm, b: &ITerm) -> bool { matches!((number(a), number(b)), (Some(x), Some(y)) if x < y) }
    }
    fn byte(n: i128) -> ByteValue { ByteValue::Scalar(ITerm::num(n)) }
    fn values(arena: &ByteArena, state: &ByteState, snapshot: Snapshot, count: usize) -> Vec<ByteValue> {
        (0..count).map(|i| arena.read(state, snapshot, ITerm::num(i as i128), &Ground).unwrap()).collect()
    }

    #[test]
    fn aliases_invalidate_contents_but_not_lengths() {
        let mut arena = ByteArena::new().unwrap(); let mut state = arena.state();
        let before = arena.literal(&mut state, LocalId(0), vec![byte(1), byte(2)]).unwrap();
        arena.alias(&mut state, LocalId(1), LocalId(0)).unwrap();
        let after = arena.write(&mut state, LocalId(1), ITerm::num(0), byte(9), &Ground).unwrap();
        assert_eq!(arena.observe(&state, before), Err(ContentError::StaleObservation));
        assert_eq!(values(&arena, &state, after, 2), vec![byte(9), byte(2)]);
        assert_eq!(arena.length(&state, LocalId(0)).unwrap(), &ITerm::num(2));
    }

    #[test]
    fn possible_input_aliases_are_not_assumed_disjoint() {
        let mut arena = ByteArena::new().unwrap(); let mut state = arena.state();
        arena.input(&mut state, LocalId(0), ITerm::num(2), &Ground).unwrap();
        let second = arena.input(&mut state, LocalId(1), ITerm::num(2), &Ground).unwrap();
        let fresh = arena.zeroed(&mut state, LocalId(2), ITerm::num(2), &Ground).unwrap();
        arena.write(&mut state, LocalId(0), ITerm::num(0), byte(4), &Ground).unwrap();
        assert_eq!(arena.observe(&state, second), Err(ContentError::StaleObservation));
        assert!(arena.observe(&state, fresh).is_ok());
    }

    #[test]
    fn fresh_writes_preserve_unrelated_inputs() {
        let mut arena = ByteArena::new().unwrap(); let mut state = arena.state();
        let input = arena.input(&mut state, LocalId(0), ITerm::num(2), &Ground).unwrap();
        arena.zeroed(&mut state, LocalId(1), ITerm::num(2), &Ground).unwrap();
        arena.write(&mut state, LocalId(1), ITerm::num(0), byte(4), &Ground).unwrap();
        assert!(arena.observe(&state, input).is_ok());
    }

    #[test]
    fn overlapping_memmove_uses_the_complete_prestate_in_both_directions() {
        for (destination, source, expected) in [(1,0,vec![byte(1),byte(1),byte(2),byte(3)]), (0,1,vec![byte(2),byte(3),byte(4),byte(4)])] {
            let mut arena = ByteArena::new().unwrap(); let mut state = arena.state();
            let before = arena.literal(&mut state, LocalId(0), vec![byte(1),byte(2),byte(3),byte(4)]).unwrap();
            let after = arena.copy(&mut state, LocalId(0), ITerm::num(destination), before, ITerm::num(source), ITerm::num(3), &Ground).unwrap();
            assert_eq!(values(&arena,&state,after,4), expected);
        }
    }

    #[test]
    fn actual_copy_preserves_historical_values_after_source_write() {
        let mut arena = ByteArena::new().unwrap(); let mut state = arena.state();
        let input = arena.literal(&mut state, LocalId(0), vec![byte(1),byte(2)]).unwrap();
        let copy = arena.copied_slice(&mut state, LocalId(1), input, ITerm::num(0), ITerm::num(2), &Ground).unwrap();
        arena.write(&mut state, LocalId(0), ITerm::num(0), byte(9), &Ground).unwrap();
        assert_eq!(values(&arena,&state,copy,2), vec![byte(1),byte(2)]);
    }

    #[test]
    fn sibling_branch_writes_and_other_scopes_cannot_alias_observation_ids() {
        let mut arena = ByteArena::new().unwrap(); let mut first = arena.state();
        arena.zeroed(&mut first, LocalId(0), ITerm::num(1), &Ground).unwrap();
        let mut second = first.clone();
        let a = arena.write(&mut first, LocalId(0), ITerm::num(0), byte(1), &Ground).unwrap();
        let b = arena.write(&mut second, LocalId(0), ITerm::num(0), byte(2), &Ground).unwrap();
        assert_ne!(a,b);
        assert_eq!(arena.observe(&second,a), Err(ContentError::StaleObservation));
        let mut other = ByteArena::new().unwrap(); let mut third = other.state();
        other.zeroed(&mut third, LocalId(0), ITerm::num(1), &Ground).unwrap();
        assert_eq!(other.observe(&third,a), Err(ContentError::WrongScope));
    }

    #[test]
    fn unknown_and_escaped_writes_do_not_grant_readonly_evidence() {
        let mut arena = ByteArena::new().unwrap(); let mut state = arena.state();
        let before = arena.zeroed(&mut state, LocalId(0), ITerm::num(2), &Ground).unwrap();
        arena.unknown_write(&mut state).unwrap();
        assert_eq!(arena.observe(&state,before), Err(ContentError::StaleObservation));
        arena.escape(&mut state,LocalId(0)).unwrap();
        assert_eq!(arena.snapshot(&state,LocalId(0)), Err(ContentError::EscapedBuffer));
        assert_eq!(arena.length(&state,LocalId(0)).unwrap(), &ITerm::num(2));
    }

    #[test]
    fn invalid_and_unproved_ranges_are_refused() {
        let mut arena = ByteArena::new().unwrap(); let mut state = arena.state();
        let input = arena.zeroed(&mut state,LocalId(0),ITerm::num(2),&Ground).unwrap();
        assert_eq!(arena.read(&state,input,ITerm::num(2),&Ground),Err(ContentError::BoundsNotProved));
        assert_eq!(arena.copied_slice(&mut state,LocalId(1),input,ITerm::num(-1),ITerm::num(1),&Ground),Err(ContentError::BoundsNotProved));
        assert_eq!(arena.input(&mut state,LocalId(2),ITerm::num(i64::MAX as i128+1),&Ground),Err(ContentError::BoundsNotProved));
    }

    #[test]
    fn foreign_content_handles_invalid_bytes_and_rebound_locals_are_rejected() {
        let mut first = ByteArena::new().unwrap(); let mut a = first.state();
        let input = first.input(&mut a,LocalId(0),ITerm::num(1),&Ground).unwrap();
        let foreign = first.read(&a,input,ITerm::num(0),&Ground).unwrap();
        let mut second = ByteArena::new().unwrap(); let mut b = second.state();
        assert_eq!(second.literal(&mut b,LocalId(0),vec![foreign]),Err(ContentError::WrongScope));
        assert_eq!(second.literal(&mut b,LocalId(0),vec![byte(256)]),Err(ContentError::BoundsNotProved));
        second.zeroed(&mut b,LocalId(0),ITerm::num(1),&Ground).unwrap();
        assert_eq!(second.zeroed(&mut b,LocalId(0),ITerm::num(1),&Ground),Err(ContentError::DuplicateBinding));
    }

    #[test]
    fn escaping_a_possible_alias_and_opaque_calls_revoke_live_authority() {
        let mut arena = ByteArena::new().unwrap(); let mut state = arena.state();
        arena.input(&mut state,LocalId(0),ITerm::num(1),&Ground).unwrap();
        let second = arena.input(&mut state,LocalId(1),ITerm::num(1),&Ground).unwrap();
        let fresh = arena.zeroed(&mut state,LocalId(2),ITerm::num(1),&Ground).unwrap();
        arena.escape(&mut state,LocalId(0)).unwrap();
        assert_eq!(arena.observe(&state,second),Err(ContentError::StaleObservation));
        assert_eq!(arena.snapshot(&state,LocalId(1)),Err(ContentError::EscapedBuffer));
        assert!(arena.observe(&state,fresh).is_ok());
        arena.opaque_call(&mut state).unwrap();
        assert_eq!(arena.snapshot(&state,LocalId(2)),Err(ContentError::EscapedBuffer));
    }

    #[test]
    fn rfc_label_layout_preserves_opaque_payloads_and_detects_wrong_offsets() {
        for label_offset in [3,4] {
            let mut arena = ByteArena::new().unwrap(); let mut state = arena.state();
            let label = arena.input(&mut state,LocalId(0),ITerm::num(7),&Ground).unwrap();
            let context = arena.input(&mut state,LocalId(1),ITerm::num(4),&Ground).unwrap();
            let label_value = arena.observe(&state,label).unwrap();
            let context_value = arena.observe(&state,context).unwrap();
            arena.zeroed(&mut state,LocalId(2),ITerm::num(15),&Ground).unwrap();
            for (offset,value) in [(0,0x12),(1,0x34),(2,7),(10,4)] {
                arena.write(&mut state,LocalId(2),ITerm::num(offset),byte(value),&Ground).unwrap();
            }
            arena.copy(&mut state,LocalId(2),ITerm::num(label_offset),label,ITerm::num(0),ITerm::num(7),&Ground).unwrap();
            arena.copy(&mut state,LocalId(2),ITerm::num(11),context,ITerm::num(0),ITerm::num(4),&Ground).unwrap();
            let encoded = arena.snapshot(&state,LocalId(2)).unwrap();
            let recovered_label = arena.copied_slice(&mut state,LocalId(3),encoded,ITerm::num(3),ITerm::num(7),&Ground).unwrap();
            let recovered_context = arena.copied_slice(&mut state,LocalId(4),encoded,ITerm::num(11),ITerm::num(4),&Ground).unwrap();
            if label_offset == 3 {
                assert_eq!(arena.observe(&state,recovered_label).unwrap(),label_value);
            } else {
                assert_ne!(arena.observe(&state,recovered_label).unwrap(),label_value);
            }
            assert_eq!(arena.observe(&state,recovered_context).unwrap(),context_value);
            assert_eq!(arena.read(&state,encoded,ITerm::num(0),&Ground).unwrap(),byte(0x12));
            assert_eq!(arena.read(&state,encoded,ITerm::num(1),&Ground).unwrap(),byte(0x34));
        }
    }
}

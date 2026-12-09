// Included in the existing Core evaluator. This wraps its SAME event vector;
// it adds immutable prefix identity, not byte semantics, a heap, or an evaluator.

#[crate::grows_stack]
fn next_core_journal_identity() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_update(std::sync::atomic::Ordering::Relaxed,
        std::sync::atomic::Ordering::Relaxed, |value| value.checked_add(1))
        .expect("symbolic journal identity space exhausted")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CoreJournalPrefix {
    root: u64,
    last: Option<(u64, usize)>,
    length: usize,
}

#[derive(Debug)]
struct CoreDmaJournal {
    events: Vec<DmaWrite>,
    root: u64,
    append_namespace: u64,
    last: Option<(u64, usize)>,
}
impl Default for CoreDmaJournal {
    fn default() -> Self {
        let identity = next_core_journal_identity();
        Self { events: Vec::new(), root: identity, append_namespace: identity, last: None }
    }
}
impl Clone for CoreDmaJournal {
    #[crate::grows_stack]
    fn clone(&self) -> Self {
        Self { events: self.events.clone(), root: self.root,
            append_namespace: next_core_journal_identity(), last: self.last }
    }
}
impl CoreDmaJournal {
    #[crate::grows_stack]
    fn push(&mut self, event: DmaWrite) {
        self.events.push(event);
        self.last = Some((self.append_namespace, self.events.len()));
    }
    fn extend(&mut self, events: impl IntoIterator<Item = DmaWrite>) {
        for event in events { self.push(event); }
    }
    fn prefix_identity(&self) -> CoreJournalPrefix {
        CoreJournalPrefix { root: self.root, last: self.last, length: self.events.len() }
    }
}
impl std::ops::Deref for CoreDmaJournal {
    type Target = [DmaWrite];
    fn deref(&self) -> &Self::Target { &self.events }
}
impl<'a> IntoIterator for &'a CoreDmaJournal {
    type Item = &'a DmaWrite;
    type IntoIter = std::slice::Iter<'a, DmaWrite>;
    fn into_iter(self) -> Self::IntoIter { self.events.iter() }
}
impl IntoIterator for CoreDmaJournal {
    type Item = DmaWrite;
    type IntoIter = std::vec::IntoIter<DmaWrite>;
    #[crate::grows_stack]
    fn into_iter(self) -> Self::IntoIter { self.events.into_iter() }
}
impl FromIterator<DmaWrite> for CoreDmaJournal {
    fn from_iter<T: IntoIterator<Item = DmaWrite>>(events: T) -> Self {
        let mut journal = Self::default();
        journal.extend(events);
        journal
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CoreInductionArena {
    identity: u64,
    definition: usize,
}
impl CoreInductionArena {
    #[crate::grows_stack]
    fn new(definition: &FnDef) -> Self {
        Self { identity: next_core_journal_identity(), definition: definition as *const FnDef as usize }
    }
}

#[cfg(test)]
mod core_journal_identity_tests {
    use super::*;

    #[test]
    fn scoped_capture_requires_actual_graph_and_actual_immutable_prefix() {
        let mut graph = SemGraph::new();
        let reach = graph.bool_const(true);
        let address = graph.bv_const(64, 17);
        let byte = graph.bv_const(8, 42);
        let mut memory = DmaMem::default();
        memory.store(&mut graph, reach, address, byte, 8).unwrap();
        let capture = CoreLoopMemoryBinding::capture(&graph, &memory);
        capture.validate(&graph, &memory.clone()).unwrap();
        assert!(capture.validate(&graph.clone(), &memory).is_err());
        let mut first = memory.clone();
        let mut second = memory.clone();
        first.store(&mut graph, reach, address, byte, 8).unwrap();
        second.store(&mut graph, reach, address, byte, 8).unwrap();
        // Equivalent event VALUES do not counterfeit the actual append.
        assert_eq!(format!("{:?}", &*first.writes), format!("{:?}", &*second.writes));
        let first_capture = CoreLoopMemoryBinding::capture(&graph, &first);
        assert!(first_capture.validate(&graph, &second).is_err());
    }

    #[test]
    fn local_induction_definition_cannot_be_read_in_normal_world() {
        let mut graph = SemGraph::new();
        let zero = graph.bv_const(64, 0);
        let one = graph.bv_const(64, 1);
        let key = graph.bv_const(32, 1);
        let mut memory = DmaMem::default();
        memory.writes.push(DmaWrite::CoreInductionPrefix {
            arena: next_core_journal_identity(),
            domain: loop_prefix::RawCorePrefixDomain { base: zero, start: zero,
                end: one, watched_address: zero, key, object: None },
            through: one, key_mode: loop_prefix::PrefixKeyMode::Rotating,
        });
        let error = memory.read_byte(&mut graph, &mut UfRegistry::new(0), zero)
            .expect_err("a defining IH event is not runtime memory authority");
        assert!(error.contains("escaped its private proof arena"), "{error}");
    }
}

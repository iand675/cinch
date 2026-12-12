//! Instantiation objects (design/interface-checking.md section 4.9).
//!
//! A package object defines its polymorphic units only at the class vectors
//! its own code uses. A consumer that calls one at another vector demands
//! the copy by its deterministic name (`text/util.total@O`) and links an
//! instantiation object that defines it: the copy made from the template
//! the package carries, with every other copy that copy calls, each with
//! weak-ODR linkage, so the linker keeps one definition however many
//! objects carry it. The consumer's own object only references the name,
//! so a package body edit replaces instantiation objects and never the
//! consumer's object at `local` or `module` lowering scope.
//!
//! An object is keyed by what its code depends on: the compiler, the base,
//! the target profile, the code generation settings, the demanded unit
//! and class vector, the templates it is built from and the contracts of
//! the packages it calls. It lives in the `instantiation` bucket of the
//! shared cache (`CINCH_SHARED_CACHE`), where every build with the same key
//! reuses it, and is built into a temporary directory and renamed into
//! place, so a reader sees a whole object or none.

use crate::core::{Core, FnDef, Program};
use crate::driver::DriverOptions;
use crate::repr::Class;
use crate::{Error, Result};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The bucket under the shared cache root.
pub const BUCKET: &str = "instantiation";

/// Version of an instantiation object's directory layout, in the key.
const FORMAT: u32 = 1;

/// The object file in an instantiation directory.
const OBJECT: &str = "instantiation.o";

/// A polymorphic unit of a linked package at a class vector: what an
/// instantiation object is made for.
pub type Demand = (String, Vec<Class>);

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn note(message: &str) {
    if std::env::var_os("CINCH_DEBUG_INSTANTIATION").is_some() {
        eprintln!("cinch: instantiation: {message}");
    }
}

/// What a build instantiates from: its checked program without its own
/// modules (the base and the packages' declarations an instantiation
/// lowers against), the linked packages' templates, and the contracts of
/// the linked packages' modules.
pub struct Instantiator {
    pub source: Program,
    pub templates: Vec<FnDef>,
    pub template_ids: HashSet<String>,
    pub contracts: Vec<(String, String)>,
}

impl Instantiator {
    pub fn new(source: Program, templates: Vec<FnDef>, contracts: Vec<(String, String)>) -> Instantiator {
        let template_ids = templates.iter().map(|f| f.id.0.to_string()).collect();
        Instantiator { source, templates, template_ids, contracts }
    }

    /// Whether `unit` has a template to instantiate it from.
    pub fn has_template(&self, unit: &str) -> bool {
        self.template_ids.contains(unit)
    }

    /// The units an instantiation object defines: the copies of the
    /// templates its root reaches (`unit@classes`, and their value
    /// specialisations and workers).
    pub fn defines(&self, symbol: &str) -> bool {
        let owner = symbol.strip_suffix("#tail").unwrap_or(symbol);
        owner.split_once('@').is_some_and(|(base, _)| self.template_ids.contains(base))
    }

    /// The templates `unit` reaches through the units its body names, in
    /// name order: what its copies are made from.
    fn closure(&self, unit: &str) -> Vec<&FnDef> {
        let by_id: std::collections::HashMap<&str, &FnDef> =
            self.templates.iter().map(|f| (&*f.id.0, f)).collect();
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut work = vec![unit];
        while let Some(name) = work.pop() {
            let Some(f) = by_id.get(name) else { continue };
            if !seen.insert(&*f.id.0) {
                continue;
            }
            let mut names = Vec::new();
            referenced_units(&f.body, &mut names);
            work.extend(names.into_iter().filter(|n| by_id.contains_key(n)));
        }
        seen.into_iter().map(|name| by_id[name]).collect()
    }

    /// The content key of the instantiation object for `demand`.
    pub fn key(&self, demand: &Demand, profile: &crate::core::TargetProfile, opts: &DriverOptions) -> String {
        let mut h = Sha256::new();
        let mut line = |text: String| {
            h.update((text.len() as u64).to_le_bytes());
            h.update(text.as_bytes());
        };
        line(format!("format={FORMAT}"));
        line(crate::base_artifact::COMPILER_IDENTITY.clone());
        line(crate::base_artifact::BASE_DIGEST.clone());
        line(format!("profile={profile:?}"));
        line(format!("opt_level={:?}\nsimplifier={:?}", opts.opt_level, opts.simplifier()));
        line(format!("unit={}\nclasses={}", demand.0, crate::repr::letters(&demand.1)));
        let closure = self.closure(&demand.0);
        let mut called: Vec<&str> = Vec::new();
        for template in &closure {
            let mut body = String::new();
            if let Some(encoded) = crate::ifaceopt::encode_core_with(&template.body, true) {
                encoded.write_canonical(&mut body);
            }
            line(format!(
                "template={}\ntparams={}\nparams={}\nresult={:?}\nctor={:?}\nfields={}\nbody={body}",
                template.id.0,
                template.repr.tparams,
                crate::repr::letters(&template.repr.params),
                template.repr.result,
                template.ctor,
                crate::repr::letters(&template.repr.fields),
            ));
            referenced_units(&template.body, &mut called);
        }
        // The contracts of the package modules the templates call into: a
        // callee's signature is part of the copy's code, its body is not.
        for (module, contract) in &self.contracts {
            let prefix = format!("{module}.");
            if called.iter().any(|name| name.starts_with(&prefix)) {
                line(format!("contract={module}={contract}"));
            }
        }
        let mut free: Vec<&str> = crate::base_artifact::KEY_FREE_VARIABLES.to_vec();
        free.extend(["CINCH_STORE", "CINCH_DEBUG_INSTANTIATION"]);
        for (k, v) in crate::base_artifact::keyed_environment(&free) {
            line(format!("env {k}={v}"));
        }
        crate::base_artifact::hex(h)
    }

    /// The instantiation object for `demand`, built on a miss.
    pub fn ensure(&self, demand: &Demand, profile: &crate::core::TargetProfile, opts: &DriverOptions) -> Result<PathBuf> {
        let key = self.key(demand, profile, opts);
        let name = crate::repr::spec_name(&demand.0, &demand.1);
        let Some(root) = crate::base_artifact::shared_cache_root() else {
            let dir = crate::driver::scratch_dir("instantiation")?.join(&key);
            note(&format!("shared cache off; building {name} ({key}) in {}", dir.display()));
            self.build(demand, profile, opts, &dir)?;
            return Ok(dir.join(OBJECT));
        };
        let bucket = root.join(BUCKET);
        let dir = bucket.join(&key);
        let object = dir.join(OBJECT);
        if object.is_file() && crate::driver::package_execution_path(&object).is_file() {
            note(&format!("hit {name} ({key})"));
            // Least recently used objects go first in `cache gc`.
            touch(&object);
            return Ok(object);
        }
        note(&format!("miss {name} ({key})"));
        let tmp = bucket.join(format!("{key}.{}.{}.tmp", std::process::id(), TMP_SEQ.fetch_add(1, Ordering::Relaxed)));
        if let Err(e) = self.build(demand, profile, opts, &tmp) {
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(e);
        }
        match std::fs::rename(&tmp, &dir) {
            Ok(()) => note(&format!("stored {name} ({key})")),
            Err(_) if object.is_file() => {
                note(&format!("another build stored {name} ({key}) first"));
                let _ = std::fs::remove_dir_all(&tmp);
            }
            Err(e) => {
                let _ = std::fs::remove_dir_all(&tmp);
                return Err(Error::plain(format!("{}: {e}", dir.display())));
            }
        }
        Ok(object)
    }

    fn build(&self, demand: &Demand, profile: &crate::core::TargetProfile, opts: &DriverOptions, dir: &Path) -> Result<()> {
        std::fs::create_dir_all(dir).map_err(|e| Error::plain(format!("{}: {e}", dir.display())))?;
        crate::driver::build_instantiation(self, demand, profile, opts, &dir.join(OBJECT))
    }
}

/// A private dictionary's static block must name a local closure. Give
/// polymorphic foreign slots a forwarding unit with the method's ABI. The
/// wrapper specializes with the dictionary and its call demands the actual
/// method from the linked object or an instantiation object. The method's
/// body stays on the far side of the lowering boundary.
pub(crate) fn bind_dictionary_slots(program: &mut Program, templates: &[FnDef]) {
    use crate::core::{GlobalId, LocalId};
    if templates.is_empty() { return; }
    let methods: std::collections::HashMap<_, _> = templates.iter()
        .map(|f| (f.id, f)).collect();
    let mut present: std::collections::HashSet<_> = program.fns.iter().map(|f| f.id).collect();
    for instance in &mut program.instances {
        if instance.tparams == 0 && instance.own.iter().all(|n| *n == 0) { continue; }
        for method in &mut instance.methods {
            if present.contains(method) { continue; }
            let Some(template) = methods.get(method) else { continue };
            let wrapper = GlobalId::new(format!("{}#dict-entry", method.0));
            if present.insert(wrapper) {
                let classes = (0..template.repr.tparams).map(|i| Class::Param(i as u16)).collect();
                let args = (0..template.params.len()).map(|i| Core::Var(LocalId(i))).collect();
                program.fns.push(FnDef {
                    id: wrapper,
                    params: template.params.clone(),
                    body: Core::App(Box::new(Core::Global(*method, classes)), args),
                    repr: template.repr.clone(),
                    prim: None,
                    ctor: None,
                    hints: template.hints,
                    meta: crate::core::FnMeta { pure: false, ..template.meta.clone() },
                });
            }
            *method = wrapper;
        }
    }
}

/// Every unit a body names: globals, constructors, lambdas and
/// dictionaries.
#[crate::grows_stack]
fn referenced_units<'a>(e: &'a Core, out: &mut Vec<&'a str>) {
    match e {
        Core::Global(g, _) | Core::Ctor(g, _) | Core::InstDict(g, _, _) => out.push(&g.0),
        Core::Lam { fn_id, .. } => out.push(&fn_id.0),
        Core::App(head, _) => referenced_units(head, out),
        _ => {}
    }
    for child in crate::core::child_slots_imm(e) {
        referenced_units(child, out);
    }
}

/// A cache hit is a use: `cache gc` evicts an instantiation object by the
/// modification time of its `instantiation.o`, the same convention the
/// base artifact's `published` record follows, so a hit refreshes it.
fn touch(path: &Path) {
    if let Ok(file) = std::fs::OpenOptions::new().write(true).open(path) {
        let _ = file.set_modified(std::time::SystemTime::now());
    }
}

/// Refresh the recorded objects' times. A build that reused its cached IR
/// linked them again, so they are as recently used as the build itself,
/// and a consumer-cache hit keeps them from ageing out of the cache.
pub fn touch_objects(objects: &[PathBuf]) {
    for object in objects {
        touch(object);
    }
}

/// The instantiation objects a build linked, beside its query cache entry,
/// so a build that reuses the cached IR links them again.
pub fn record_for_cache(cache: &Path, objects: &[PathBuf]) {
    let path = sidecar(cache);
    if objects.is_empty() {
        let _ = std::fs::remove_file(&path);
        return;
    }
    let text: String = objects.iter().map(|p| format!("{}\n", p.display())).collect();
    let _ = std::fs::write(&path, text);
}

/// The instantiation objects recorded beside a query cache entry, or
/// `None` when one of them is gone and the build must run again.
pub fn recorded_for_cache(cache: &Path) -> Option<Vec<PathBuf>> {
    let Ok(text) = std::fs::read_to_string(sidecar(cache)) else { return Some(Vec::new()) };
    let objects: Vec<PathBuf> = text.lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect();
    objects.iter().all(|p| p.is_file()).then_some(objects)
}

fn sidecar(cache: &Path) -> PathBuf {
    let mut name = cache.as_os_str().to_owned();
    name.push(".instantiations");
    PathBuf::from(name)
}

//! A relocated base has two inputs: base.o and build/package.cpk. The
//! producer's module list is in dependency order. No source discovery or
//! checker checkpoint participates in an installed build.
use super::{exported_fixity_table, import_package_interfaces, package_execution_path,
    package_object_modules, read_package_execution_shared, ImportedPackages, Package, PreludeSources};
use crate::base_artifact::{BaseArtifact, COMPILER_IDENTITY};
use crate::core::TargetProfile;
use crate::{Error, Result};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::LazyLock;

pub(super) struct InstalledBase {
    pub(super) package: Package,
    artifact: BaseArtifact,
    fingerprint: String,
    profile: String,
}

pub(super) fn requested() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("CINCH_BASE")?);
    if dir.file_name().is_some_and(|name| name == "base.o") {
        return Some(dir);
    }
    let object = dir.join("base.o");
    (object.is_file() || (!dir.join(crate::manifest::PACKAGE_MANIFEST).is_file()
        && package_execution_path(&object).is_file())).then_some(object)
}

/// Like the source package, the selected sysroot is fixed for this process.
/// Remember a failed selection too: a bad installation never picks up the
/// compiler's own prelude instead.
pub(super) fn selected() -> Result<Option<&'static InstalledBase>> {
    static BASE: LazyLock<std::result::Result<Option<InstalledBase>, String>> = LazyLock::new(|| {
        requested().map(InstalledBase::open).transpose().map_err(|e| e.to_string())
    });
    BASE.as_ref().map(Option::as_ref).map_err(|message| Error::plain(message.clone()))
}

pub(crate) fn is_installed() -> Result<bool> {
    selected().map(|base| base.is_some())
}

pub(crate) fn fingerprint() -> Option<&'static str> {
    selected().expect("base admission precedes cache selection").map(|base| base.fingerprint.as_str())
}

pub(super) fn artifact(profile: &TargetProfile) -> Result<BaseArtifact> {
    match selected()? {
        Some(base) => Ok(base.artifact.clone()),
        None => crate::base_artifact::ensure(profile),
    }
}

pub(super) fn from_artifact(artifact: &BaseArtifact) -> Result<InstalledBase> {
    InstalledBase::open(artifact.object.clone())
}

impl InstalledBase {
    fn open(object: PathBuf) -> Result<Self> {
        let cpk = package_execution_path(&object);
        let refuse = |message: &str| Error::plain(format!("{}: invalid installed base: {message}", cpk.display()));
        let modules = package_object_modules(&object)?;
        let abi = read_package_execution_shared(&object)?;
        let field = |key: &str| abi.get(key).and_then(serde_json::Value::as_str)
            .ok_or_else(|| refuse(&format!("missing {key}; rebuild with cinch base-artifact")));
        if field("base_compiler")? != COMPILER_IDENTITY.as_str() {
            return Err(refuse("built by another compiler; rebuild with cinch base-artifact"));
        }
        let mut package = Package::parse(field("base_manifest")?).map_err(|e| refuse(&e.to_string()))?;
        let mut declared: HashMap<_, _> = package.modules.drain(..).map(|m| (m.name.clone(), m)).collect();
        for name in &modules {
            let module = declared.remove(name).ok_or_else(|| refuse(&format!("unknown or repeated module {name}")))?;
            package.modules.push(module);
        }
        if package.modules.iter().filter(|m| m.facade).count() != 1 {
            return Err(refuse("expected one prelude facade"));
        }
        // The package includes the verified object digest, templates and
        // provenance. A body-only replacement must invalidate link reuse.
        let bytes = std::fs::read(&cpk).map_err(|e| refuse(&e.to_string()))?;
        let fingerprint = crate::interface::content_hash_bytes(&bytes);
        let dir = object.parent().ok_or_else(|| refuse("missing base directory"))?.to_owned();
        Ok(Self {
            package, fingerprint, profile: field("checking_profile")?.to_owned(),
            artifact: BaseArtifact { dir, object, modules },
        })
    }

    pub(super) fn check_inputs(&self, profile: &TargetProfile, order: &[String], adapters: &[crate::interface::WitAdapter]) -> Result<()> {
        if self.profile != super::checking_profile(profile) {
            return Err(Error::plain("the installed base was built for another target profile"));
        }
        if !adapters.is_empty() {
            return Err(Error::plain("WIT adapters cannot modify an installed prelude"));
        }
        if let Some(name) = order.iter().find(|name| self.artifact.modules.contains(name)) {
            return Err(Error::plain(format!("module {name} conflicts with the installed base")));
        }
        Ok(())
    }

    pub(super) fn import(&self, packages: &mut ImportedPackages, profile: &TargetProfile) -> Result<PreludeSources> {
        let mut imported = import_package_interfaces(std::slice::from_ref(&self.artifact.object), profile)?;
        let mut modules = Vec::with_capacity(self.package.modules.len());
        let mut tables = HashMap::with_capacity(self.package.modules.len());
        for home in &self.package.modules {
            let name = &home.name;
            let missing = || Error::plain(format!("installed base has no interface for {name}"));
            let iface = imported.ifaces.remove(name).ok_or_else(missing)?;
            tables.insert(name.clone(), exported_fixity_table(&iface)?);
            modules.push(imported.headers.remove(name).ok_or_else(missing)?);
            if packages.ifaces.insert(name.clone(), iface).is_some() {
                return Err(Error::plain(format!("a dependency also provides base module {name}")));
            }
        }
        packages.templates.extend(imported.templates);
        let facade = &self.package.modules[self.package.facade_index()].name;
        let base = tables[facade].clone();
        if std::env::var_os("CINCH_DEBUG_BASE_ARTIFACT").is_some() {
            eprintln!("cinch: base artifact: imported {} modules from {}", modules.len(), self.artifact.interfaces().display());
        }
        Ok(PreludeSources { modules, fixities: tables.clone(), exported_fixities: tables, base })
    }
}

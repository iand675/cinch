//! Native binding generation: exact linker symbols use the existing FFI.
//! Optional C++ shims handle scalar APIs, methods and class allocation.
mod build;
pub mod exports;
mod godot;
mod script;
use crate::{Error, Result};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::Path;

pub use build::{library_entry, library_files};

/// Read a bindings specification and the Godot script sources it names,
/// both relative to the specification's directory.
pub fn load(path: &Path) -> Result<Bindings> {
    let input = std::fs::read_to_string(path).map_err(|e| fail(e.to_string()))?;
    let mut spec: Bindings = serde_json::from_str(&input).map_err(|e| fail(e.to_string()))?;
    script::load_sources(&mut spec, path.parent().unwrap_or(Path::new(".")))?;
    Ok(spec)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bindings {
    pub module: String,
    #[serde(default)]
    pub header: String,
    #[serde(default)]
    pub imports: Vec<DirectImport>,
    #[serde(default)]
    pub opaque_types: Vec<String>,
    #[serde(default)]
    pub functions: Vec<Function>,
    #[serde(default)]
    pub classes: Vec<Class>,
    #[serde(default)]
    pub exports: Vec<exports::Function>,
    #[serde(default)]
    pub export_classes: Vec<exports::Class>,
    #[serde(default)]
    pub export_headers: Vec<String>,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub native_sources: Vec<String>,
    #[serde(default)]
    pub libraries: Vec<String>,
    #[serde(default)]
    pub godot: Option<exports::Godot>,
    #[serde(skip)]
    pub script_sources: std::collections::BTreeMap<String, String>,
}

/// An exact linker symbol and the full signature supported by native FFI.
/// No C++ code is generated for these entries.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DirectImport {
    pub name: String,
    pub symbol: String,
    pub signature: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Function {
    pub name: String,
    pub cpp: String,
    #[serde(default)]
    pub params: Vec<String>,
    pub result: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Class {
    pub name: String,
    pub cpp: String,
    pub constructor: String,
    pub destructor: String,
    #[serde(default)]
    pub params: Vec<String>,
    #[serde(default)]
    pub methods: Vec<Function>,
}

fn fail(message: impl Into<String>) -> Error {
    Error::plain(format!("C++ bindings: {}", message.into()))
}

fn identifier(s: &str, upper: bool) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(|c| {
        if upper {
            c.is_ascii_uppercase()
        } else {
            c.is_ascii_lowercase()
        }
    }) && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && crate::lexer::lex(s).ok().is_some_and(|tokens| {
            matches!(
                tokens.first().map(|t| &t.tok),
                Some(crate::lexer::Tok::VarId(_) | crate::lexer::Tok::ConId(_))
            )
        })
}

/// A module path as the surface spells it: lowercase segments separated by
/// `/` (`counter`, `host-api`, `native/math`), each one variable identifier.
fn module_path(path: &str) -> bool {
    !path.is_empty()
        && path.split('/').all(|segment| {
            segment.starts_with(|c: char| c.is_ascii_lowercase())
                && segment
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
                && crate::lexer::lex(segment).ok().is_some_and(|tokens| {
                    matches!(
                        tokens.first().map(|t| &t.tok),
                        Some(crate::lexer::Tok::VarId(text)) if text == segment
                    )
                })
        })
}

/// The C identifier stem a module path contributes to generated symbols.
fn symbol_stem(module: &str) -> String {
    module.replace(['/', '-'], "_")
}

/// The stem of the generated C and C++ files and of the built library.
fn file_stem(module: &str) -> String {
    module.replace('/', "_")
}

/// The allocator identity of a class's owned handles: the module path in
/// PascalCase, then the class (`host-api` and `Counter` give
/// `HostApiCounterHeap`).
fn heap_name(module: &str, class: &str) -> String {
    let mut name = String::new();
    for word in module.split(['/', '-']) {
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            name.push(first.to_ascii_uppercase());
            name.push_str(chars.as_str());
        }
    }
    format!("{name}{class}Heap")
}

/// A native function type: the parameters, then the effect row and the
/// result. Without parameters it is the computation `[E] T`.
fn function_type<P: AsRef<str>, E: AsRef<str>>(params: &[P], result: &str, effects: &[E]) -> String {
    let mut ty = String::new();
    for param in params {
        ty.push_str(param.as_ref());
        ty.push_str(" -> ");
    }
    if !effects.is_empty() {
        let row = effects.iter().map(AsRef::as_ref).collect::<Vec<_>>().join(", ");
        ty.push_str(&format!("[{row}] "));
    }
    ty.push_str(result);
    ty
}

/// The effect row of every generated native call.
const NATIVE_CALL: [&str; 2] = ["Foreign Cxx", "IO"];

// No arbitrary C++ expressions: templates can be given a qualified alias in
// the included header. This also keeps generated includes and symbols literal.
fn cpp_name(s: &str) -> bool {
    !s.is_empty()
        && s.split("::").all(|p| {
            let mut cs = p.chars();
            cs.next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && cs.all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

fn scalar(s: &str) -> Result<&'static str> {
    Ok(match s {
        "Unit" => "void",
        "I8" => "std::int8_t",
        "U8" => "std::uint8_t",
        "I16" => "std::int16_t",
        "U16" => "std::uint16_t",
        "I32" => "std::int32_t",
        "U32" => "std::uint32_t",
        "I64" => "std::int64_t",
        "U64" => "std::uint64_t",
        "F32" => "float",
        "F64" => "double",
        _ => {
            return Err(fail(format!(
                "unsupported boundary type `{s}`; use a fixed-width scalar"
            )))
        }
    })
}

fn arguments(params: &[String]) -> Result<(Vec<String>, Vec<String>)> {
    let mut declarations = Vec::new();
    let mut names = Vec::new();
    for (i, ty) in params.iter().enumerate() {
        if ty == "Unit" {
            return Err(fail(
                "Unit parameters must be elided (use an empty params array)",
            ));
        }
        declarations.push(format!("{} a{i}", scalar(ty)?));
        names.push(format!("a{i}"));
    }
    Ok((declarations, names))
}

fn validate_opaque_name(name: &str) -> Result<()> {
    if scalar(name).is_ok()
        || [
            "Owned",
            "Borrowed",
            "RawPtr",
            "Retained",
            "Out",
            "MaybeNull",
            "Int",
            "Nat",
            "Bool",
            "Type",
        ]
        .contains(&name)
    {
        return Err(fail(format!(
            "opaque name `{name}` shadows a boundary type"
        )));
    }
    Ok(())
}

fn direct_declaration(import: &DirectImport) -> Result<String> {
    if import.symbol.is_empty() || import.symbol.chars().any(char::is_control) {
        return Err(fail(
            "a direct import needs a nonempty linker symbol without control characters",
        ));
    }
    // The lexer uses the same quoted-string escapes as JSON. Keep symbol
    // identity literal, including decorated C++ names, quotes and backslashes.
    let symbol = serde_json::to_string(&import.symbol).map_err(|e| fail(e.to_string()))?;
    let decl = format!(
        "foreign import ccall {symbol} {}: {}\n",
        import.name, import.signature
    );
    let tokens = crate::layout::layout(crate::lexer::lex(&decl)?)?;
    let parsed = crate::parser::parse_module(&tokens, &crate::parser::FixityTable::default())?;
    // Parse the full native signature, but never allow it to introduce more
    // source declarations. ABI admissibility stays with the ordinary checker.
    match parsed.module.decls.as_slice() {
        [crate::ast::Decl::Foreign(f)]
            if f.name.text == import.name && f.symbol == import.symbol =>
        {
            Ok(decl)
        }
        _ => Err(fail(
            "a direct import signature must contain exactly one foreign declaration",
        )),
    }
}

/// Generate a native module and, when requested, a C++17 shim. Direct imports
/// preserve exact linker identities and native signatures. Only shim calls
/// catch exceptions; direct imports require a no-unwind contract.
#[crate::grows_stack]
pub fn generate(bindings: &Bindings) -> Result<(String, String)> {
    if !module_path(&bindings.module) {
        return Err(fail(
            "module must be a lowercase slash-separated Cinch module path",
        ));
    }
    let needs_cpp = !bindings.functions.is_empty() || !bindings.classes.is_empty();
    if (needs_cpp && bindings.header.is_empty())
        || bindings
            .header
            .chars()
            .any(|c| c.is_control() || c == '"' || c == '\\')
    {
        return Err(fail("invalid header path"));
    }
    if !needs_cpp
        && bindings.imports.is_empty()
        && bindings.exports.is_empty()
        && bindings.export_classes.is_empty()
    {
        return Err(fail("at least one import, function or class is required"));
    }
    let exported = exports::generate(bindings)?;
    let prefix = format!("cinch_cxx_{}", symbol_stem(&bindings.module));
    let mut names = BTreeSet::new();
    let mut register = |name: &str, upper: bool| -> Result<()> {
        if !identifier(name, upper) || !names.insert(name.to_string()) {
            return Err(fail(format!("invalid or duplicate Cinch name `{name}`")));
        }
        Ok(())
    };
    for import in &bindings.imports {
        register(&import.name, false)?;
    }
    for name in &bindings.opaque_types {
        validate_opaque_name(name)?;
        register(name, true)?;
    }
    for f in &bindings.functions {
        register(&f.name, false)?;
    }
    for c in &bindings.classes {
        validate_opaque_name(&c.name)?;
        register(&c.name, true)?;
        register(&c.constructor, false)?;
        register(&c.destructor, false)?;
        for m in &c.methods {
            register(&m.name, false)?;
        }
    }
    for (name, upper) in &exported.names {
        register(name, *upper)?;
    }
    // The generated file is the module named by its path: no header, every
    // declaration at column 1.
    let mut cinch = String::from(
        "-- Generated native bindings; direct imports use the declared ABI contract.\n",
    );
    if bindings.godot.is_some() {
        cinch.push_str("import data/string as godot-string\n");
    }
    if !names.is_empty() {
        cinch.push_str(&format!(
            "export {}\n",
            names.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }
    cinch.push_str(&exported.api);
    let mut cpp = format!("// Generated by cinch cxx. Do not let exceptions cross the C ABI.\n#include <cstdint>\n#include <exception>\n#include \"{}\"\n", bindings.header);
    if !needs_cpp {
        cpp.clear();
    }
    for name in &bindings.opaque_types {
        cinch.push_str(&format!("opaque type {name}: Type\n"));
    }
    for import in &bindings.imports {
        cinch.push_str(&direct_declaration(import)?);
    }
    let declare = |out: &mut String, name: &str, params: &[String], result: &str| {
        out.push_str(&format!(
            "foreign import ccall \"{prefix}_{name}\" {name}: {}\n",
            function_type(params, result, &NATIVE_CALL)
        ));
    };
    let wrapper = |out: &mut String, name: &str, result: &str, params: &[String], expr: &str| {
        out.push_str(&format!("extern \"C\" {result} {prefix}_{name}({}) noexcept {{\n  try {{ {expr}; }} catch (...) {{ std::terminate(); }}\n}}\n", params.join(", ")));
    };
    for f in &bindings.functions {
        if !cpp_name(&f.cpp) {
            return Err(fail("invalid qualified C++ function name"));
        }
        let (args, values) = arguments(&f.params)?;
        wrapper(
            &mut cpp,
            &f.name,
            scalar(&f.result)?,
            &args,
            &format!("return {}({})", f.cpp, values.join(", ")),
        );
        declare(&mut cinch, &f.name, &f.params, &f.result);
    }
    for c in &bindings.classes {
        if !cpp_name(&c.cpp) {
            return Err(fail("invalid qualified C++ class name"));
        }
        cinch.push_str(&format!("opaque type {}: Type\n", c.name));
        let owned = format!("Owned {} {}", heap_name(&bindings.module, &c.name), c.name);
        let (args, values) = arguments(&c.params)?;
        wrapper(
            &mut cpp,
            &c.constructor,
            "void*",
            &args,
            &format!("return new {}({})", c.cpp, values.join(", ")),
        );
        declare(&mut cinch, &c.constructor, &c.params, &owned);
        wrapper(
            &mut cpp,
            &c.destructor,
            "void",
            &["void* self".into()],
            &format!("delete static_cast<{}*>(self)", c.cpp),
        );
        declare(&mut cinch, &c.destructor, &[owned], "Unit");
        for m in &c.methods {
            // A method is a single member, never an expression or namespace.
            if !cpp_name(&m.cpp) || m.cpp.contains("::") {
                return Err(fail("invalid C++ member name"));
            }
            let (mut args, values) = arguments(&m.params)?;
            args.insert(0, "void* self".into());
            wrapper(
                &mut cpp,
                &m.name,
                scalar(&m.result)?,
                &args,
                &format!(
                    "return static_cast<{}*>(self)->{}({})",
                    c.cpp,
                    m.cpp,
                    values.join(", ")
                ),
            );
            let mut params = m.params.clone();
            params.insert(0, format!("Borrowed {}", c.name));
            declare(&mut cinch, &m.name, &params, &m.result);
        }
    }
    cpp.push_str(&exported.cpp);
    Ok((cinch, cpp))
}

#[crate::grows_stack]
pub fn cli(args: &[String]) -> i32 {
    if args.first().map(String::as_str) == Some("build") {
        return build::cli(&args[1..]);
    }

    let run = || -> Result<()> {
        if args.len() != 3 || args[1] != "--out-dir" {
            return Err(fail("usage: cinch cxx bindings.json --out-dir DIR"));
        }
        let spec = load(Path::new(&args[0]))?;
        let (cinch, cpp) = generate(&spec)?;
        let dir = Path::new(&args[2]);
        // The module path names its file, as for authored Cinch.
        let module_file = dir.join(format!("{}.cinch", spec.module));
        std::fs::create_dir_all(module_file.parent().unwrap()).map_err(|e| fail(e.to_string()))?;
        std::fs::write(module_file, cinch).map_err(|e| fail(e.to_string()))?;
        for (path, text) in exports::extra_files(&spec)? {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| fail(e.to_string()))?;
            std::fs::write(path, text).map_err(|e| fail(e.to_string()))?;
        }
        if !cpp.is_empty() {
            std::fs::write(
                dir.join(format!("{}.cpp", file_stem(&spec.module))),
                cpp,
            )
            .map_err(|e| fail(e.to_string()))?;
        }
        Ok(())
    };
    match run() {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            2
        }
    }
}

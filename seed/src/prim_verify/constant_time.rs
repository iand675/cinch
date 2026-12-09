//! Secret-independent LLVM control/address traces, not whole-CPU timing.
//!
//! The checked property quantifies over pairs of defined executions with equal
//! public arguments, public initial addresses and public layout. External loads
//! are secret; nonescaping initialized stack slots inherit all stored dependencies.
//! A monotone SSA certificate covers every reachable callee context, including
//! loop/recursive fixed points. Replay reparses the exact module, checks
//! ABI/layout/policy bindings, then independently checks each local inference
//! and every call edge. No functional LRAT receipt implies this result.
//!
//! Assumptions are explicit: LLVM preserves the checked control/address trace;
//! integer/vector register operations have operand-independent latency on the
//! selected target; the listed intrinsic ABI contracts have that same property.
//! Cache state, scheduling, speculation, power and whole-machine timing are not
//! modeled. Undefined/poison executions need separate well-definedness evidence.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub const SEMANTICS_ID: &str = "cinch-llvm-control-address-dependency@2";

#[derive(crate::StackClone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Type {
    Void,
    Int(u16),
    Pointer,
    Vector(usize, Box<Type>),
    Array(usize, Box<Type>),
    Struct(Vec<Type>),
}

#[derive(crate::StackClone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Abi {
    pub result: Type,
    pub params: Vec<Type>,
    pub convention: String,
}

/// An exact, caller-selected hardware/LLVM assumption, never inferred from a
/// convenient ordinary function name. Ordinary functions require actual bodies.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntrinsicAssumption {
    pub symbol: String,
    pub abi: Abi,
    pub contract: IntrinsicContract,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum IntrinsicContract {
    FixedLatencyRegisters,
    /// Every pointer/length argument is public. Memory contents remain secret.
    PublicMemoryTrace,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Policy {
    pub root: String,
    pub secret_params: Vec<bool>,
    pub target_triple: String,
    pub data_layout: String,
    pub intrinsics: Vec<IntrinsicAssumption>,
    pub fixed_latency_integer_vector_ops: bool,
    pub llvm_preserves_control_address_trace: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Context {
    pub function: String,
    pub secret_params: Vec<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Derivation {
    pub context: Context,
    pub secret_values: BTreeMap<String, bool>,
    pub secret_return: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Certificate {
    pub semantics_id: String,
    pub module_digest: String,
    pub policy_digest: String,
    pub abi_layout_digest: String,
    pub derivations: Vec<Derivation>,
}

#[derive(crate::StackClone, Debug)]
struct Operand {
    ty: Type,
    reg: Option<String>,
}

#[derive(crate::StackClone, Debug)]
enum Operation {
    Register,
    Select,
    Load { address: usize },
    Store { address: usize },
    Alloca,
    Address,
    Branch,
    Return,
    Call(String, Abi),
}

#[derive(crate::StackClone, Debug)]
struct Instruction {
    result: Option<(String, Type)>,
    operands: Vec<Operand>,
    operation: Operation,
    targets: Vec<String>,
    phi_edges: Vec<String>,
    block: String,
}

#[derive(crate::StackClone, Debug)]
struct Function {
    abi: Abi,
    params: Vec<String>,
    instructions: Vec<Instruction>,
    blocks: BTreeSet<String>,
    stack_loads: BTreeMap<String, Vec<Operand>>,
}

#[derive(crate::StackClone, Debug)]
struct Module {
    functions: BTreeMap<String, Function>,
    declarations: BTreeMap<String, Abi>,
    triple: String,
    layout: String,
}

#[crate::grows_stack]
fn digest(bytes: &[u8]) -> String {
    format!("sha256:{:x}", Sha256::digest(bytes))
}
fn json_digest(value: &impl Serialize) -> Result<String, String> {
    // Canonical recursively sorted JSON, shared with Cinch.Document.
    let canonical = serde_json::to_value(value).map_err(|e| e.to_string())?;
    Ok(digest(&serde_json::to_vec(&canonical).map_err(|e| e.to_string())?))
}

/// Classification is a policy, not a proof or a source annotation. Entries are
/// runtime source-value slots authenticated by `parameter_type`, not LLVM lanes
/// or diagnostic names. Register POD products use the same checked value layout;
/// boxed/polymorphic/indirect product ABIs fail closed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum InputPolicy { Public, Secret }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckedPolicy {
    pub inputs: Vec<InputPolicy>,
    pub target_triple: String,
    pub data_layout: String,
    pub intrinsics: Vec<IntrinsicAssumption>,
    pub fixed_latency_integer_vector_ops: bool,
    pub llvm_preserves_control_address_trace: bool,
}

/// This receipt binds checked source identity as well as the complete emitted
/// module and its transitive call closure. It does not assert functional
/// correctness, memory safety, definedness, or whole-CPU timing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckedCertificate {
    pub root: String,
    pub checked_body_digest: String,
    pub target_profile_digest: String,
    pub source_policy_digest: String,
    pub root_abi: Abi,
    pub llvm: Certificate,
}

struct CheckedBinding {
    root: String,
    body: String,
    profile: String,
    policy: String,
    abi: Abi,
}

fn source_abi(
    context: &crate::source_carriers::CheckedCoreAssertionContext<'_>,
    ty: &crate::types::Ty,
    llvm: &Type,
    value_layout: Option<u32>,
) -> Result<(), String> {
    use crate::types::{Scalar, Ty};
    let profile = context.target().ok_or("checked source has no target profile")?;
    let source = context.unifier().zonk(ty);
    if let Some(layout) = value_layout {
        match &source {
            Ty::Adt(identity, _) => { context.datatype(identity.as_str())?; }
            Ty::Tuple(_) => {}
            _ => return Err("unboxed ABI has no checked source product".into()),
        }
        let layout = context.program().value_layouts.get(layout as usize)
            .ok_or("checked source value layout is absent")?;
        if !matches!(layout.kind, crate::core::ValueLayoutKind::Struct { .. }) || layout.align > 16 {
            return Err("unsupported checked source product layout".into());
        }
        let expected = if layout.size <= 8 { Type::Int(64) }
            else if layout.size <= 16 { Type::Struct(vec![Type::Int(64), Type::Int(64)]) }
            else { return Err("indirect checked source products require an explicit sret policy".into()) };
        return if *llvm == expected { Ok(()) } else { Err("checked product/emitted ABI mismatch".into()) };
    }
    let matches = match source {
        Ty::Prim(scalar) if !matches!(scalar, Scalar::F32 | Scalar::F64) => {
            let bits = scalar.width_for(profile.word_size) as u16;
            *llvm == Type::Int(bits) || (bits < 64 && *llvm == Type::Int(64))
        }
        Ty::Bool => matches!(llvm, Type::Int(1 | 8 | 64)),
        Ty::Unit => matches!(llvm, Type::Void | Type::Int(64)),
        Ty::Bytes | Ty::Ptr { .. } => matches!(llvm, Type::Pointer | Type::Int(64)),
        _ => false,
    };
    if matches { Ok(()) } else { Err("unsupported checked source/emitted ABI layout".into()) }
}

fn emit_checked(
    context: &crate::source_carriers::CheckedCoreAssertionContext<'_>,
    root: &crate::core::GlobalId,
    schema: &CheckedPolicy,
) -> Result<(String, Policy, CheckedBinding), String> {
    let definition = context.definition(root)?;
    let scheme = context.scheme(root)?;
    let profile = context.target().ok_or("checked source has no target profile")?;
    if profile.triple != schema.target_triple {
        return Err("checked source target/policy mismatch".into());
    }
    if definition.arity() != schema.inputs.len() {
        return Err("checked source input policy arity mismatch".into());
    }
    // Library inspection uses the production lowering, including wide edges,
    // wrappers and selected primitive bodies. Unlike executable emission it
    // retains an uncalled library root and emits its real dependency closure.
    // Never clone/change Program roots, substitute a spec, or decode a body.
    let module = root.0.rsplit_once('.').ok_or("source root has no module")?.0;
    let ir = crate::codegen::emit_library_ir_for_modules(
        profile, context.program(), &[module.to_owned()],
    ).map_err(|error| error.to_string())?;
    let parsed = parse_module(&ir, &root.0)?;
    let function = parsed.functions.get(root.0.as_str()).ok_or("missing emitted checked root")?;
    if function.abi.params.len() != definition.arity() {
        return Err("checked source/emitted parameter mapping mismatch".into());
    }
    let mut secret_params = Vec::with_capacity(definition.arity());
    for (slot, (ty, input)) in function.abi.params.iter().zip(&schema.inputs).enumerate() {
        source_abi(context, context.parameter_type(root, slot)?, ty,
            definition.repr.value_params.get(slot).copied().flatten())?;
        secret_params.push(*input == InputPolicy::Secret);
    }
    source_abi(context, context.return_type(root)?, &function.abi.result, definition.repr.value_result)?;
    let policy = Policy {
        root: root.0.to_string(), secret_params,
        target_triple: schema.target_triple.clone(), data_layout: schema.data_layout.clone(),
        intrinsics: schema.intrinsics.clone(),
        fixed_latency_integer_vector_ops: schema.fixed_latency_integer_vector_ops,
        llvm_preserves_control_address_trace: schema.llvm_preserves_control_address_trace,
    };
    bindings(&parsed, &policy)?;
    let binding = CheckedBinding {
        root: root.0.to_string(),
        // Debug here hashes compiler-owned objects; it is not an executable
        // source codec or authority supplied by the caller.
        body: digest(format!("{definition:?}\n{scheme:?}").as_bytes()),
        profile: digest(format!("{profile:?}").as_bytes()),
        policy: json_digest(schema)?,
        abi: function.abi.clone(),
    };
    Ok((ir, policy, binding))
}

/// Emit the SAME immutable checked program at its checked profile, certify the
/// exact root closure, and independently replay every dependency inference.
pub fn certify_checked(
    context: &crate::source_carriers::CheckedCoreAssertionContext<'_>,
    root: &crate::core::GlobalId,
    schema: &CheckedPolicy,
) -> Result<CheckedCertificate, String> {
    let (ir, policy, binding) = emit_checked(context, root, schema)?;
    let llvm = certify(&ir, &policy)?;
    // `certify` always invokes the independent replay before returning.
    Ok(CheckedCertificate {
        root: binding.root, checked_body_digest: binding.body,
        target_profile_digest: binding.profile, source_policy_digest: binding.policy,
        root_abi: binding.abi, llvm,
    })
}

/// Replay against fresh production emission from borrowed checked authority.
/// No caller-provided IR/string can stand in for the checked source program.
pub fn verify_checked_certificate(
    context: &crate::source_carriers::CheckedCoreAssertionContext<'_>,
    root: &crate::core::GlobalId,
    schema: &CheckedPolicy,
    certificate: &CheckedCertificate,
) -> Result<(), String> {
    let (ir, policy, binding) = emit_checked(context, root, schema)?;
    if certificate.root != binding.root
        || certificate.checked_body_digest != binding.body
        || certificate.target_profile_digest != binding.profile
        || certificate.source_policy_digest != binding.policy
        || certificate.root_abi != binding.abi {
        return Err("checked constant-time source/policy/target/ABI binding mismatch".into());
    }
    verify_certificate(&ir, &policy, &certificate.llvm)
}

// A small LLVM lexer, not a source-pattern recognizer. Quoted identifiers are
// atomic; punctuation remains tokens; unsupported lexical forms fail closed.
fn tokens(text: &str) -> Result<Vec<String>, String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_whitespace() { i += 1; continue; }
        if bytes[i] == b';' { break; }
        let start = i;
        if matches!(bytes[i], b'%' | b'@') { i += 1; }
        if i < bytes.len() && bytes[i] == b'"' {
            i += 1;
            while i < bytes.len() && bytes[i] != b'"' {
                if bytes[i] == b'\\' { return Err("escaped LLVM identifiers are unsupported".into()); }
                i += 1;
            }
            if i == bytes.len() { return Err("unterminated LLVM identifier".into()); }
            i += 1;
        } else if i == start && b"()[]{},=<>:*".contains(&bytes[i]) {
            i += 1;
        } else {
            while i < bytes.len() && !bytes[i].is_ascii_whitespace()
                && !b"()[]{},=<>:*;".contains(&bytes[i]) { i += 1; }
            if i == start { return Err("unsupported LLVM token".into()); }
        }
        out.push(text[start..i].to_owned());
    }
    Ok(out)
}

fn symbol(token: &str, prefix: char) -> Result<String, String> {
    let name = token.strip_prefix(prefix).ok_or("expected LLVM identifier")?;
    Ok(name.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(name).to_owned())
}

fn expect(ts: &[String], index: &mut usize, token: &str) -> Result<(), String> {
    if ts.get(*index).map(String::as_str) != Some(token) { return Err(format!("expected LLVM token {token}")); }
    *index += 1;
    Ok(())
}

#[crate::grows_stack]
fn parse_type(ts: &[String], i: &mut usize) -> Result<Type, String> {
    let token = ts.get(*i).ok_or("missing LLVM type")?.as_str();
    *i += 1;
    match token {
        "void" => Ok(Type::Void),
        "ptr" => Ok(Type::Pointer),
        "<" | "[" => {
            let count: usize = ts.get(*i).ok_or("missing vector/array count")?.parse().map_err(|_| "nonconstant/scalable vector")?;
            if count == 0 { return Err("empty vector/array unsupported".into()); }
            *i += 1;
            expect(ts, i, "x")?;
            let element = parse_type(ts, i)?;
            expect(ts, i, if token == "<" { ">" } else { "]" })?;
            if token == "<" { Ok(Type::Vector(count, Box::new(element))) }
            else { Ok(Type::Array(count, Box::new(element))) }
        }
        "{" => {
            let mut fields = Vec::new();
            while ts.get(*i).map(String::as_str) != Some("}") {
                fields.push(parse_type(ts, i)?);
                if ts.get(*i).map(String::as_str) != Some(",") { break; }
                *i += 1;
            }
            expect(ts, i, "}")?;
            Ok(Type::Struct(fields))
        }
        _ if token.starts_with('i') => {
            let width: u16 = token[1..].parse().map_err(|_| "invalid LLVM integer type")?;
            if width == 0 || width > 128 { return Err("unsupported integer width".into()); }
            Ok(Type::Int(width))
        }
        _ => Err(format!("unsupported LLVM type {token}")),
    }
}

#[crate::grows_stack]
fn parse_value(ts: &[String], i: &mut usize, ty: Type) -> Result<Operand, String> {
    let token = ts.get(*i).ok_or("missing LLVM operand")?;
    if token.starts_with('%') {
        *i += 1;
        return Ok(Operand { ty, reg: Some(symbol(token, '%')?) });
    }
    if token == "<" {
        let Type::Vector(count, element) = &ty else { return Err("vector constant type mismatch".into()); };
        *i += 1;
        for element_index in 0..*count {
            let actual = parse_type(ts, i)?;
            if actual != **element { return Err("vector constant element type mismatch".into()); }
            let value = parse_value(ts, i, actual)?;
            if value.reg.is_some() { return Err("nonconstant vector literal".into()); }
            if element_index + 1 != *count { expect(ts, i, ",")?; }
        }
        expect(ts, i, ">")?;
    } else {
        let valid = match token.as_str() {
            "zeroinitializer" | "poison" | "undef" => ty != Type::Void,
            "true" | "false" => ty == Type::Int(1),
            "null" => ty == Type::Pointer,
            _ => matches!(ty, Type::Int(_)) && (token.parse::<i128>().is_ok() || token.parse::<u128>().is_ok()),
        };
        if !valid { return Err(format!("unsupported or mistyped constant {token}")); }
        *i += 1;
    }
    Ok(Operand { ty, reg: None })
}

fn typed_value(ts: &[String], i: &mut usize) -> Result<Operand, String> {
    let ty = parse_type(ts, i)?;
    value_attributes(ts, i)?;
    parse_value(ts, i, ty)
}

fn integer_register_type(ty: &Type) -> bool {
    matches!(ty, Type::Int(_)) || matches!(ty, Type::Vector(_, element) if matches!(**element, Type::Int(_)))
}

fn integer_cast_widths(from: &Type, to: &Type) -> Option<(u16, u16)> {
    match (from, to) {
        (Type::Int(a), Type::Int(b)) => Some((*a, *b)),
        (Type::Vector(n, a), Type::Vector(m, b)) if n == m => {
            match (&**a, &**b) { (Type::Int(a), Type::Int(b)) => Some((*a, *b)), _ => None }
        }
        _ => None,
    }
}

fn aggregate_element(aggregate: &Type, indices: &[usize]) -> Result<Type, String> {
    let mut ty = aggregate;
    for index in indices {
        ty = match ty {
            Type::Struct(fields) => fields.get(*index).ok_or("aggregate field out of range")?,
            Type::Array(count, element) if index < count => element,
            _ => return Err("invalid aggregate path".into()),
        };
    }
    Ok(ty.clone())
}

fn parse_instruction(line: &str, block: &str) -> Result<Instruction, String> {
    let ts = tokens(line)?;
    let mut i = 0;
    let result = if ts.get(1).map(String::as_str) == Some("=") {
        let name = symbol(&ts[0], '%')?;
        i = 2;
        Some(name)
    } else { None };
    if ts.get(i).is_some_and(|s| matches!(s.as_str(), "tail" | "musttail" | "notail")) { i += 1; }
    let opcode = ts.get(i).ok_or("missing LLVM instruction")?.as_str();
    i += 1;
    let mut operands = Vec::new();
    let mut targets = Vec::new();
    let mut phi_edges = Vec::new();
    let mut operation = Operation::Register;
    let output_type;
    match opcode {
        "add" | "sub" | "mul" | "and" | "or" | "xor" | "shl" | "lshr" | "ashr" => {
            while ts.get(i).is_some_and(|s| matches!(s.as_str(), "nuw" | "nsw" | "exact")) { i += 1; }
            let ty = parse_type(&ts, &mut i)?;
            if !integer_register_type(&ty) { return Err("noninteger register operation".into()); }
            operands.push(parse_value(&ts, &mut i, ty.clone())?);
            expect(&ts, &mut i, ",")?;
            operands.push(parse_value(&ts, &mut i, ty.clone())?);
            output_type = ty;
        }
        "icmp" => {
            let predicate = ts.get(i).ok_or("missing comparison predicate")?;
            if !["eq", "ne", "ugt", "uge", "ult", "ule", "sgt", "sge", "slt", "sle"].contains(&predicate.as_str()) { return Err("unsupported comparison".into()); }
            i += 1;
            let ty = parse_type(&ts, &mut i)?;
            if !integer_register_type(&ty) && ty != Type::Pointer { return Err("unsupported comparison type".into()); }
            operands.push(parse_value(&ts, &mut i, ty.clone())?);
            expect(&ts, &mut i, ",")?;
            operands.push(parse_value(&ts, &mut i, ty.clone())?);
            output_type = match ty { Type::Vector(n, _) => Type::Vector(n, Box::new(Type::Int(1))), _ => Type::Int(1) };
        }
        "trunc" | "zext" | "sext" | "bitcast" | "ptrtoint" | "inttoptr" => {
            operands.push(typed_value(&ts, &mut i)?);
            expect(&ts, &mut i, "to")?;
            output_type = parse_type(&ts, &mut i)?;
            let from = &operands[0].ty;
            let valid = match opcode {
                "trunc" => integer_cast_widths(from, &output_type).is_some_and(|(a, b)| a > b),
                "zext" | "sext" => integer_cast_widths(from, &output_type).is_some_and(|(a, b)| a < b),
                "ptrtoint" => *from == Type::Pointer && matches!(output_type, Type::Int(_)),
                "inttoptr" => matches!(from, Type::Int(_)) && output_type == Type::Pointer,
                "bitcast" => type_bits(from) == type_bits(&output_type) && type_bits(from).is_some(),
                _ => false,
            };
            if !valid { return Err("invalid LLVM cast".into()); }
        }
        "select" => {
            operands.push(typed_value(&ts, &mut i)?);
            expect(&ts, &mut i, ",")?;
            operands.push(typed_value(&ts, &mut i)?);
            expect(&ts, &mut i, ",")?;
            operands.push(typed_value(&ts, &mut i)?);
            let condition_valid = operands[0].ty == Type::Int(1)
                || matches!((&operands[0].ty, &operands[1].ty), (Type::Vector(n, condition), Type::Vector(m, _)) if n == m && **condition == Type::Int(1));
            if operands[1].ty != operands[2].ty || !condition_valid { return Err("unsupported select types".into()); }
            output_type = operands[1].ty.clone();
            operation = Operation::Select;
        }
        "insertelement" | "extractelement" | "shufflevector" => {
            operands.push(typed_value(&ts, &mut i)?);
            expect(&ts, &mut i, ",")?;
            operands.push(typed_value(&ts, &mut i)?);
            let Type::Vector(count, element) = operands[0].ty.clone() else { return Err("nonvector SIMD operand".into()); };
            if opcode != "extractelement" {
                expect(&ts, &mut i, ",")?;
                operands.push(typed_value(&ts, &mut i)?);
            }
            output_type = match opcode {
                "extractelement" if matches!(operands[1].ty, Type::Int(_)) => *element,
                "insertelement" if operands[1].ty == *element && matches!(operands[2].ty, Type::Int(_)) => Type::Vector(count, element),
                "shufflevector" if operands[1].ty == operands[0].ty => {
                    let Type::Vector(n, mask) = operands[2].ty.clone() else { return Err("invalid shuffle mask".into()); };
                    if *mask != Type::Int(32) || operands[2].reg.is_some() { return Err("nonconstant shuffle mask".into()); }
                    Type::Vector(n, element)
                }
                _ => return Err("invalid vector operation types".into()),
            };
        }
        "insertvalue" | "extractvalue" => {
            operands.push(typed_value(&ts, &mut i)?);
            if opcode == "insertvalue" {
                expect(&ts, &mut i, ",")?;
                operands.push(typed_value(&ts, &mut i)?);
            }
            let mut indices = Vec::new();
            while ts.get(i).map(String::as_str) == Some(",") {
                i += 1;
                indices.push(ts.get(i).ok_or("missing aggregate index")?.parse::<usize>().map_err(|_| "nonconstant aggregate index")?);
                i += 1;
            }
            if indices.is_empty() { return Err("missing aggregate path".into()); }
            let element = aggregate_element(&operands[0].ty, &indices)?;
            if opcode == "insertvalue" {
                if operands[1].ty != element { return Err("insertvalue element type mismatch".into()); }
                output_type = operands[0].ty.clone();
            } else { output_type = element; }
        }
        "load" => {
            output_type = parse_type(&ts, &mut i)?;
            expect(&ts, &mut i, ",")?;
            operands.push(typed_value(&ts, &mut i)?);
            if operands[0].ty != Type::Pointer { return Err("load requires pointer".into()); }
            operation = Operation::Load { address: 0 };
            parse_alignment(&ts, &mut i)?;
        }
        "store" => {
            operands.push(typed_value(&ts, &mut i)?);
            expect(&ts, &mut i, ",")?;
            operands.push(typed_value(&ts, &mut i)?);
            if operands[1].ty != Type::Pointer { return Err("store requires pointer".into()); }
            operation = Operation::Store { address: 1 };
            output_type = Type::Void;
            parse_alignment(&ts, &mut i)?;
        }
        "getelementptr" => {
            if ts.get(i).map(String::as_str) == Some("inbounds") { i += 1; }
            let _element = parse_type(&ts, &mut i)?;
            expect(&ts, &mut i, ",")?;
            operands.push(typed_value(&ts, &mut i)?);
            if operands[0].ty != Type::Pointer { return Err("GEP requires pointer".into()); }
            while ts.get(i).map(String::as_str) == Some(",") {
                i += 1;
                let value = typed_value(&ts, &mut i)?;
                if !matches!(value.ty, Type::Int(_)) { return Err("GEP index requires integer".into()); }
                operands.push(value);
            }
            output_type = Type::Pointer;
            operation = Operation::Address;
        }
        "alloca" => {
            let _element = parse_type(&ts, &mut i)?;
            if ts.get(i).map(String::as_str) == Some(",") && ts.get(i + 1).map(String::as_str) != Some("align") {
                i += 1;
                operands.push(typed_value(&ts, &mut i)?);
                if !matches!(operands[0].ty, Type::Int(_)) { return Err("alloca count requires integer".into()); }
            }
            parse_alignment(&ts, &mut i)?;
            output_type = Type::Pointer;
            operation = Operation::Alloca;
        }
        "freeze" => {
            let operand = typed_value(&ts, &mut i)?;
            output_type = operand.ty.clone();
            operands.push(operand);
        }
        "br" => {
            if ts.get(i).map(String::as_str) == Some("label") {
                i += 1;
                targets.push(symbol(ts.get(i).ok_or("missing branch target")?, '%')?);
                i += 1;
            } else {
                operands.push(typed_value(&ts, &mut i)?);
                if operands[0].ty != Type::Int(1) { return Err("branch condition requires i1".into()); }
                for _ in 0..2 {
                    expect(&ts, &mut i, ",")?;
                    expect(&ts, &mut i, "label")?;
                    targets.push(symbol(ts.get(i).ok_or("missing branch target")?, '%')?);
                    i += 1;
                }
            }
            output_type = Type::Void;
            operation = Operation::Branch;
        }
        "phi" => {
            output_type = parse_type(&ts, &mut i)?;
            loop {
                expect(&ts, &mut i, "[")?;
                operands.push(parse_value(&ts, &mut i, output_type.clone())?);
                expect(&ts, &mut i, ",")?;
                phi_edges.push(symbol(ts.get(i).ok_or("missing phi predecessor")?, '%')?);
                i += 1;
                expect(&ts, &mut i, "]")?;
                if ts.get(i).map(String::as_str) != Some(",") { break; }
                i += 1;
            }
        }
        "ret" => {
            output_type = Type::Void;
            if ts.get(i).map(String::as_str) == Some("void") { i += 1; }
            else { operands.push(typed_value(&ts, &mut i)?); }
            operation = Operation::Return;
        }
        "call" => {
            let convention = parse_convention(&ts, &mut i);
            output_type = parse_type(&ts, &mut i)?;
            let callee = symbol(ts.get(i).ok_or("missing direct callee")?, '@')?;
            i += 1;
            expect(&ts, &mut i, "(")?;
            while ts.get(i).map(String::as_str) != Some(")") {
                operands.push(typed_value(&ts, &mut i)?);
                if ts.get(i).map(String::as_str) != Some(",") { break; }
                i += 1;
            }
            expect(&ts, &mut i, ")")?;
            operation = Operation::Call(callee, Abi { result: output_type.clone(), params: operands.iter().map(|v| v.ty.clone()).collect(), convention });
        }
        _ => return Err(format!("unsupported LLVM instruction {opcode}")),
    }
    // These standard metadata attachments constrain values/optimization but
    // introduce no instruction or trace event. All other suffixes fail closed.
    while ts.get(i).map(String::as_str) == Some(",")
        && ts.get(i + 1).is_some_and(|token| matches!(token.as_str(), "!range" | "!tbaa" | "!alias.scope" | "!noalias" | "!llvm.loop")) {
        i += 2;
        if !ts.get(i).is_some_and(|token| token.strip_prefix('!').is_some_and(|n| n.parse::<u64>().is_ok())) {
            return Err("invalid LLVM metadata reference".into());
        }
        i += 1;
    }
    if i != ts.len() { return Err(format!("unsupported LLVM instruction suffix {:?}", &ts[i..])); }
    if (result.is_some() && output_type == Type::Void)
        || (result.is_none() && output_type != Type::Void && !matches!(operation, Operation::Call(_, _))) {
        return Err("LLVM result/void mismatch".into());
    }
    Ok(Instruction { result: result.map(|r| (r, output_type)), operands, operation, targets, phi_edges, block: block.to_owned() })
}

#[crate::grows_stack]
fn type_bits(ty: &Type) -> Option<usize> {
    match ty {
        Type::Int(n) => Some(usize::from(*n)),
        Type::Vector(n, element) => n.checked_mul(type_bits(element)?),
        _ => None,
    }
}
fn parse_alignment(ts: &[String], i: &mut usize) -> Result<(), String> {
    if ts.get(*i).map(String::as_str) == Some(",") {
        *i += 1;
        expect(ts, i, "align")?;
        let align: usize = ts.get(*i).ok_or("missing alignment")?.parse().map_err(|_| "invalid alignment")?;
        if !align.is_power_of_two() { return Err("invalid alignment".into()); }
        *i += 1;
    }
    Ok(())
}
fn parse_convention(ts: &[String], i: &mut usize) -> String {
    if ts.get(*i).is_some_and(|s| matches!(s.as_str(), "ccc" | "fastcc" | "coldcc")) {
        let convention = ts[*i].clone();
        *i += 1;
        convention
    } else { "ccc".into() }
}

fn value_attributes(ts: &[String], i: &mut usize) -> Result<(), String> {
    loop {
        if ts.get(*i).is_some_and(|token| matches!(token.as_str(), "noundef" | "nonnull" | "noalias" | "nocapture" | "readonly" | "writeonly")) { *i += 1; }
        else if ts.get(*i).map(String::as_str) == Some("align") {
            *i += 1;
            let alignment = ts.get(*i).ok_or("missing ABI alignment")?.parse::<u64>().map_err(|_| "invalid ABI alignment")?;
            if !alignment.is_power_of_two() { return Err("invalid ABI alignment".into()); }
            *i += 1;
        } else if ts.get(*i).is_some_and(|token| matches!(token.as_str(), "dereferenceable" | "dereferenceable_or_null")) {
            *i += 1;
            expect(ts, i, "(")?;
            ts.get(*i).ok_or("missing ABI byte extent")?.parse::<u64>().map_err(|_| "invalid ABI byte extent")?;
            *i += 1;
            expect(ts, i, ")")?;
        } else if ts.get(*i).map(String::as_str) == Some("range") {
            *i += 1;
            expect(ts, i, "(")?;
            let ty = parse_type(ts, i)?;
            if !matches!(ty, Type::Int(_)) { return Err("noninteger range attribute".into()); }
            parse_value(ts, i, ty.clone())?;
            expect(ts, i, ",")?;
            parse_value(ts, i, ty)?;
            expect(ts, i, ")")?;
        } else { break; }
    }
    Ok(())
}

fn function_header(line: &str) -> Result<(String, Abi, Vec<String>), String> {
    let ts = tokens(line)?;
    let mut i = 1;
    while ts.get(i).is_some_and(|s| matches!(s.as_str(), "internal" | "private" | "dso_local" | "linkonce_odr" | "hidden")) { i += 1; }
    let convention = parse_convention(&ts, &mut i);
    value_attributes(&ts, &mut i)?;
    let result = parse_type(&ts, &mut i)?;
    let name = symbol(ts.get(i).ok_or("missing function name")?, '@')?;
    i += 1;
    expect(&ts, &mut i, "(")?;
    let mut params = Vec::new();
    let mut names = Vec::new();
    while ts.get(i).map(String::as_str) != Some(")") {
        params.push(parse_type(&ts, &mut i)?);
        value_attributes(&ts, &mut i)?;
        if ts.get(i).is_some_and(|s| s.starts_with('%')) {
            names.push(symbol(&ts[i], '%')?);
            i += 1;
        } else {
            names.push(names.len().to_string());
        }
        if ts.get(i).map(String::as_str) != Some(",") { break; }
        i += 1;
    }
    expect(&ts, &mut i, ")")?;
    while ts.get(i).is_some_and(|s| matches!(s.as_str(), "unnamed_addr" | "local_unnamed_addr" | "nounwind" | "readnone" | "readonly" | "willreturn" | "nosync" | "nofree") || s.starts_with('#')) { i += 1; }
    if ts.get(i).map(String::as_str) == Some("{") { i += 1; }
    if i != ts.len() { return Err("unsupported function ABI/attributes".into()); }
    Ok((name, Abi { result, params, convention }, names))
}

fn parse_module(ir: &str, root: &str) -> Result<Module, String> {
    let mut raw_functions = BTreeMap::new();
    let mut raw_declarations = BTreeMap::new();
    let mut module = Module { functions: BTreeMap::new(), declarations: BTreeMap::new(), triple: String::new(), layout: String::new() };
    let mut lines = ir.lines();
    while let Some(raw) = lines.next() {
        let line = raw.split(';').next().unwrap_or("").trim();
        if line.is_empty() { continue; }
        if line.starts_with("target triple = ") || line.starts_with("target datalayout = ") {
            let value = line.split_once('=').unwrap().1.trim().strip_prefix('"').and_then(|s| s.strip_suffix('"')).ok_or("invalid target/layout")?.to_owned();
            let target = if line.starts_with("target triple") { &mut module.triple } else { &mut module.layout };
            if !target.is_empty() { return Err("duplicate target/layout declaration".into()); }
            *target = value;
        } else if line.starts_with("declare ") {
            let name = header_name(line)?;
            if raw_declarations.insert(name, line).is_some() { return Err("duplicate declaration".into()); }
        } else if line.starts_with("define ") {
            let name = header_name(line)?;
            let mut body = Vec::new();
            let mut closed = false;
            for raw_body in lines.by_ref() {
                if raw_body.trim() == "}" { closed = true; break; }
                body.push(raw_body);
            }
            if !closed { return Err("unterminated function".into()); }
            if raw_functions.insert(name, (line, body)).is_some() { return Err("duplicate function".into()); }
        } else if line.starts_with("source_filename = ") || line.starts_with("attributes #") || line.starts_with('!')
            || line.starts_with('@') || (line.starts_with('%') && line.contains("= type")) {
            // Globals/layouts stay bound by the whole-module digest. Reachable
            // operations needing unsupported global/type semantics fail closed.
        } else {
            return Err(format!("unsupported LLVM module declaration {line}"));
        }
    }
    let mut pending = vec![root.to_owned()];
    while let Some(name) = pending.pop() {
        if module.functions.contains_key(&name) || module.declarations.contains_key(&name) { continue; }
        let Some((header, body)) = raw_functions.get(&name) else {
            let header = raw_declarations.get(&name).ok_or_else(|| format!("missing actual body/declaration for {name}"))?;
            let (_, abi, _) = function_header(header)?;
            module.declarations.insert(name, abi);
            continue;
        };
        let (_, abi, params) = function_header(header)?;
        let mut function = Function { abi, params, instructions: Vec::new(), blocks: BTreeSet::new(), stack_loads: BTreeMap::new() };
        let mut block = "entry".to_owned();
        let mut saw_label = false;
        function.blocks.insert(block.clone());
        for raw in body {
            let body = raw.split(';').next().unwrap_or("").trim();
            if body.is_empty() { continue; }
            if let Some(label) = body.strip_suffix(':') {
                block = label.trim_matches('"').to_owned();
                if !saw_label && function.instructions.is_empty() { function.blocks.clear(); }
                saw_label = true;
                if !function.blocks.insert(block.clone()) { return Err("duplicate basic block".into()); }
            } else {
                let instruction = parse_instruction(body, &block).map_err(|e| format!("{name}: {e}"))?;
                if let Operation::Call(callee, _) = &instruction.operation { pending.push(callee.clone()); }
                function.instructions.push(instruction);
            }
        }
        validate_function(&function)?;
        function.stack_loads = stack_load_dependencies(&function);
        if let Some(declared) = raw_declarations.get(&name) {
            let (_, declared_abi, _) = function_header(declared)?;
            if declared_abi != function.abi { return Err("definition/declaration ABI mismatch".into()); }
        }
        module.functions.insert(name, function);
    }
    if !module.functions.contains_key(root) { return Err("missing actual root body".into()); }
    Ok(module)
}

fn header_name(header: &str) -> Result<String, String> {
    let ts = tokens(header)?;
    let name = ts.iter().find(|token| token.starts_with('@')).ok_or("missing function symbol")?;
    symbol(name, '@')
}

fn validate_function(function: &Function) -> Result<(), String> {
    let mut values = BTreeMap::new();
    let mut definitions = BTreeMap::new();
    for (name, ty) in function.params.iter().zip(&function.abi.params) {
        if values.insert(name.clone(), ty.clone()).is_some() { return Err("duplicate parameter".into()); }
    }
    let mut predecessors: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut successors: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut terminated = BTreeSet::new();
    let mut non_phi = BTreeSet::new();
    for (index, instruction) in function.instructions.iter().enumerate() {
        if terminated.contains(&instruction.block) { return Err("instruction after terminator".into()); }
        if let Some((name, ty)) = &instruction.result {
            if values.insert(name.clone(), ty.clone()).is_some() { return Err("duplicate SSA value".into()); }
            definitions.insert(name.clone(), (instruction.block.clone(), index));
        }
        for target in &instruction.targets {
            if !function.blocks.contains(target) { return Err("unknown branch target".into()); }
            predecessors.entry(target.clone()).or_default().insert(instruction.block.clone());
            successors.entry(instruction.block.clone()).or_default().insert(target.clone());
        }
        if matches!(instruction.operation, Operation::Branch | Operation::Return) { terminated.insert(instruction.block.clone()); }
        if matches!(instruction.operation, Operation::Return) {
            let ty = instruction.operands.first().map(|v| v.ty.clone()).unwrap_or(Type::Void);
            if ty != function.abi.result { return Err("return ABI mismatch".into()); }
        }
        if instruction.phi_edges.is_empty() { non_phi.insert(instruction.block.clone()); }
        else if non_phi.contains(&instruction.block) { return Err("phi after non-phi instruction".into()); }
    }
    if !function.blocks.iter().all(|block| terminated.contains(block)) { return Err("unterminated basic block".into()); }
    let entry = function.instructions.first().ok_or("empty function")?.block.clone();
    if predecessors.contains_key(&entry) { return Err("entry block has predecessors".into()); }
    let mut pending = vec![entry.clone()];
    let mut reachable = BTreeSet::new();
    while let Some(block) = pending.pop() {
        if reachable.insert(block.clone()) {
            pending.extend(successors.get(&block).into_iter().flatten().cloned());
        }
    }
    if reachable != function.blocks { return Err("unreachable blocks are unsupported".into()); }
    let mut dominators: BTreeMap<_, _> = function.blocks.iter().map(|block| {
        (block.clone(), if *block == entry { BTreeSet::from([entry.clone()]) } else { function.blocks.clone() })
    }).collect();
    loop {
        let mut changed = false;
        for block in function.blocks.iter().filter(|block| **block != entry) {
            let incoming = predecessors.get(block).ok_or("block has no predecessor")?;
            let mut common = function.blocks.clone();
            for predecessor in incoming { common = common.intersection(&dominators[predecessor]).cloned().collect(); }
            common.insert(block.clone());
            if dominators[block] != common { dominators.insert(block.clone(), common); changed = true; }
        }
        if !changed { break; }
    }
    for (index, instruction) in function.instructions.iter().enumerate() {
        if !instruction.phi_edges.is_empty() {
            let actual: BTreeSet<_> = instruction.phi_edges.iter().cloned().collect();
            if actual.len() != instruction.phi_edges.len() || predecessors.get(&instruction.block) != Some(&actual) { return Err("phi predecessor mismatch".into()); }
        }
        for (operand_index, operand) in instruction.operands.iter().enumerate() {
            if let Some(reg) = &operand.reg {
                if values.get(reg) != Some(&operand.ty) { return Err(format!("undefined or mistyped SSA operand %{reg}")); }
                if let Some((definition_block, definition_index)) = definitions.get(reg) {
                    let use_block = instruction.phi_edges.get(operand_index).unwrap_or(&instruction.block);
                    if !dominators[use_block].contains(definition_block)
                        || (instruction.phi_edges.is_empty() && definition_block == use_block && *definition_index >= index) {
                        return Err("non-dominating SSA use".into());
                    }
                }
            }
        }
    }
    Ok(())
}

fn operand_secret(operand: &Operand, values: &BTreeMap<String, bool>) -> Result<bool, String> {
    match &operand.reg { Some(name) => values.get(name).copied().ok_or_else(|| format!("missing dependency fact %{name}")), None => Ok(false) }
}

fn intrinsic_type(suffix: &str) -> Option<Type> {
    if let Some(scalar) = suffix.strip_prefix('i') {
        return scalar.parse::<u16>().ok().filter(|width| *width > 0 && *width <= 128).map(Type::Int);
    }
    let rest = suffix.strip_prefix('v')?;
    let (count, width) = rest.split_once('i')?;
    let count = count.parse::<usize>().ok()?;
    let width = width.parse::<u16>().ok()?;
    if count == 0 || width == 0 || width > 128 { return None; }
    Some(Type::Vector(count, Box::new(Type::Int(width))))
}

fn known_intrinsic_abi(name: &str, abi: &Abi, contract: &IntrinsicContract) -> bool {
    if abi.convention != "ccc" { return false; }
    for operation in ["fshl", "fshr", "bswap", "bitreverse", "ctpop", "smin", "smax", "umin", "umax"] {
        if let Some(suffix) = name.strip_prefix(&format!("llvm.{operation}.")) {
            let Some(ty) = intrinsic_type(suffix) else { return false; };
            let arity = match operation { "fshl" | "fshr" => 3, "smin" | "smax" | "umin" | "umax" => 2, _ => 1 };
            return *contract == IntrinsicContract::FixedLatencyRegisters && abi.result == ty
                && abi.params == vec![ty; arity];
        }
    }
    let vector = |n, width| Type::Vector(n, Box::new(Type::Int(width)));
    let aes = match name {
        "llvm.aarch64.crypto.aese" | "llvm.aarch64.crypto.aesd" => Some((vector(16, 8), 2)),
        "llvm.aarch64.crypto.aesmc" | "llvm.aarch64.crypto.aesimc" => Some((vector(16, 8), 1)),
        "llvm.x86.aesni.aesenc" | "llvm.x86.aesni.aesenclast" | "llvm.x86.aesni.aesdec" | "llvm.x86.aesni.aesdeclast" => Some((vector(2, 64), 2)),
        _ => None,
    };
    if let Some((ty, arity)) = aes {
        return *contract == IntrinsicContract::FixedLatencyRegisters && abi.result == ty
            && abi.params == vec![ty; arity];
    }
    if *contract != IntrinsicContract::PublicMemoryTrace || abi.result != Type::Void { return false; }
    match name {
        "llvm.memcpy.p0.p0.i64" | "llvm.memmove.p0.p0.i64" => abi.params == [Type::Pointer, Type::Pointer, Type::Int(64), Type::Int(1)],
        "llvm.memset.p0.i64" => abi.params == [Type::Pointer, Type::Int(8), Type::Int(64), Type::Int(1)],
        "llvm.lifetime.start.p0" | "llvm.lifetime.end.p0" => abi.params == [Type::Int(64), Type::Pointer],
        _ => false,
    }
}

fn intrinsic<'a>(module: &Module, policy: &'a Policy, name: &str, abi: &Abi) -> Result<&'a IntrinsicAssumption, String> {
    if !name.starts_with("llvm.") { return Err("ordinary callee requires an actual body".into()); }
    let assumption = policy.intrinsics.iter().find(|a| a.symbol == name).ok_or_else(|| format!("no explicit intrinsic assumption for {name}"))?;
    if &assumption.abi != abi || module.declarations.get(name) != Some(abi) { return Err("intrinsic declaration/assumption/call ABI mismatch".into()); }
    if !known_intrinsic_abi(name, abi, &assumption.contract) { return Err("unknown intrinsic or unsupported intrinsic ABI contract".into()); }
    // Intrinsics have no implicit permission to introduce memory/control.
    // A register contract cannot carry a pointer operand or return a pointer.
    if assumption.contract == IntrinsicContract::FixedLatencyRegisters
        && (abi.params.contains(&Type::Pointer) || abi.result == Type::Pointer) { return Err("register intrinsic has pointer ABI".into()); }
    Ok(assumption)
}

fn initial_derivation(context: Context, function: &Function) -> Result<Derivation, String> {
    if context.secret_params.len() != function.params.len() { return Err("parameter policy/ABI arity mismatch".into()); }
    let mut secret_values: BTreeMap<_, _> = function.params.iter().cloned().zip(context.secret_params.iter().copied()).collect();
    for instruction in &function.instructions {
        if let Some((name, _)) = &instruction.result { secret_values.insert(name.clone(), false); }
    }
    Ok(Derivation { context, secret_values, secret_return: false })
}

/// A stack slot is public only when its address never escapes, every access is
/// an exact same-typed direct load/store, and an entry-block initialization
/// precedes all entry loads. Every store (including loop backedges) contributes.
/// Alias arithmetic, partial writes, calls and escaping pointers revert to
/// external-secret memory rather than inventing a memory summary.
fn stack_load_dependencies(function: &Function) -> BTreeMap<String, Vec<Operand>> {
    #[derive(Default)]
    struct Slot {
        stores: Vec<Operand>,
        first_entry_load: Option<usize>,
        initialized: Option<usize>,
        ty: Option<Type>,
        escaped: bool,
    }
    let Some(entry) = function.instructions.first().map(|instruction| &instruction.block) else { return BTreeMap::new() };
    let mut slots: BTreeMap<&str, Slot> = function.instructions.iter().filter_map(|instruction| {
        if matches!(instruction.operation, Operation::Alloca) && &instruction.block == entry {
            instruction.result.as_ref().map(|(name, _)| (name.as_str(), Slot::default()))
        } else { None }
    }).collect();
    for (index, instruction) in function.instructions.iter().enumerate() {
        for (position, operand) in instruction.operands.iter().enumerate() {
            let Some(slot) = operand.reg.as_deref().and_then(|name| slots.get_mut(name)) else { continue };
            let ty = match instruction.operation {
                Operation::Load { address } if position == address => {
                    if &instruction.block == entry && slot.first_entry_load.is_none() {
                        slot.first_entry_load = Some(index);
                    }
                    instruction.result.as_ref().map(|(_, ty)| ty)
                }
                Operation::Store { address } if position == address => {
                    let value = &instruction.operands[0];
                    slot.stores.push(value.clone());
                    if &instruction.block == entry && slot.initialized.is_none() { slot.initialized = Some(index); }
                    Some(&value.ty)
                }
                _ => { slot.escaped = true; None }
            };
            if let Some(ty) = ty {
                if slot.ty.as_ref().is_some_and(|old| old != ty) { slot.escaped = true; }
                if slot.ty.is_none() { slot.ty = Some(ty.clone()); }
            }
        }
    }
    slots.into_iter().filter_map(|(name, slot)| {
        if !slot.escaped && slot.initialized.is_some_and(|init| slot.first_entry_load.is_none_or(|load| init < load)) {
            Some((name.to_owned(), slot.stores))
        } else { None }
    }).collect()
}

fn loaded_secret(instruction: &Instruction, slots: &BTreeMap<String, Vec<Operand>>,
    values: &BTreeMap<String, bool>) -> Result<bool, String> {
    let Operation::Load { address } = instruction.operation else { return Err("not a load".into()) };
    match instruction.operands[address].reg.as_ref().and_then(|name| slots.get(name)) {
        Some(stores) => stores.iter().try_fold(false, |secret, value| Ok(secret | operand_secret(value, values)?)),
        None => Ok(true),
    }
}

fn bindings(module: &Module, policy: &Policy) -> Result<String, String> {
    if !policy.fixed_latency_integer_vector_ops || !policy.llvm_preserves_control_address_trace { return Err("explicit target/lowering assumptions are required".into()); }
    if module.triple != policy.target_triple || module.layout != policy.data_layout || module.triple.is_empty() || module.layout.is_empty() { return Err("target/layout policy mismatch".into()); }
    let mut names = BTreeSet::new();
    for assumption in &policy.intrinsics {
        if !names.insert(&assumption.symbol) { return Err("duplicate intrinsic policy".into()); }
    }
    let abis: BTreeMap<_, _> = module.functions.iter().map(|(name, function)| (name, &function.abi)).collect();
    json_digest(&(&module.triple, &module.layout, abis, &module.declarations))
}

/// Untrusted search: compute a monotone dependency fixed point. Acceptance is
/// always through `verify_certificate`, including for locally generated proofs.
pub fn certify(ir: &str, policy: &Policy) -> Result<Certificate, String> {
    let module = parse_module(ir, &policy.root)?;
    let abi_layout_digest = bindings(&module, policy)?;
    let root = Context { function: policy.root.clone(), secret_params: policy.secret_params.clone() };
    let function = module.functions.get(&root.function).ok_or("missing actual root body")?;
    let mut derivations = BTreeMap::new();
    derivations.insert(root.clone(), initial_derivation(root, function)?);
    loop {
        let mut changed = false;
        for (context, old) in derivations.clone() {
            let function = &module.functions[&context.function];
            let mut next = old.clone();
            for instruction in &function.instructions {
                let secrets = instruction.operands.iter().map(|v| operand_secret(v, &next.secret_values)).collect::<Result<Vec<_>, _>>()?;
                let mut secret = secrets.iter().any(|s| *s);
                match &instruction.operation {
                    Operation::Load { .. } => secret = loaded_secret(instruction, &function.stack_loads, &next.secret_values)?,
                    Operation::Call(name, abi) => {
                        if let Some(callee) = module.functions.get(name) {
                            if &callee.abi != abi { return Err("ordinary call ABI mismatch".into()); }
                            let called = Context { function: name.clone(), secret_params: secrets };
                            if !derivations.contains_key(&called) {
                                derivations.insert(called.clone(), initial_derivation(called.clone(), callee)?);
                                changed = true;
                            }
                            secret = derivations[&called].secret_return;
                        } else {
                            intrinsic(&module, policy, name, abi)?;
                        }
                    }
                    Operation::Return => { next.secret_return |= secret; }
                    _ => {}
                }
                if let Some((name, _)) = &instruction.result {
                    let value = next.secret_values.get_mut(name).unwrap();
                    if secret && !*value { *value = true; }
                }
            }
            if old != next { changed = true; derivations.insert(context, next); }
        }
        if !changed { break; }
    }
    // Discovery can temporarily visit a less-secret call context before its
    // caller reaches the fixed point. Publish only the final reachable closure.
    let mut pending = vec![Context { function: policy.root.clone(), secret_params: policy.secret_params.clone() }];
    let mut reachable = BTreeSet::new();
    while let Some(context) = pending.pop() {
        if !reachable.insert(context.clone()) { continue; }
        for instruction in &module.functions[&context.function].instructions {
            if let Operation::Call(name, _) = &instruction.operation {
                if module.functions.contains_key(name) {
                    let secret_params = instruction.operands.iter()
                        .map(|operand| operand_secret(operand, &derivations[&context].secret_values))
                        .collect::<Result<Vec<_>, _>>()?;
                    pending.push(Context { function: name.clone(), secret_params });
                }
            }
        }
    }
    derivations.retain(|context, _| reachable.contains(context));
    let certificate = Certificate {
        semantics_id: SEMANTICS_ID.into(), module_digest: digest(ir.as_bytes()),
        policy_digest: json_digest(policy)?, abi_layout_digest,
        derivations: derivations.into_values().collect(),
    };
    verify_certificate(ir, policy, &certificate)?;
    Ok(certificate)
}

/// Independent replay: does not run the producer or trust its fixed-point
/// termination, call graph, fact completeness, secret flags or cached digests.
pub fn verify_certificate(ir: &str, policy: &Policy, certificate: &Certificate) -> Result<(), String> {
    let module = parse_module(ir, &policy.root)?;
    if certificate.semantics_id != SEMANTICS_ID || certificate.module_digest != digest(ir.as_bytes())
        || certificate.policy_digest != json_digest(policy)? || certificate.abi_layout_digest != bindings(&module, policy)? {
        return Err("constant-time certificate body/policy/ABI/layout binding mismatch".into());
    }
    let mut facts = BTreeMap::new();
    for derivation in &certificate.derivations {
        if facts.insert(derivation.context.clone(), derivation).is_some() { return Err("duplicate dependency context".into()); }
    }
    let root = Context { function: policy.root.clone(), secret_params: policy.secret_params.clone() };
    if !facts.contains_key(&root) { return Err("missing root dependency derivation".into()); }
    let mut pending = vec![root];
    let mut visited = BTreeSet::new();
    while let Some(context) = pending.pop() {
        if !visited.insert(context.clone()) { continue; }
        let derivation = facts.get(&context).ok_or("missing callee dependency derivation")?;
        let function = module.functions.get(&context.function).ok_or("missing actual callee body")?;
        let initial = initial_derivation(context.clone(), function)?;
        if initial.secret_values.keys().ne(derivation.secret_values.keys()) { return Err("incomplete or invented SSA dependency facts".into()); }
        for (name, secret) in function.params.iter().zip(&context.secret_params) {
            if derivation.secret_values[name] != *secret { return Err("forged parameter dependency".into()); }
        }
        for instruction in &function.instructions {
            let secrets = instruction.operands.iter().map(|v| operand_secret(v, &derivation.secret_values)).collect::<Result<Vec<_>, _>>()?;
            let input_secret = secrets.iter().any(|s| *s);
            let required = match &instruction.operation {
                Operation::Load { address } => {
                    if secrets[*address] { return Err("secret-dependent load address".into()); }
                    loaded_secret(instruction, &function.stack_loads, &derivation.secret_values)?
                }
                Operation::Store { address } => {
                    if secrets[*address] { return Err("secret-dependent store address".into()); }
                    input_secret
                }
                Operation::Address | Operation::Alloca => {
                    if input_secret { return Err("secret-dependent address/allocation".into()); }
                    false
                }
                Operation::Branch => {
                    if input_secret { return Err("secret-dependent branch".into()); }
                    false
                }
                Operation::Return => {
                    if input_secret && !derivation.secret_return { return Err("forged return dependency".into()); }
                    input_secret
                }
                Operation::Call(name, abi) => {
                    if let Some(callee) = module.functions.get(name) {
                        if &callee.abi != abi { return Err("callee ABI mismatch".into()); }
                        let called = Context { function: name.clone(), secret_params: secrets };
                        let called_facts = facts.get(&called).ok_or("missing transitive callee facts")?;
                        pending.push(called);
                        called_facts.secret_return
                    } else {
                        let assumption = intrinsic(&module, policy, name, abi)?;
                        if assumption.contract == IntrinsicContract::PublicMemoryTrace && input_secret { return Err("secret-dependent intrinsic memory trace".into()); }
                        input_secret
                    }
                }
                Operation::Select => {
                    if secrets[0] { return Err("secret select requires a stronger backend lowering contract".into()); }
                    input_secret
                }
                Operation::Register => input_secret,
            };
            if let Some((name, _)) = &instruction.result {
                if required && !derivation.secret_values[name] { return Err(format!("forged SSA dependency %{name}")); }
            }
        }
    }
    if visited.len() != facts.len() { return Err("unreachable certificate derivation".into()); }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PREFIX: &str = "target triple = \"aarch64-apple-darwin\"\ntarget datalayout = \"e-p:64:64\"\n";
    const LOOP: &str = "define void @leaf(ptr %p, i32 %s) {\nentry:\n  %x = xor i32 %s, 1\n  store i32 %x, ptr %p, align 4\n  ret void\n}\ndefine void @root(ptr %p, i32 %length, i32 %secret) {\nentry:\n  %leak = icmp eq i32 %secret, 0\n  br label %loop\nloop:\n  %n = phi i32 [ %length, %entry ], [ %next, %body ]\n  %done = icmp eq i32 %n, 0\n  br i1 %done, label %exit, label %body\nbody:\n  call void @leaf(ptr %p, i32 %secret)\n  %next = sub i32 %n, 1\n  br label %loop\nexit:\n  ret void\n}\n";

    fn test_policy(root: &str, secret_params: Vec<bool>) -> Policy {
        Policy {
            root: root.into(), secret_params, target_triple: "aarch64-apple-darwin".into(),
            data_layout: "e-p:64:64".into(), intrinsics: Vec::new(),
            fixed_latency_integer_vector_ops: true, llvm_preserves_control_address_trace: true,
        }
    }

    #[test]
    fn loop_phi_and_actual_callee_derivations_replay() {
        let ir = format!("{PREFIX}{LOOP}");
        let policy = test_policy("root", vec![false, false, true]);
        let certificate = certify(&ir, &policy).unwrap();
        assert_eq!(certificate.derivations.len(), 2);
        verify_certificate(&ir, &policy, &certificate).unwrap();
        let mut forged = certificate.clone();
        forged.derivations.retain(|d| d.context.function != "leaf");
        assert!(verify_certificate(&ir, &policy, &forged).unwrap_err().contains("callee"));
        let mut forged = certificate.clone();
        forged.derivations[0].secret_values.insert("invented".into(), false);
        assert!(verify_certificate(&ir, &policy, &forged).is_err());
        let mut forged = certificate.clone();
        for derivation in &mut forged.derivations {
            if derivation.context.function == "leaf" {
                derivation.secret_values.insert("x".into(), false);
            }
        }
        assert!(verify_certificate(&ir, &policy, &forged).unwrap_err().contains("forged SSA"));
    }

    #[test]
    fn same_typed_branch_mutant_fails_even_with_refreshed_body_digest() {
        let ir = format!("{PREFIX}{LOOP}");
        let policy = test_policy("root", vec![false, false, true]);
        let mut certificate = certify(&ir, &policy).unwrap();
        let mutant = ir.replace("br i1 %done,", "br i1 %leak,");
        parse_module(&mutant, "root").expect("the exact mutant remains well-typed, valid SSA");
        assert!(certify(&mutant, &policy).unwrap_err().contains("secret-dependent branch"));
        certificate.module_digest = digest(mutant.as_bytes());
        assert!(verify_certificate(&mutant, &policy, &certificate).unwrap_err().contains("secret-dependent branch"));
    }

    #[test]
    fn secret_address_and_secret_select_fail_closed() {
        let ir = format!("{PREFIX}define void @root(ptr %p, i32 %public, i32 %secret) {{\nentry:\n  %address = getelementptr i8, ptr %p, i32 %public\n  store i8 0, ptr %address\n  ret void\n}}\n");
        let policy = test_policy("root", vec![false, false, true]);
        let mut certificate = certify(&ir, &policy).unwrap();
        let mutant = ir.replace("ptr %p, i32 %public\n", "ptr %p, i32 %secret\n");
        parse_module(&mutant, "root").unwrap();
        certificate.module_digest = digest(mutant.as_bytes());
        assert!(verify_certificate(&mutant, &policy, &certificate).unwrap_err().contains("secret-dependent address"));
        let selected = format!("{PREFIX}define i32 @root(i1 %s, i32 %a, i32 %b) {{\nentry:\n %r = select i1 %s, i32 %a, i32 %b\n ret i32 %r\n}}\n");
        let selected_policy = test_policy("root", vec![true, true, true]);
        assert!(certify(&selected, &selected_policy).unwrap_err().contains("secret select"));
    }

    #[test]
    fn body_policy_layout_abi_and_unknown_callees_are_bound() {
        let ir = format!("{PREFIX}{LOOP}");
        let policy = test_policy("root", vec![false, false, true]);
        let certificate = certify(&ir, &policy).unwrap();
        for mutated_ir in [
            ir.replace("xor i32 %s, 1", "xor i32 %s, 2"),
            ir.replace("e-p:64:64", "E-p:64:64"),
            ir.replace("@leaf(ptr %p, i32 %s)", "@leaf(ptr %p, i64 %s)"),
        ] {
            assert!(verify_certificate(&mutated_ir, &policy, &certificate).is_err());
        }
        let mut changed = policy.clone();
        changed.secret_params[1] = true;
        let mut forged = certificate.clone();
        forged.policy_digest = json_digest(&changed).unwrap();
        for derivation in &mut forged.derivations {
            if derivation.context.function == "root" {
                derivation.context.secret_params[1] = true;
            }
        }
        assert!(verify_certificate(&ir, &changed, &forged).unwrap_err().contains("forged parameter"));
        let missing = format!("{PREFIX}declare i32 @unknown(i32)\ndefine i32 @root(i32 %s) {{\nentry:\n %x = call i32 @unknown(i32 %s)\n ret i32 %x\n}}\n");
        assert!(certify(&missing, &test_policy("root", vec![true])).unwrap_err().contains("actual body"));
        let mut no_latency = policy.clone();
        no_latency.fixed_latency_integer_vector_ops = false;
        assert!(certify(&ir, &no_latency).is_err());
        let mut no_lowering = policy.clone();
        no_lowering.llvm_preserves_control_address_trace = false;
        assert!(certify(&ir, &no_lowering).is_err());
    }

    #[test]
    fn forged_phi_cycle_and_non_dominating_uses_are_rejected() {
        let ir = format!("{PREFIX}define i32 @root(ptr %p, i32 %length) {{\nentry:\n br label %loop\nloop:\n %value = phi i32 [ 0, %entry ], [ %loaded, %body ]\n %stop = icmp eq i32 %value, 0\n br i1 %stop, label %exit, label %body\nbody:\n %loaded = load i32, ptr %p\n br label %loop\nexit:\n ret i32 %length\n}}\n");
        assert!(certify(&ir, &test_policy("root", vec![false, false])).unwrap_err().contains("secret-dependent branch"));
        let bad_ssa = format!("{PREFIX}define i32 @root(i1 %c) {{\nentry:\n br i1 %c, label %yes, label %no\nyes:\n %x = add i32 1, 2\n br label %exit\nno:\n br label %exit\nexit:\n ret i32 %x\n}}\n");
        assert!(certify(&bad_ssa, &test_policy("root", vec![false])).unwrap_err().contains("non-dominating"));
    }

    #[test]
    fn exact_actual_local_crypto_primitive_body_has_checked_dependency_derivation() {
        let source = include_str!("../../prelude/crypto/chacha20-poly1305.cinch");
        let declaration = source.split_once("  prim chacha-xor-v4 ::").unwrap().1;
        let body = declaration.split_once("llvm {").unwrap().1.split_once('}').unwrap().0;
        let ir = format!("{PREFIX}define i128 @root(i128 %0, i128 %1) {{{body}}}\n");
        let policy = test_policy("root", vec![true, true]);
        let certificate = certify(&ir, &policy).unwrap();
        verify_certificate(&ir, &policy, &certificate).unwrap();
        let mut forged = certificate;
        forged.derivations[0].secret_values.insert("r".into(), false);
        assert!(verify_certificate(&ir, &policy, &forged).unwrap_err().contains("forged SSA"));
    }

    #[test]
    fn intrinsics_require_exact_declared_known_abi_and_hardware_assumption() {
        let ir = format!("{PREFIX}declare i32 @llvm.fshl.i32(i32, i32, i32)\ndefine i32 @root(i32 %s) {{\nentry:\n %x = call i32 @llvm.fshl.i32(i32 %s, i32 %s, i32 7)\n ret i32 %x\n}}\n");
        let mut policy = test_policy("root", vec![true]);
        assert!(certify(&ir, &policy).is_err());
        policy.intrinsics.push(IntrinsicAssumption {
            symbol: "llvm.fshl.i32".into(),
            abi: Abi { result: Type::Int(32), params: vec![Type::Int(32); 3], convention: "ccc".into() },
            contract: IntrinsicContract::FixedLatencyRegisters,
        });
        certify(&ir, &policy).unwrap();
        let mut wrong_abi = policy.clone();
        wrong_abi.intrinsics[0].abi.params[0] = Type::Int(64);
        assert!(certify(&ir, &wrong_abi).is_err());
        let unknown = ir.replace("llvm.fshl.i32", "llvm.unmodeled.i32");
        policy.intrinsics[0].symbol = "llvm.unmodeled.i32".into();
        assert!(certify(&unknown, &policy).unwrap_err().contains("unknown intrinsic"));
    }
}

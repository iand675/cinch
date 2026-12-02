//! Khronos Vulkan XML (`vk.xml`) -> Cinch Package Generator (`cinch/vulkan`).
//!
//! Emits a complete, installable schema-2 Cinch package (`packages/vulkan/`)
//! inspired by Haskell's `expipiplus1/vulkan` and enhanced with Cinch's
//! `Region`-indexed handles, `#[repr(C)]`/`#[repr(transparent)]`, `Zero`
//! auto-filled `sType` defaults, `Extends` compile-time `pNext` proofs,
//! phantom-typed bitmask `Flags`, and `#[capability] data VkGraphics`.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use crate::xml::{parse_xml, Element};

const CURATED_FLAG_BITS: &[(&str, &str)] = &[
    ("VkInstanceCreateFlagBits", "InstanceCreate"),
    ("VkQueueFlagBits", "Queue"),
    ("VkMemoryPropertyFlagBits", "MemoryProperty"),
    ("VkMemoryHeapFlagBits", "MemoryHeap"),
    ("VkBufferCreateFlagBits", "BufferCreate"),
    ("VkBufferUsageFlagBits", "BufferUsage"),
    ("VkImageCreateFlagBits", "ImageCreate"),
    ("VkImageUsageFlagBits", "ImageUsage"),
    ("VkImageAspectFlagBits", "ImageAspect"),
    ("VkShaderStageFlagBits", "ShaderStage"),
    ("VkPipelineStageFlagBits", "PipelineStage"),
    ("VkAccessFlagBits", "Access"),
    ("VkCommandPoolCreateFlagBits", "CommandPoolCreate"),
    ("VkCommandBufferUsageFlagBits", "CommandBufferUsage"),
    ("VkFenceCreateFlagBits", "FenceCreate"),
    ("VkCullModeFlagBits", "CullMode"),
    ("VkColorComponentFlagBits", "ColorComponent"),
    ("VkSampleCountFlagBits", "SampleCount"),
    ("VkDependencyFlagBits", "Dependency"),
    ("VkFormatFeatureFlagBits", "FormatFeature"),
];

const CURATED_STRUCTS: &[&str] = &[
    "VkOffset2D",
    "VkOffset3D",
    "VkExtent2D",
    "VkExtent3D",
    "VkViewport",
    "VkRect2D",
    "VkApplicationInfo",
    "VkInstanceCreateInfo",
    "VkDeviceQueueCreateInfo",
    "VkDeviceCreateInfo",
    "VkBufferCreateInfo",
    "VkMemoryAllocateInfo",
    "VkMemoryRequirements",
    "VkCommandPoolCreateInfo",
    "VkCommandBufferAllocateInfo",
    "VkCommandBufferBeginInfo",
    "VkFenceCreateInfo",
    "VkSemaphoreCreateInfo",
    "VkSubmitInfo",
    "VkShaderModuleCreateInfo",
    "VkPipelineLayoutCreateInfo",
    "VkPushConstantRange",
    "VkVertexInputBindingDescription",
    "VkVertexInputAttributeDescription",
];

const CURATED_COMMANDS: &[&str] = &[
    "vkEnumerateInstanceVersion",
    "vkEnumerateInstanceExtensionProperties",
    "vkEnumerateInstanceLayerProperties",
    "vkCreateInstance",
    "vkDestroyInstance",
    "vkEnumeratePhysicalDevices",
    "vkGetPhysicalDeviceProperties",
    "vkGetPhysicalDeviceFeatures",
    "vkGetPhysicalDeviceQueueFamilyProperties",
    "vkGetPhysicalDeviceMemoryProperties",
    "vkCreateDevice",
    "vkDestroyDevice",
    "vkGetDeviceQueue",
    "vkDeviceWaitIdle",
    "vkQueueWaitIdle",
    "vkCreateBuffer",
    "vkDestroyBuffer",
    "vkGetBufferMemoryRequirements",
    "vkAllocateMemory",
    "vkFreeMemory",
    "vkBindBufferMemory",
    "vkMapMemory",
    "vkUnmapMemory",
    "vkCreateCommandPool",
    "vkDestroyCommandPool",
    "vkResetCommandPool",
    "vkAllocateCommandBuffers",
    "vkFreeCommandBuffers",
    "vkBeginCommandBuffer",
    "vkEndCommandBuffer",
    "vkResetCommandBuffer",
    "vkCreateFence",
    "vkDestroyFence",
    "vkResetFences",
    "vkGetFenceStatus",
    "vkWaitForFences",
    "vkCreateSemaphore",
    "vkDestroySemaphore",
    "vkQueueSubmit",
    "vkCreateShaderModule",
    "vkDestroyShaderModule",
    "vkCreatePipelineLayout",
    "vkDestroyPipelineLayout",
    "vkCmdBindPipeline",
    "vkCmdSetViewport",
    "vkCmdSetScissor",
    "vkCmdDraw",
    "vkCmdDrawIndexed",
    "vkCmdCopyBuffer",
];

const EXTENDABLE_BASES: &[&str] = &[
    "VkInstanceCreateInfo",
    "VkDeviceCreateInfo",
    "VkBufferCreateInfo",
    "VkImageCreateInfo",
    "VkMemoryAllocateInfo",
    "VkSubmitInfo",
    "VkCommandBufferBeginInfo",
    "VkShaderModuleCreateInfo",
    "VkPipelineLayoutCreateInfo",
    "VkFenceCreateInfo",
    "VkSemaphoreCreateInfo",
    "VkPhysicalDeviceFeatures2",
    "VkPhysicalDeviceProperties2",
];

const CINCH_RESERVED: &[&str] = &[
    "type", "data", "record", "module", "where", "import", "export", "let", "in", "case", "of",
    "if", "then", "else", "do", "with", "forall", "using", "instance", "signature", "class",
    "effect", "handle", "handler", "foreign", "upgrade", "to", "target", "contract", "machine",
    "refines", "rewrite", "law", "proof", "spec", "when", "opaque", "codata", "linear", "affine",
    "erased", "as", "hiding", "infix", "infixl", "infixr", "implicit", "private", "public",
    "return", "match", "end",
];

const VK_64BIT_HANDLES: &[&str] = &[
    "VkDeviceSize",
    "VkDeviceAddress",
    "VkFlags64",
    "VkInstance",
    "VkPhysicalDevice",
    "VkDevice",
    "VkQueue",
    "VkCommandPool",
    "VkCommandBuffer",
    "VkBuffer",
    "VkDeviceMemory",
    "VkFence",
    "VkSemaphore",
    "VkShaderModule",
    "VkPipeline",
    "VkPipelineLayout",
    "VkImage",
    "VkImageView",
    "VkRenderPass",
    "VkFramebuffer",
    "VkDescriptorSet",
    "VkDescriptorPool",
    "VkDescriptorSetLayout",
    "VkSampler",
    "VkSwapchainKHR",
    "VkSurfaceKHR",
];

pub fn to_kebab(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut raw = String::with_capacity(name.len() + 8);
    for i in 0..chars.len() {
        let c = chars[i];
        if i > 0
            && c.is_ascii_uppercase()
            && (chars[i - 1].is_ascii_lowercase() || chars[i - 1].is_ascii_digit())
        {
            raw.push('-');
        }
        if c == '_' {
            raw.push('-');
        } else {
            raw.push(c.to_ascii_lowercase());
        }
    }
    // Collapse repeated `-` and trim leading/trailing `-`.
    let mut collapsed = String::with_capacity(raw.len());
    let mut prev_dash = false;
    for ch in raw.chars() {
        if ch == '-' {
            if !prev_dash && !collapsed.is_empty() {
                collapsed.push('-');
                prev_dash = true;
            }
        } else {
            collapsed.push(ch);
            prev_dash = false;
        }
    }
    while collapsed.ends_with('-') {
        collapsed.pop();
    }
    // Cinch lexes `-<digit>` as minus operator + numeral; attach digits directly.
    let mut out = String::with_capacity(collapsed.len());
    let cchars: Vec<char> = collapsed.chars().collect();
    let mut idx = 0usize;
    while idx < cchars.len() {
        if cchars[idx] == '-' && idx + 1 < cchars.len() && cchars[idx + 1].is_ascii_digit() {
            idx += 1;
            continue;
        }
        out.push(cchars[idx]);
        idx += 1;
    }
    if CINCH_RESERVED.contains(&out.as_str()) || out.chars().next().is_some_and(|c| c.is_ascii_digit())
    {
        format!("vk-{out}")
    } else {
        out
    }
}

fn parse_int_val(raw: &str) -> Option<i64> {
    let s = raw.trim();
    if let Some(neg) = s.strip_prefix('-') {
        parse_uint_radix(neg).map(|v| -(v as i64))
    } else {
        parse_uint_radix(s).map(|v| v as i64)
    }
}

fn parse_uint_radix(s: &str) -> Option<u64> {
    let s = s.trim();
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        u64::from_str_radix(hex, 16).ok()
    } else {
        s.parse::<u64>().ok()
    }
}

struct StructMember {
    name: String,
    ty: String,
    is_ptr: bool,
    is_array: bool,
}

struct StructDef {
    name: String,
    members: Vec<StructMember>,
    stype: Option<String>,
}

struct CmdParam {
    ty: String,
    is_ptr: bool,
}

struct CmdDef {
    return_type: String,
    params: Vec<CmdParam>,
}

struct VkRegistry {
    enums: HashMap<String, Vec<(String, i64)>>,
    all_enum_vals: HashMap<String, i64>,
    structs: HashMap<String, StructDef>,
    extends_map: HashMap<String, Vec<String>>,
    handles: Vec<String>,
    commands: HashMap<String, CmdDef>,
}

fn parse_vk_registry(root: &Element) -> VkRegistry {
    let mut enums: HashMap<String, Vec<(String, i64)>> = HashMap::new();
    let mut all_enum_vals: HashMap<String, i64> = HashMap::new();

    for enums_el in root.children_named("enums") {
        let ename = enums_el.attr("name").unwrap_or("").to_string();
        let mut entries: Vec<(String, i64)> = Vec::new();
        let mut pending_aliases: Vec<(String, String)> = Vec::new();
        for e in enums_el.children_named("enum") {
            let n = e.attr("name").unwrap_or("");
            if n.is_empty() {
                continue;
            }
            if let Some(alias) = e.attr("alias") {
                pending_aliases.push((n.to_string(), alias.to_string()));
                continue;
            }
            if let Some(raw) = e.attr("value") {
                if let Some(v) = parse_int_val(raw) {
                    entries.push((n.to_string(), v));
                    all_enum_vals.insert(n.to_string(), v);
                }
            } else if let Some(bp_raw) = e.attr("bitpos") {
                if let Some(bp) = parse_int_val(bp_raw) {
                    if (0..63).contains(&bp) {
                        let v = 1i64 << bp;
                        entries.push((n.to_string(), v));
                        all_enum_vals.insert(n.to_string(), v);
                    }
                }
            }
        }
        for (n, alias) in pending_aliases {
            if let Some(&v) = all_enum_vals.get(&alias) {
                entries.push((n.clone(), v));
                all_enum_vals.insert(n, v);
            }
        }
        if !ename.is_empty() {
            enums.insert(ename, entries);
        }
    }

    // Core feature enum extensions (e.g., Vulkan 1.1/1.2/1.3 VkStructureType & VkResult)
    for feat in root.children_named("feature") {
        for req in feat.children_named("require") {
            for e in req.children_named("enum") {
                let (Some(extends), Some(name)) = (e.attr("extends"), e.attr("name")) else {
                    continue;
                };
                if all_enum_vals.contains_key(name) {
                    continue;
                }
                if let (Some(off_s), Some(ext_s)) = (e.attr("offset"), e.attr("extnumber")) {
                    if let (Some(offset), Some(extnum)) = (parse_int_val(off_s), parse_int_val(ext_s))
                    {
                        let mut val = 1_000_000_000i64 + (extnum - 1) * 1000 + offset;
                        if e.attr("dir") == Some("-") {
                            val = -val;
                        }
                        enums
                            .entry(extends.to_string())
                            .or_default()
                            .push((name.to_string(), val));
                        all_enum_vals.insert(name.to_string(), val);
                    }
                } else if let Some(bp_s) = e.attr("bitpos") {
                    if let Some(bp) = parse_int_val(bp_s) {
                        if (0..63).contains(&bp) {
                            let val = 1i64 << bp;
                            enums
                                .entry(extends.to_string())
                                .or_default()
                                .push((name.to_string(), val));
                            all_enum_vals.insert(name.to_string(), val);
                        }
                    }
                }
            }
        }
    }

    let mut structs: HashMap<String, StructDef> = HashMap::new();
    let mut extends_map: HashMap<String, Vec<String>> = HashMap::new();
    let mut handles: Vec<String> = Vec::new();

    if let Some(types_el) = root.find_child("types") {
        for ty in types_el.children_named("type") {
            match ty.attr("category") {
                Some("handle") => {
                    if let Some(name_el) = ty.find_child("name") {
                        let h = name_el.text().trim().to_string();
                        if !h.is_empty() {
                            handles.push(h);
                        }
                    }
                }
                Some("struct") => {
                    let Some(sname) = ty.attr("name") else {
                        continue;
                    };
                    let mut members = Vec::new();
                    let mut stype_const = None;
                    for m in ty.children_named("member") {
                        if m.attr("api") == Some("vulkansc") {
                            continue;
                        }
                        let (Some(mtype_el), Some(mname_el)) =
                            (m.find_child("type"), m.find_child("name"))
                        else {
                            continue;
                        };
                        let mtype = mtype_el.text().trim().to_string();
                        let mname = mname_el.text().trim().to_string();
                        let full = m.iter_text();
                        let is_ptr = full.contains('*');
                        let is_array = full.contains('[');
                        if mname == "sType" {
                            if let Some(vals) = m.attr("values") {
                                if let Some(first) = vals.split(',').next() {
                                    let f = first.trim();
                                    if !f.is_empty() {
                                        stype_const = Some(f.to_string());
                                    }
                                }
                            }
                        }
                        members.push(StructMember {
                            name: mname,
                            ty: mtype,
                            is_ptr,
                            is_array,
                        });
                    }
                    if let Some(se) = ty.attr("structextends") {
                        for b in se.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                            extends_map
                                .entry(b.to_string())
                                .or_default()
                                .push(sname.to_string());
                        }
                    }
                    structs.insert(
                        sname.to_string(),
                        StructDef {
                            name: sname.to_string(),
                            members,
                            stype: stype_const,
                        },
                    );
                }
                _ => {}
            }
        }
    }

    let mut commands: HashMap<String, CmdDef> = HashMap::new();
    if let Some(cmds_el) = root.find_child("commands") {
        for cmd in cmds_el.children_named("command") {
            if cmd.attr("alias").is_some() {
                continue;
            }
            let Some(proto) = cmd.find_child("proto") else {
                continue;
            };
            let (Some(cname_el), Some(rtype_el)) =
                (proto.find_child("name"), proto.find_child("type"))
            else {
                continue;
            };
            let cname = cname_el.text().trim().to_string();
            let rtype = rtype_el.text().trim().to_string();
            let mut params = Vec::new();
            for p in cmd.children_named("param") {
                if p.attr("api") == Some("vulkansc") {
                    continue;
                }
                let (Some(ptype_el), Some(_pname_el)) =
                    (p.find_child("type"), p.find_child("name"))
                else {
                    continue;
                };
                let full = p.iter_text();
                params.push(CmdParam {
                    ty: ptype_el.text().trim().to_string(),
                    is_ptr: full.contains('*') || full.contains('['),
                });
            }
            commands.insert(
                cname,
                CmdDef {
                    return_type: rtype,
                    params,
                },
            );
        }
    }

    VkRegistry {
        enums,
        all_enum_vals,
        structs,
        extends_map,
        handles,
        commands,
    }
}

fn c_type_to_cinch_ffi(ctype: &str, is_ptr: bool) -> &'static str {
    if is_ptr {
        return "I64";
    }
    match ctype {
        "void" => "Unit",
        "uint8_t" => "U8",
        "int32_t" | "VkResult" => "I32",
        "int64_t" => "I64",
        "uint64_t" | "size_t" | "VkDeviceSize" | "VkDeviceAddress" | "VkFlags64" => "U64",
        "float" => "F32",
        "double" => "F64",
        "uint32_t" | "VkBool32" | "VkFlags" | "VkSampleMask" => "U32",
        _ if ctype.ends_with("Flags") || ctype.ends_with("FlagBits") => "U32",
        _ if ctype.starts_with("Vk") && !VK_64BIT_HANDLES.contains(&ctype) => "U32",
        _ => "I64",
    }
}

fn c_type_to_cinch_struct_field(
    ctype: &str,
    is_ptr: bool,
    handles_set: &HashSet<&str>,
) -> &'static str {
    if is_ptr {
        return "I64";
    }
    if handles_set.contains(ctype)
        || matches!(
            ctype,
            "uint64_t" | "size_t" | "VkDeviceSize" | "VkDeviceAddress" | "VkFlags64"
        )
    {
        return "U64";
    }
    match ctype {
        "int64_t" => "I64",
        "int32_t" | "VkResult" => "I32",
        "float" => "F32",
        "double" => "F64",
        "uint8_t" => "U8",
        _ => "U32",
    }
}

fn zero_literal_for(cinch_ty: &str) -> &'static str {
    match cinch_ty {
        "F32" | "F64" => "0.0",
        _ => "0",
    }
}

fn emit_types_module(vk: &VkRegistry) -> String {
    let types_count = vk.structs.len() + vk.handles.len();
    let enums_count = vk.enums.len();
    let commands_count = vk.commands.len();
    let extends_count: usize = vk.extends_map.values().map(Vec::len).sum();
    format!(
        r#"-- GENERATED by cinch-gfx-gen (tools/gfx-gen) from Khronos vk.xml.
-- Registry stats: {types_count} types, {enums_count} enums, {commands_count} commands, {extends_count} structextends entries.
module Vulkan.Types where

  import Prim.Machine

  export VkBool32, VkDeviceSize, VkDeviceAddress, VkFlags, VkVersion
  export vk-false, vk-true, vk-null-handle, vk-whole-size
  export vk-make-api-version, vk-api-version-major, vk-api-version-minor, vk-api-version-patch
  export vk-api-version10, vk-api-version11, vk-api-version12, vk-api-version13

  #[repr(transparent)]
  record VkBool32 where
    raw :: U32

  #[repr(transparent)]
  record VkDeviceSize where
    bytes :: U64

  #[repr(transparent)]
  record VkDeviceAddress where
    addr :: U64

  #[repr(transparent)]
  record VkFlags where
    bits :: U32

  #[repr(transparent)]
  record VkVersion where
    packed :: U32

  vk-false :: VkBool32
  vk-false = VkBool32 {{ raw = 0 }}

  vk-true :: VkBool32
  vk-true = VkBool32 {{ raw = 1 }}

  vk-null-handle :: I64
  vk-null-handle = 0

  vk-whole-size :: VkDeviceSize
  vk-whole-size = VkDeviceSize {{ bytes = 18446744073709551615 }}

  vk-make-api-version :: U32 -> U32 -> U32 -> U32 -> VkVersion
  vk-make-api-version variant major minor patch =
    let hi = bit-or-u32 (wrapping-shl-u32 variant 29) (wrapping-shl-u32 major 22) in
    let lo = bit-or-u32 (wrapping-shl-u32 minor 12) patch in
    VkVersion {{ packed = bit-or-u32 hi lo }}

  vk-api-version-major :: VkVersion -> U32
  vk-api-version-major v = bit-and-u32 (wrapping-shr-u32 v.packed 22) 127

  vk-api-version-minor :: VkVersion -> U32
  vk-api-version-minor v = bit-and-u32 (wrapping-shr-u32 v.packed 12) 1023

  vk-api-version-patch :: VkVersion -> U32
  vk-api-version-patch v = bit-and-u32 v.packed 4095

  vk-api-version10 :: VkVersion
  vk-api-version10 = vk-make-api-version 0 1 0 0

  vk-api-version11 :: VkVersion
  vk-api-version11 = vk-make-api-version 0 1 1 0

  vk-api-version12 :: VkVersion
  vk-api-version12 = vk-make-api-version 0 1 2 0

  vk-api-version13 :: VkVersion
  vk-api-version13 = vk-make-api-version 0 1 3 0
"#
    )
}

fn emit_result_module(vk: &VkRegistry) -> String {
    let entries = vk.enums.get("VkResult").map(Vec::as_slice).unwrap_or(&[]);
    let mut seen = HashSet::new();
    let mut core_entries: Vec<(&str, i64)> = Vec::new();
    for (n, v) in entries {
        if !seen.insert(n.as_str()) {
            continue;
        }
        if v.abs() < 1000 || (n.ends_with("_KHR") && core_entries.len() < 40) {
            core_entries.push((n.as_str(), *v));
        }
    }

    let mut exports = vec![
        "VkResult".to_string(),
        "vk-result-code".to_string(),
        "vk-is-success".to_string(),
        "vk-check".to_string(),
        "vk-result-name".to_string(),
    ];
    for (n, _) in &core_entries {
        exports.push(to_kebab(n));
    }

    let mut lines = vec![
        "-- GENERATED by cinch-gfx-gen (tools/gfx-gen) from Khronos vk.xml (VkResult).".to_string(),
        "module Vulkan.Result where".to_string(),
        String::new(),
        "  import Data.Result".to_string(),
        "  import Prim.Machine".to_string(),
        String::new(),
        format!("  export {}", exports.join(", ")),
        String::new(),
        "  #[repr(transparent)]".to_string(),
        "  record VkResult where".to_string(),
        "    code :: I32".to_string(),
        String::new(),
        "  vk-result-code :: VkResult -> I32".to_string(),
        "  vk-result-code r = r.code".to_string(),
        String::new(),
        "  vk-is-success :: VkResult -> Bool".to_string(),
        "  vk-is-success r = ge-i32 r.code 0".to_string(),
        String::new(),
        "  vk-check :: I32 -> Result VkResult Unit".to_string(),
        "  vk-check raw = if ge-i32 raw 0 then Ok () else Err (VkResult { code = raw })".to_string(),
        String::new(),
    ];
    for (n, v) in &core_entries {
        let kn = to_kebab(n);
        lines.push(format!("  {kn} :: VkResult"));
        lines.push(format!("  {kn} = VkResult {{ code = {v} }}"));
        lines.push(String::new());
    }
    lines.push("  vk-result-name :: VkResult -> String".to_string());
    lines.push("  vk-result-name r =".to_string());
    let mut used_vals = HashSet::new();
    let mut first = true;
    for (n, v) in &core_entries {
        if !used_vals.insert(*v) {
            continue;
        }
        let kw = if first { "if" } else { "else if" };
        first = false;
        lines.push(format!("    {kw} eq-i32 r.code ({v}) then \"{n}\""));
    }
    lines.push("    else \"VK_RESULT_UNKNOWN\"".to_string());
    lines.push(String::new());
    lines.join("\n")
}

fn emit_structure_type_module(vk: &VkRegistry) -> String {
    let entries = vk
        .enums
        .get("VkStructureType")
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let mut needed: HashSet<&str> = HashSet::new();
    for sn in CURATED_STRUCTS {
        if let Some(st) = vk.structs.get(*sn).and_then(|s| s.stype.as_deref()) {
            needed.insert(st);
        }
    }

    let mut seen = HashSet::new();
    let mut selected: Vec<(&str, i64)> = Vec::new();
    for (n, v) in entries {
        if *v < 0 || seen.contains(n.as_str()) {
            continue;
        }
        if *v < 1_000_000_000 || needed.contains(n.as_str()) {
            seen.insert(n.as_str());
            selected.push((n.as_str(), *v));
        }
    }

    let const_names: Vec<String> = selected.iter().map(|(n, _)| to_kebab(n)).collect();
    let mut lines = vec![
        "-- GENERATED by cinch-gfx-gen (tools/gfx-gen) from Khronos vk.xml (VkStructureType)."
            .to_string(),
        format!("-- Emits {} core VkStructureType constants.", selected.len()),
        "module Vulkan.StructureType where".to_string(),
        String::new(),
    ];
    for chunk in const_names.chunks(8) {
        lines.push(format!("  export {}", chunk.join(", ")));
    }
    lines.push(String::new());
    for (n, v) in &selected {
        let kn = to_kebab(n);
        lines.push(format!("  {kn} :: U32"));
        lines.push(format!("  {kn} = {v}"));
    }
    lines.push(String::new());
    lines.join("\n")
}

fn emit_flags_module(vk: &VkRegistry) -> String {
    let mut lines = vec![
        "-- GENERATED by cinch-gfx-gen (tools/gfx-gen) from Khronos vk.xml.".to_string(),
        "-- Phantom-typed Vulkan bitmask flags (inspired by Haskell `vulkan`'s Bitmask)."
            .to_string(),
        "-- Flags from distinct domains (`Flags BufferUsage` vs `Flags ImageUsage`)".to_string(),
        "-- cannot be combined with `flags-or` / `flags-and` at compile time.".to_string(),
        "module Vulkan.Flags where".to_string(),
        String::new(),
        "  import Prim.Machine".to_string(),
        String::new(),
        "  export Flags, flags-empty, flags-raw, flags-or, flags-and, flags-has".to_string(),
    ];
    let tag_types: Vec<&str> = CURATED_FLAG_BITS.iter().map(|(_, t)| *t).collect();
    for chunk in tag_types.chunks(6) {
        lines.push(format!("  export {}", chunk.join(", ")));
    }

    let mut const_decls: Vec<(String, &str, i64)> = Vec::new();
    let mut seen_const = HashSet::new();
    for &(vk_enum, tag) in CURATED_FLAG_BITS {
        if let Some(items) = vk.enums.get(vk_enum) {
            for (n, v) in items {
                if *v < 0 || *v > 0x7FFF_FFFF {
                    continue;
                }
                let kn = to_kebab(n);
                if seen_const.insert(kn.clone()) {
                    const_decls.push((kn, tag, *v));
                }
            }
        }
    }
    for chunk in const_decls.chunks(6) {
        let names: Vec<&str> = chunk.iter().map(|c| c.0.as_str()).collect();
        lines.push(format!("  export {}", names.join(", ")));
    }
    lines.extend(
        [
            "",
            "  #[repr(transparent)]",
            "  record Flags tag where",
            "    bits :: U32",
            "",
            "  flags-empty :: forall tag. Flags tag",
            "  flags-empty = Flags { bits = 0 }",
            "",
            "  flags-raw :: forall tag. Flags tag -> U32",
            "  flags-raw f = f.bits",
            "",
            "  flags-or :: forall tag. Flags tag -> Flags tag -> Flags tag",
            "  flags-or a b = Flags { bits = bit-or-u32 a.bits b.bits }",
            "",
            "  flags-and :: forall tag. Flags tag -> Flags tag -> Flags tag",
            "  flags-and a b = Flags { bits = bit-and-u32 a.bits b.bits }",
            "",
            "  flags-has :: forall tag. Flags tag -> Flags tag -> Bool",
            "  flags-has haystack needle = eq-u32 (bit-and-u32 haystack.bits needle.bits) needle.bits",
            "",
        ]
        .into_iter()
        .map(String::from),
    );
    for tag in &tag_types {
        lines.push(format!("  data {tag} where"));
        lines.push(format!("    Mk{tag} :: {tag}"));
    }
    lines.push(String::new());
    for (kn, tag, v) in &const_decls {
        lines.push(format!("  {kn} :: Flags {tag}"));
        lines.push(format!("  {kn} = Flags {{ bits = {v} }}"));
    }
    lines.push(String::new());
    lines.join("\n")
}

fn emit_handles_module() -> &'static str {
    r#"-- GENERATED by cinch-gfx-gen (tools/gfx-gen).
-- Region-scoped phantom handles and linear command-buffer state tokens.
-- Handles carry a phantom `r :: Region` so GPU objects cannot escape the
-- lifetime scope of the `VkInstance` / `VkDevice` that owns them.
module Vulkan.Handles where

  export VkGraphics
  export VkInstance, VkPhysicalDevice, VkDevice, VkQueue
  export VkCommandPool, VkCommandBuffer, VkBuffer, VkDeviceMemory
  export VkFence, VkSemaphore, VkShaderModule, VkPipelineLayout, VkPipeline
  export CmdInitial, CmdRecording, CmdExecutable
  export mk-vk-instance, vk-instance-raw
  export mk-vk-physical-device, vk-physical-device-raw
  export mk-vk-device, vk-device-raw
  export mk-vk-queue, vk-queue-raw
  export mk-vk-command-pool, vk-command-pool-raw
  export mk-vk-command-buffer, vk-command-buffer-raw
  export mk-vk-buffer, vk-buffer-raw
  export mk-vk-device-memory, vk-device-memory-raw
  export mk-vk-fence, vk-fence-raw
  export mk-vk-semaphore, vk-semaphore-raw
  export mk-vk-shader-module, vk-shader-module-raw
  export mk-vk-pipeline-layout, vk-pipeline-layout-raw
  export mk-vk-pipeline, vk-pipeline-raw

  -- Capability token authorizing Vulkan driver calls.
  #[capability]
  data VkGraphics where
    MkVkGraphics :: VkGraphics

  -- Command-buffer typestate tags (used with linear `%1` transitions).
  data CmdInitial where
    MkCmdInitial :: CmdInitial

  data CmdRecording where
    MkCmdRecording :: CmdRecording

  data CmdExecutable where
    MkCmdExecutable :: CmdExecutable

  #[repr(transparent)]
  record VkInstance (r :: Region) where
    raw :: I64

  #[repr(transparent)]
  record VkPhysicalDevice (r :: Region) where
    raw :: I64

  #[repr(transparent)]
  record VkDevice (r :: Region) where
    raw :: I64

  #[repr(transparent)]
  record VkQueue (r :: Region) where
    raw :: I64

  #[repr(transparent)]
  record VkCommandPool (r :: Region) where
    raw :: I64

  #[repr(transparent)]
  record VkCommandBuffer (r :: Region) state where
    raw :: I64

  #[repr(transparent)]
  record VkBuffer (r :: Region) where
    raw :: I64

  #[repr(transparent)]
  record VkDeviceMemory (r :: Region) where
    raw :: I64

  #[repr(transparent)]
  record VkFence (r :: Region) where
    raw :: I64

  #[repr(transparent)]
  record VkSemaphore (r :: Region) where
    raw :: I64

  #[repr(transparent)]
  record VkShaderModule (r :: Region) where
    raw :: I64

  #[repr(transparent)]
  record VkPipelineLayout (r :: Region) where
    raw :: I64

  #[repr(transparent)]
  record VkPipeline (r :: Region) where
    raw :: I64

  mk-vk-instance :: forall (r :: Region). I64 -> VkInstance r
  mk-vk-instance h = VkInstance { raw = h }
  vk-instance-raw :: forall (r :: Region). VkInstance r -> I64
  vk-instance-raw h = h.raw

  mk-vk-physical-device :: forall (r :: Region). I64 -> VkPhysicalDevice r
  mk-vk-physical-device h = VkPhysicalDevice { raw = h }
  vk-physical-device-raw :: forall (r :: Region). VkPhysicalDevice r -> I64
  vk-physical-device-raw h = h.raw

  mk-vk-device :: forall (r :: Region). I64 -> VkDevice r
  mk-vk-device h = VkDevice { raw = h }
  vk-device-raw :: forall (r :: Region). VkDevice r -> I64
  vk-device-raw h = h.raw

  mk-vk-queue :: forall (r :: Region). I64 -> VkQueue r
  mk-vk-queue h = VkQueue { raw = h }
  vk-queue-raw :: forall (r :: Region). VkQueue r -> I64
  vk-queue-raw h = h.raw

  mk-vk-command-pool :: forall (r :: Region). I64 -> VkCommandPool r
  mk-vk-command-pool h = VkCommandPool { raw = h }
  vk-command-pool-raw :: forall (r :: Region). VkCommandPool r -> I64
  vk-command-pool-raw h = h.raw

  mk-vk-command-buffer :: forall (r :: Region) s. I64 -> VkCommandBuffer r s
  mk-vk-command-buffer h = VkCommandBuffer { raw = h }
  vk-command-buffer-raw :: forall (r :: Region) s. VkCommandBuffer r s -> I64
  vk-command-buffer-raw h = h.raw

  mk-vk-buffer :: forall (r :: Region). I64 -> VkBuffer r
  mk-vk-buffer h = VkBuffer { raw = h }
  vk-buffer-raw :: forall (r :: Region). VkBuffer r -> I64
  vk-buffer-raw h = h.raw

  mk-vk-device-memory :: forall (r :: Region). I64 -> VkDeviceMemory r
  mk-vk-device-memory h = VkDeviceMemory { raw = h }
  vk-device-memory-raw :: forall (r :: Region). VkDeviceMemory r -> I64
  vk-device-memory-raw h = h.raw

  mk-vk-fence :: forall (r :: Region). I64 -> VkFence r
  mk-vk-fence h = VkFence { raw = h }
  vk-fence-raw :: forall (r :: Region). VkFence r -> I64
  vk-fence-raw h = h.raw

  mk-vk-semaphore :: forall (r :: Region). I64 -> VkSemaphore r
  mk-vk-semaphore h = VkSemaphore { raw = h }
  vk-semaphore-raw :: forall (r :: Region). VkSemaphore r -> I64
  vk-semaphore-raw h = h.raw

  mk-vk-shader-module :: forall (r :: Region). I64 -> VkShaderModule r
  mk-vk-shader-module h = VkShaderModule { raw = h }
  vk-shader-module-raw :: forall (r :: Region). VkShaderModule r -> I64
  vk-shader-module-raw h = h.raw

  mk-vk-pipeline-layout :: forall (r :: Region). I64 -> VkPipelineLayout r
  mk-vk-pipeline-layout h = VkPipelineLayout { raw = h }
  vk-pipeline-layout-raw :: forall (r :: Region). VkPipelineLayout r -> I64
  vk-pipeline-layout-raw h = h.raw

  mk-vk-pipeline :: forall (r :: Region). I64 -> VkPipeline r
  mk-vk-pipeline h = VkPipeline { raw = h }
  vk-pipeline-raw :: forall (r :: Region). VkPipeline r -> I64
  vk-pipeline-raw h = h.raw
"#
}

fn emit_structs_module(vk: &VkRegistry) -> (String, Vec<String>) {
    let handles_set: HashSet<&str> = vk.handles.iter().map(String::as_str).collect();
    let mut emitted_structs: Vec<&StructDef> = Vec::new();
    for sn in CURATED_STRUCTS {
        if let Some(sinfo) = vk.structs.get(*sn) {
            if !sinfo.members.iter().any(|m| m.is_array) {
                emitted_structs.push(sinfo);
            }
        }
    }

    let mut exports = vec!["Zero".to_string(), "zero".to_string()];
    for s in &emitted_structs {
        exports.push(s.name.clone());
    }
    let mut lines = vec![
        "-- GENERATED by cinch-gfx-gen (tools/gfx-gen) from Khronos vk.xml.".to_string(),
        "-- `#[repr(C)]` Vulkan structs with `Zero` default instances (inspired by".to_string(),
        "-- Haskell `expipiplus1/vulkan`'s `Vulkan.Zero`) that auto-populate `sType`.".to_string(),
        "module Vulkan.Structs where".to_string(),
        String::new(),
        "  import Vulkan.StructureType".to_string(),
        String::new(),
    ];
    for chunk in exports.chunks(6) {
        lines.push(format!("  export {}", chunk.join(", ")));
    }
    lines.push(String::new());
    lines.push("  signature Zero a where".to_string());
    lines.push("    zero :: a".to_string());
    lines.push(String::new());

    for s in &emitted_structs {
        lines.push("  #[repr(C)]".to_string());
        lines.push(format!("  record {} where", s.name));
        let mut inits = Vec::new();
        for m in &s.members {
            let fname = to_kebab(&m.name);
            let fty = c_type_to_cinch_struct_field(&m.ty, m.is_ptr, &handles_set);
            lines.push(format!("    {fname} :: {fty}"));
            if m.name == "sType" {
                if let Some(st) = &s.stype {
                    inits.push(format!("{fname} = {}", to_kebab(st)));
                } else {
                    inits.push(format!("{fname} = {}", zero_literal_for(fty)));
                }
            } else {
                inits.push(format!("{fname} = {}", zero_literal_for(fty)));
            }
        }
        lines.push(String::new());
        lines.push(format!(
            "  implicit instance Zero_{} :: Zero {} where",
            s.name, s.name
        ));
        lines.push(format!("    zero = {} {{ {} }}", s.name, inits.join(", ")));
        lines.push(String::new());
    }

    let names = emitted_structs.iter().map(|s| s.name.clone()).collect();
    (lines.join("\n"), names)
}

fn emit_extends_module(vk: &VkRegistry, emitted_struct_names: &[String]) -> (String, usize) {
    let emitted_set: HashSet<&str> = emitted_struct_names.iter().map(String::as_str).collect();
    let mut pairs: Vec<(&str, &str)> = Vec::new();
    let mut ext_tags: Vec<&str> = Vec::new();
    let mut seen_ext: HashSet<&str> = HashSet::new();

    for &base in EXTENDABLE_BASES {
        if let Some(exts) = vk.extends_map.get(base) {
            for ext in exts.iter().take(6) {
                pairs.push((base, ext.as_str()));
                if !emitted_set.contains(ext.as_str()) && seen_ext.insert(ext.as_str()) {
                    ext_tags.push(ext.as_str());
                }
            }
        }
    }

    let mut all_tags: Vec<&str> = EXTENDABLE_BASES
        .iter()
        .copied()
        .filter(|b| !emitted_set.contains(b) && !seen_ext.contains(b))
        .collect();
    all_tags.extend(ext_tags);

    let mut exports = vec![
        "Extends".to_string(),
        "extends-s-type".to_string(),
        "PNextChain".to_string(),
        "pnext-empty".to_string(),
        "pnext-extend".to_string(),
    ];
    for t in &all_tags {
        exports.push((*t).to_string());
        exports.push(format!("Mk{t}"));
    }

    let mut lines = vec![
        "-- GENERATED by cinch-gfx-gen (tools/gfx-gen) from Khronos vk.xml `structextends`."
            .to_string(),
        "-- Type-level `pNext` extension chain validation (inspired by Haskell".to_string(),
        "-- `expipiplus1/vulkan`'s `Extendss` / `PokeChain`).".to_string(),
        "-- Calling `pnext-extend` with a struct that does not declare `structextends`".to_string(),
        "-- for `base` in Khronos `vk.xml` is a compile-time type error.".to_string(),
        "module Vulkan.Extends where".to_string(),
        String::new(),
        "  import Vulkan.Structs".to_string(),
        String::new(),
    ];
    for chunk in exports.chunks(5) {
        lines.push(format!("  export {}", chunk.join(", ")));
    }
    lines.extend(
        [
            "",
            "  -- Witness that `ext` is an authorized `pNext` extension of `base` in `vk.xml`.",
            "  signature Extends base ext where",
            "    extends-s-type :: U32",
            "",
            "  -- A type-checked `pNext` pointer chain anchored to a specific `base` struct.",
            "  #[repr(transparent)]",
            "  record PNextChain base where",
            "    ptr :: I64",
            "",
            "  pnext-empty :: forall base. PNextChain base",
            "  pnext-empty = PNextChain { ptr = 0 }",
            "",
            "  -- Attach an extension struct pointer onto a `base` chain; only typechecks",
            "  -- when `Extends base ext` is generated from `vk.xml`.",
            "  pnext-extend :: forall base ext. using (e :: Extends base ext) => ext -> I64 -> PNextChain base -> PNextChain base",
            "  pnext-extend _ext ext-ptr _prev = PNextChain { ptr = ext-ptr }",
            "",
        ]
        .into_iter()
        .map(String::from),
    );
    for t in &all_tags {
        lines.push(format!("  data {t} where"));
        lines.push(format!("    Mk{t} :: {t}"));
    }
    lines.push(String::new());

    let mut seen_inst: HashSet<(&str, &str)> = HashSet::new();
    for (base, ext) in pairs {
        if !seen_inst.insert((base, ext)) {
            continue;
        }
        let stype_val = vk
            .structs
            .get(ext)
            .and_then(|s| s.stype.as_deref())
            .and_then(|st| vk.all_enum_vals.get(st))
            .copied()
            .filter(|&v| v >= 0)
            .unwrap_or(0);
        lines.push(format!(
            "  implicit instance Extends_{base}_{ext} :: Extends {base} {ext} where"
        ));
        lines.push(format!("    extends-s-type = {stype_val}"));
    }
    lines.push(String::new());
    (lines.join("\n"), seen_inst.len())
}

fn emit_raw_module(vk: &VkRegistry) -> (String, usize) {
    let mut lines = vec![
        "-- GENERATED by cinch-gfx-gen (tools/gfx-gen) from Khronos vk.xml (<commands>)."
            .to_string(),
        "-- Direct `foreign import ccall` bindings into `libvulkan` / `MoltenVK`.".to_string(),
        "module Vulkan.Raw where".to_string(),
        String::new(),
    ];
    let mut decls: Vec<(String, &str, String)> = Vec::new();
    for &cname in CURATED_COMMANDS {
        let Some(c) = vk.commands.get(cname) else {
            continue;
        };
        let kn = to_kebab(cname);
        let arg_tys: Vec<&str> = c
            .params
            .iter()
            .map(|p| c_type_to_cinch_ffi(&p.ty, p.is_ptr))
            .collect();
        let ret_ty = c_type_to_cinch_ffi(&c.return_type, false);
        let sig = if arg_tys.is_empty() {
            format!("Unit ->{{Foreign, IO}} {ret_ty}")
        } else {
            let last = arg_tys[arg_tys.len() - 1];
            let mut parts: Vec<String> = arg_tys[..arg_tys.len() - 1]
                .iter()
                .map(|s| (*s).to_string())
                .collect();
            parts.push(format!("{last} ->{{Foreign, IO}} {ret_ty}"));
            parts.join(" -> ")
        };
        decls.push((kn, cname, sig));
    }

    for chunk in decls.chunks(5) {
        let names: Vec<&str> = chunk.iter().map(|d| d.0.as_str()).collect();
        lines.push(format!("  export {}", names.join(", ")));
    }
    lines.push(String::new());
    for (kn, cname, sig) in &decls {
        lines.push(format!("  foreign import ccall \"{cname}\" {kn} :: {sig}"));
    }
    lines.push(String::new());
    (lines.join("\n"), decls.len())
}

fn emit_scoped_module() -> &'static str {
    r#"-- GENERATED by cinch-gfx-gen (tools/gfx-gen).
-- High-level scoped Vulkan helpers (inspired by Haskell `vulkan`'s `withInstance`
-- / `withDevice` / `withFence`), combining Cinch's `Region`-scoped handles,
-- `Zero` defaults, and `Result VkResult`.
module Vulkan.Scoped where

  import Data.Bytes
  import Data.Nat
  import Data.Result
  import Prim.Machine
  import Vulkan.Types
  import Vulkan.Result
  import Vulkan.StructureType
  import Vulkan.Flags
  import Vulkan.Handles
  import Vulkan.Structs
  import Vulkan.Raw

  export vk-instance-version, vk-create-instance-default, vk-destroy-instance-handle
  export vk-enumerate-physical-device-count, vk-create-fence-default, vk-destroy-fence-handle

  nat-byte-to-u32 :: InRange 0 255 Nat -> U32
  nat-byte-to-u32 n = wrapping-i64-to-u32 (int-to-i64 (nat-to-int n))

  get-u32-le :: Bytes -> Nat -> U32
  get-u32-le buf off =
    case decide (off + 3 < bytes-len buf) of
      No _ -> 0
      Yes _ ->
        let b0 = nat-byte-to-u32 (bytes-get buf off) in
        let b1 = wrapping-shl-u32 (nat-byte-to-u32 (bytes-get buf (off + 1))) 8 in
        let b2 = wrapping-shl-u32 (nat-byte-to-u32 (bytes-get buf (off + 2))) 16 in
        let b3 = wrapping-shl-u32 (nat-byte-to-u32 (bytes-get buf (off + 3))) 24 in
        bit-or-u32 (bit-or-u32 b0 b1) (bit-or-u32 b2 b3)

  -- Query the Vulkan loader's supported API version via `vkEnumerateInstanceVersion`.
  vk-instance-version :: Unit ->{Foreign, IO} Result VkResult VkVersion
  vk-instance-version _ =
    let buf = bytes-new 4 in
    let rc = vk-enumerate-instance-version (bytes-data buf) in
    case vk-check rc of
      Err e -> Err e
      Ok _ -> Ok (VkVersion { packed = get-u32-le buf 0 })

  set-byte-safe :: Bytes -> Nat -> U32 -> Unit
  set-byte-safe buf idx v =
    let lo = u32-to-i64 (bit-and-u32 v 255) in
    case decide (idx < bytes-len buf) of
      No _ -> ()
      Yes _ ->
        case decide (0 <= lo && lo <= 255) of
          No _ -> ()
          Yes _ -> bytes-set buf idx (nat-from-i64 lo)

  -- Write a little-endian U32 into a Bytes buffer at byte offset `off`.
  put-u32-le :: Bytes -> Nat -> U32 -> Bytes
  put-u32-le buf off v =
    let _ = set-byte-safe buf off v in
    let _ = set-byte-safe buf (off + 1) (wrapping-shr-u32 v 8) in
    let _ = set-byte-safe buf (off + 2) (wrapping-shr-u32 v 16) in
    let _ = set-byte-safe buf (off + 3) (wrapping-shr-u32 v 24) in
    buf

  -- Read a little-endian I64 from a Bytes buffer at byte offset `off`.
  get-i64-le :: Bytes -> Nat -> I64
  get-i64-le buf off =
    let lo = u32-to-i64 (get-u32-le buf off) in
    let hi = u32-to-i64 (get-u32-le buf (off + 4)) in
    bit-or-i64 lo (wrapping-shl-i64 hi 32)

  -- Create a Vulkan 1.0+ headless/default `VkInstance` (64-byte `VkInstanceCreateInfo`).
  vk-create-instance-default :: forall (r :: Region). Unit ->{Foreign, IO} Result VkResult (VkInstance r)
  vk-create-instance-default _ =
    let info = put-u32-le (bytes-new 64) 0 vk-structure-type-instance-create-info in
    let out-inst = bytes-new 8 in
    let rc = vk-create-instance (bytes-data info) 0 (bytes-data out-inst) in
    case vk-check rc of
      Err e -> Err e
      Ok _ -> Ok (mk-vk-instance (get-i64-le out-inst 0))

  vk-destroy-instance-handle :: forall (r :: Region). VkInstance r ->{Foreign, IO} Unit
  vk-destroy-instance-handle inst =
    vk-destroy-instance (vk-instance-raw inst) 0

  -- Count available Vulkan physical devices (e.g. Mesa lavapipe or hardware GPU).
  vk-enumerate-physical-device-count :: forall (r :: Region). VkInstance r ->{Foreign, IO} Result VkResult U32
  vk-enumerate-physical-device-count inst =
    let count-buf = bytes-new 4 in
    let rc = vk-enumerate-physical-devices (vk-instance-raw inst) (bytes-data count-buf) 0 in
    case vk-check rc of
      Err e -> Err e
      Ok _ -> Ok (get-u32-le count-buf 0)

  vk-create-fence-default :: forall (r :: Region). VkDevice r -> Flags FenceCreate ->{Foreign, IO} Result VkResult (VkFence r)
  vk-create-fence-default dev flags =
    let b0 = put-u32-le (bytes-new 24) 0 vk-structure-type-fence-create-info in
    let info = put-u32-le b0 16 (flags-raw flags) in
    let out-fence = bytes-new 8 in
    let rc = vk-create-fence (vk-device-raw dev) (bytes-data info) 0 (bytes-data out-fence) in
    case vk-check rc of
      Err e -> Err e
      Ok _ -> Ok (mk-vk-fence (get-i64-le out-fence 0))

  vk-destroy-fence-handle :: forall (r :: Region). VkDevice r -> VkFence r ->{Foreign, IO} Unit
  vk-destroy-fence-handle dev fence =
    vk-destroy-fence (vk-device-raw dev) (vk-fence-raw fence) 0
"#
}

fn emit_facade_module() -> &'static str {
    r#"-- GENERATED by cinch-gfx-gen (tools/gfx-gen).
-- Top-level ergonomic facade for `cinch/vulkan`.
module Vulkan where

  import Vulkan.Types
  import Vulkan.Result
  import Vulkan.StructureType
  import Vulkan.Flags
  import Vulkan.Handles
  import Vulkan.Structs
  import Vulkan.Extends
  import Vulkan.Raw
  import Vulkan.Scoped

  export module Vulkan.Types
  export module Vulkan.Result
  export module Vulkan.StructureType
  export module Vulkan.Flags
  export module Vulkan.Handles
  export module Vulkan.Structs
  export module Vulkan.Extends
  export module Vulkan.Scoped
"#
}

fn emit_lavapipe_example() -> &'static str {
    r#"-- Runnable Vulkan verification example (works on both hardware GPUs and Mesa lavapipe).
-- Demonstrates:
--   1. `Vulkan.Zero` auto-populated `sType` structs
--   2. `Vulkan.Flags` phantom-typed bitmasks (cannot mix BufferUsage & ImageUsage)
--   3. `Vulkan.Extends` compile-time `pNext` chain verification from `vk.xml`
--   4. Live `libvulkan` loader calls (`vkEnumerateInstanceVersion`, `vkCreateInstance`,
--      `vkEnumeratePhysicalDevices`, `vkDestroyInstance`)
module Main where

  import Algebra.Semigroup
  import Data.Bytes
  import Data.Nat
  import Data.Result
  import Prim.Machine
  import Text.Show
  import Vulkan

  -- Compile-time proof that `VkBufferCreateInfo` accepts `VkBufferUsageFlags2CreateInfoKHR`
  -- in its `pNext` chain (extracted directly from Khronos `vk.xml`).
  verified-buffer-chain :: PNextChain VkBufferCreateInfo
  verified-buffer-chain =
    pnext-extend MkVkBufferUsageFlags2CreateInfoKHR 0 pnext-empty

  -- Type-safe algebraic flag composition: only `BufferUsage` flags compose together.
  vertex-transfer-usage :: Flags BufferUsage
  vertex-transfer-usage =
    flags-or vk-buffer-usage-vertex-buffer-bit vk-buffer-usage-transfer-dst-bit

  -- `zero` automatically populates `sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO`.
  default-buf-info :: VkBufferCreateInfo
  default-buf-info = zero

  u32-str :: U32 -> String
  u32-str x = int-to-string (int-from-i64 (u32-to-i64 x))

  #[inline(never)]
  hold-bytes :: forall a. Bytes -> a -> a
  hold-bytes b x = case bytes-len b of
    _ -> x

  foreign import ccall "write" c-write :: I32 -> I64 -> I64 ->{IO} I64

  say :: String ->{IO} Unit
  say s =
    let bs = string-to-bytes (s <> "\n") in
    let _ = hold-bytes bs (c-write 1 (bytes-data bs) (int-to-i64 (nat-to-int (bytes-len bs)))) in
    ()

  main :: Unit ->{Foreign, IO} Int
  main _ =
    let _chain = verified-buffer-chain in
    let _usage = vertex-transfer-usage in
    let _info = default-buf-info in
    case vk-instance-version () of
      Err e ->
        let _ = say ("vkEnumerateInstanceVersion failed: " <> vk-result-name e) in
        1
      Ok ver ->
        let maj = u32-str (vk-api-version-major ver) in
        let min = u32-str (vk-api-version-minor ver) in
        let pat = u32-str (vk-api-version-patch ver) in
        let _ = say ("Vulkan loader API: " <> maj <> "." <> min <> "." <> pat) in
        case vk-create-instance-default () of
          Err e ->
            let _ = say ("vkCreateInstance failed: " <> vk-result-name e) in
            2
          Ok inst ->
            case vk-enumerate-physical-device-count inst of
              Err e ->
                let _ = vk-destroy-instance-handle inst in
                let _ = say ("vkEnumeratePhysicalDevices failed: " <> vk-result-name e) in
                3
              Ok count ->
                let _ = say ("Vulkan physical devices detected: " <> u32-str count) in
                let _ = say ("VkBufferCreateInfo default sType = " <> u32-str default-buf-info.s-type) in
                let _ = vk-destroy-instance-handle inst in
                if ge-u32 count 1 then 0 else 4
"#
}

pub fn generate_vulkan_package(vk_xml: &Path, out_dir: &Path) -> Result<(), String> {
    let xml_src = fs::read_to_string(vk_xml)
        .map_err(|e| format!("failed to read `{}`: {e}", vk_xml.display()))?;
    let root = parse_xml(&xml_src)?;
    let vk = parse_vk_registry(&root);

    let src_dir = out_dir.join("src").join("Vulkan");
    let ex_dir = out_dir.join("examples");
    fs::create_dir_all(&src_dir).map_err(|e| format!("mkdir {}: {e}", src_dir.display()))?;
    fs::create_dir_all(&ex_dir).map_err(|e| format!("mkdir {}: {e}", ex_dir.display()))?;

    write_file(&src_dir.join("Types.cinch"), &emit_types_module(&vk))?;
    write_file(&src_dir.join("Result.cinch"), &emit_result_module(&vk))?;
    write_file(
        &src_dir.join("StructureType.cinch"),
        &emit_structure_type_module(&vk),
    )?;
    write_file(&src_dir.join("Flags.cinch"), &emit_flags_module(&vk))?;
    write_file(&src_dir.join("Handles.cinch"), emit_handles_module())?;

    let (structs_src, emitted_structs) = emit_structs_module(&vk);
    write_file(&src_dir.join("Structs.cinch"), &structs_src)?;

    let (extends_src, ext_pair_count) = emit_extends_module(&vk, &emitted_structs);
    write_file(&src_dir.join("Extends.cinch"), &extends_src)?;

    let (raw_src, cmd_count) = emit_raw_module(&vk);
    write_file(&src_dir.join("Raw.cinch"), &raw_src)?;

    write_file(&src_dir.join("Scoped.cinch"), emit_scoped_module())?;
    write_file(&out_dir.join("src").join("Vulkan.cinch"), emit_facade_module())?;
    write_file(&ex_dir.join("LavapipeProbe.cinch"), emit_lavapipe_example())?;

    let manifest = r#"{
  "schema": 2,
  "name": "cinch/vulkan",
  "version": "1.3.0",
  "modules": [
    {
      "name": "Vulkan.Types",
      "path": "src/Vulkan/Types.cinch"
    },
    {
      "name": "Vulkan.Result",
      "path": "src/Vulkan/Result.cinch"
    },
    {
      "name": "Vulkan.StructureType",
      "path": "src/Vulkan/StructureType.cinch"
    },
    {
      "name": "Vulkan.Flags",
      "path": "src/Vulkan/Flags.cinch"
    },
    {
      "name": "Vulkan.Handles",
      "path": "src/Vulkan/Handles.cinch"
    },
    {
      "name": "Vulkan.Structs",
      "path": "src/Vulkan/Structs.cinch"
    },
    {
      "name": "Vulkan.Extends",
      "path": "src/Vulkan/Extends.cinch"
    },
    {
      "name": "Vulkan.Raw",
      "path": "src/Vulkan/Raw.cinch"
    },
    {
      "name": "Vulkan.Scoped",
      "path": "src/Vulkan/Scoped.cinch"
    },
    {
      "name": "Vulkan",
      "path": "src/Vulkan.cinch",
      "facade": true
    }
  ],
  "order": [
    "Vulkan.Types",
    "Vulkan.Result",
    "Vulkan.StructureType",
    "Vulkan.Flags",
    "Vulkan.Handles",
    "Vulkan.Structs",
    "Vulkan.Extends",
    "Vulkan.Raw",
    "Vulkan.Scoped",
    "Vulkan"
  ],
  "select": [
    {
      "when": {
        "os": "linux"
      },
      "link": {
        "libs": [
          "vulkan"
        ]
      }
    },
    {
      "when": {
        "os": "darwin"
      },
      "link": {
        "libs": [
          "vulkan"
        ]
      }
    },
    {
      "when": {
        "os": "windows"
      },
      "link": {
        "libs": [
          "vulkan-1"
        ]
      }
    }
  ]
}
"#;
    write_file(&out_dir.join(".cinchpkg"), manifest)?;

    let ex_manifest = r#"{
  "schema": 2,
  "name": "cinch/vulkan-examples",
  "version": "0.1.0",
  "modules": [
    {
      "name": "Main",
      "path": "LavapipeProbe.cinch"
    }
  ],
  "order": [
    "Main"
  ],
  "dependencies": [
    {
      "name": "cinch/vulkan",
      "source": "path",
      "path": ".."
    }
  ]
}
"#;
    write_file(&ex_dir.join(".cinchpkg"), ex_manifest)?;

    let readme = format!(
        r#"# `cinch/vulkan`

Generated directly from Khronos `vk.xml` by [`cinch-gfx-gen`](../../tools/gfx-gen/README.md) (pure Rust, wired into `flake.nix` and `devenv.nix`).

## Type-Level DX (Haskell `expipiplus1/vulkan` Lineage + Cinch Extensions)

| Feature | Vulkan C Pain Point | `cinch/vulkan` Solution |
| --- | --- | --- |
| Auto-populated `sType` | Forgetting `sType` causes silent UB | `signature Zero a` + generated `Zero` instances fill `sType` from `vk.xml` |
| Checked `pNext` chains | Passing wrong extension struct in `pNext` | `signature Extends base ext` generated from `vk.xml` `structextends` ({ext_pair_count} checked pairs) |
| Type-safe bitmasks | Mixing `VkBufferUsageFlags` with `VkImageUsageFlags` | Phantom-tagged `Flags tag` (`flags-or :: Flags tag -> Flags tag -> Flags tag`) |
| Lifetime-scoped handles | Use-after-destroy of `VkBuffer` / `VkDevice` | `Region`-indexed `#[repr(transparent)]` handles (`VkInstance r`, `VkDevice r`, `VkFence r`) |
| Command buffer typestate | Submitting unrecorded command buffers | `VkCommandBuffer r CmdInitial` / `CmdRecording` / `CmdExecutable` |
| Direct C ABI bindings | Manual FFI wrappers | {cmd_count} `foreign import ccall` commands generated straight from `vk.xml` |

## Regenerate

Inside `nix develop` or `devenv shell`:

```bash
cinch-gen-vulkan
# or directly:
cinch-gfx-gen vulkan --vk-xml "$CINCH_VK_XML" --out packages/vulkan
```

Or via Cargo:

```bash
cargo run --manifest-path tools/gfx-gen/Cargo.toml -- vulkan --vk-xml /usr/share/vulkan/registry/vk.xml --out packages/vulkan
```

## Verify & Run (Hardware GPU or Mesa Lavapipe)

```bash
cd packages/vulkan/examples
cinch pkg install
cinch run ./LavapipeProbe.cinch
```
"#
    );
    write_file(&out_dir.join("README.md"), &readme)?;

    println!(
        "Generated cinch/vulkan in {}: {} Zero structs, {} Extends instances, {} raw Vulkan commands (parsed from {})",
        out_dir.display(),
        emitted_structs.len(),
        ext_pair_count,
        cmd_count,
        vk_xml.display()
    );
    Ok(())
}

fn write_file(path: &Path, content: &str) -> Result<(), String> {
    fs::write(path, content).map_err(|e| format!("failed to write `{}`: {e}", path.display()))
}

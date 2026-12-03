//! `cinch-gfx-gen`: Pure-Rust Khronos Vulkan (`vk.xml`) and OpenGL
//! (`glcorearb.h`) package generator for Cinch.
//!
//! Zero external crate dependencies; wired directly into `flake.nix` and
//! `devenv.nix` as `cinch-gfx-gen` (with shell helpers `cinch-gen-vulkan`,
//! `cinch-gen-opengl`, and `cinch-gen-gfx`).

mod opengl;
mod vulkan;
mod xml;

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
cinch-gfx-gen: generate installable Cinch graphics packages from Khronos registries

usage:
  cinch-gfx-gen vulkan [--vk-xml <path>] [--out <dir>]
      Generate `cinch/vulkan` from Khronos `vk.xml`.
      Defaults: --vk-xml $CINCH_VK_XML (or /usr/share/vulkan/registry/vk.xml)
                --out packages/vulkan

  cinch-gfx-gen opengl [--gl-header <path>] [--out <dir>]
      Generate `cinch/opengl` from Khronos `glcorearb.h`.
      Defaults: --gl-header $CINCH_GL_HEADER (or /usr/include/GL/glcorearb.h)
                --out packages/opengl

  cinch-gfx-gen all [--vk-xml <path>] [--gl-header <path>] [--out-root <dir>]
      Generate both `cinch/vulkan` and `cinch/opengl` under <out-root> (default: packages).
";

fn default_vk_xml() -> PathBuf {
    env::var("CINCH_VK_XML")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/usr/share/vulkan/registry/vk.xml"))
}

fn default_gl_header() -> PathBuf {
    env::var("CINCH_GL_HEADER")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/usr/include/GL/glcorearb.h"))
}

fn run(args: &[String]) -> Result<(), String> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        print!("{USAGE}");
        return Ok(());
    }
    let sub = args[0].as_str();
    let mut vk_xml = default_vk_xml();
    let mut gl_header = default_gl_header();
    let mut out: Option<PathBuf> = None;
    let mut out_root = PathBuf::from("packages");

    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                return Ok(());
            }
            "--vk-xml" => {
                i += 1;
                vk_xml = PathBuf::from(
                    args.get(i)
                        .ok_or_else(|| "--vk-xml expects a path".to_string())?,
                );
            }
            "--gl-header" => {
                i += 1;
                gl_header = PathBuf::from(
                    args.get(i)
                        .ok_or_else(|| "--gl-header expects a path".to_string())?,
                );
            }
            "--out" | "-o" => {
                i += 1;
                out = Some(PathBuf::from(
                    args.get(i)
                        .ok_or_else(|| "--out expects a directory".to_string())?,
                ));
            }
            "--out-root" => {
                i += 1;
                out_root = PathBuf::from(
                    args.get(i)
                        .ok_or_else(|| "--out-root expects a directory".to_string())?,
                );
            }
            other => {
                return Err(format!("unknown argument `{other}`\n\n{USAGE}"));
            }
        }
        i += 1;
    }

    match sub {
        "vulkan" => {
            if !vk_xml.exists() {
                return Err(format!(
                    "vk.xml not found at `{}` (pass --vk-xml or set CINCH_VK_XML)",
                    vk_xml.display()
                ));
            }
            let target = out.unwrap_or_else(|| PathBuf::from("packages/vulkan"));
            vulkan::generate_vulkan_package(&vk_xml, &target)
        }
        "opengl" => {
            if !gl_header.exists() {
                return Err(format!(
                    "glcorearb.h not found at `{}` (pass --gl-header or set CINCH_GL_HEADER)",
                    gl_header.display()
                ));
            }
            let target = out.unwrap_or_else(|| PathBuf::from("packages/opengl"));
            opengl::generate_opengl_package(&gl_header, &target)
        }
        "all" => {
            if !vk_xml.exists() {
                return Err(format!(
                    "vk.xml not found at `{}` (pass --vk-xml or set CINCH_VK_XML)",
                    vk_xml.display()
                ));
            }
            if !gl_header.exists() {
                return Err(format!(
                    "glcorearb.h not found at `{}` (pass --gl-header or set CINCH_GL_HEADER)",
                    gl_header.display()
                ));
            }
            vulkan::generate_vulkan_package(&vk_xml, &out_root.join("vulkan"))?;
            opengl::generate_opengl_package(&gl_header, &out_root.join("opengl"))?;
            Ok(())
        }
        other => Err(format!(
            "unknown subcommand `{other}` (expected `vulkan`, `opengl`, or `all`)\n\n{USAGE}"
        )),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("cinch-gfx-gen: {msg}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kebab_naming_avoids_digit_hyphens_and_keywords() {
        assert_eq!(vulkan::to_kebab("VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO"), "vk-structure-type-buffer-create-info");
        assert_eq!(vulkan::to_kebab("VK_API_VERSION_1_3"), "vk-api-version13");
        assert_eq!(vulkan::to_kebab("sType"), "s-type");
        assert_eq!(vulkan::to_kebab("type"), "vk-type");
        assert_eq!(opengl::to_kebab("GL_TEXTURE_2D"), "gl-texture2d");
        assert_eq!(opengl::to_kebab("glClearColor"), "gl-clear-color");
    }

    #[test]
    fn xml_parser_handles_vk_snippets_comments_and_entities() {
        let doc = r#"<?xml version="1.0" encoding="UTF-8"?>
        <!-- Khronos header -->
        <registry>
          <types>
            <type category="struct" name="VkBufferCreateInfo">
              <member values="VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO"><type>VkStructureType</type> <name>sType</name></member>
              <member>const <type>void</type>* <name>pNext</name></member>
            </type>
          </types>
          <enums name="VkResult">
            <enum value="0" name="VK_SUCCESS" comment="ok &amp; fine"/>
            <enum value="-1" name="VK_ERROR_OUT_OF_HOST_MEMORY"/>
          </enums>
        </registry>"#;
        let root = xml::parse_xml(doc).expect("parse xml");
        assert_eq!(root.name, "registry");
        let enums = root.find_child("enums").expect("enums");
        assert_eq!(enums.attr("name"), Some("VkResult"));
        let first = enums.find_child("enum").expect("enum");
        assert_eq!(first.attr("comment"), Some("ok & fine"));
    }
}

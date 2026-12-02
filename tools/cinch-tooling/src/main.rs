use cinch_tooling::{bench,layout,module_build,profile,verification};
fn main(){
 let mut argv:Vec<String>=std::env::args().skip(1).collect();
 if argv.is_empty()||argv[0]=="--help" {println!("cinch-tooling module-build|verify-bootstrap|profile-build|bench-compiler|check-bootstrap-sources|check-compiler-layout|check-editor-sublime|check-editor-zed|generate-html-entities|audit-stdlib-surface|render-pem-consumer|render-pem-kernels [OPTIONS]");return;}
 let name=argv.remove(0);
 let result=match name.as_str(){
  "module-build"=>module_build::main(&argv),
  "verify-bootstrap"=>verification::main(&argv),
  "profile-build"=>profile::main(&argv),
  "profile-clang"=>profile::clang_main(&argv),
  "bench-compiler"=>bench::main(&argv),
  "check-bootstrap-sources"=>verification::check_sources(&argv),
  "check-compiler-layout"=>layout::main(&argv),
  "check-editor-sublime"=>cinch_tooling::editors::main(&argv,true),
  "check-editor-zed"=>cinch_tooling::editors::main(&argv,false),
  "generate-html-entities"=>cinch_tooling::html_entities::main(&argv),
  "audit-stdlib-surface"=>cinch_tooling::surface_audit::main(&argv),
  "stdlib-declarations"=>cinch_tooling::surface_audit::declarations_main(&argv),
  "render-pem-consumer"=>cinch_tooling::pem::main(&argv,false),
  "render-pem-kernels"=>cinch_tooling::pem::main(&argv,true),
  _=>Err(format!("unknown tool {name}")),
 };
 match result{Ok(code)=>std::process::exit(code),Err(error)=>{eprintln!("{name}: {error}");std::process::exit(if name=="module-build"||name=="check-bootstrap-sources"||name=="check-compiler-layout"{1}else{2});}}
}

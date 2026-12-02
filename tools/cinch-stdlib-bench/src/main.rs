//! Public-library benchmark driver and matched alternating comparison, using std only.
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs::{self, File};
use std::fmt::Write as _;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use cinch_bootstrap::{json::{self, Json}, sha256, stdlib_closure, sys};
type Result<T, E = String> = std::result::Result<T, E>;
const WORKLOADS: &[&str] = &[
    "hex-encode", "hex-decode", "base32-encode", "base32-decode", "base64-encode", "base64-decode", "adler32", "crc32", "crc32c", "crc64", "fnv32a", "fnv64a", "binary", "varint",
    "stream-copy-buffer", "stream-copy-discard", "stream-read-all", "ascii85-encode", "ascii85-decode", "ascii85-stream-encode", "ascii85-stream-decode",
    "utf16le-encode", "utf16le-decode", "utf16be-encode", "utf16be-decode", "word-add64", "word-mul64", "word-div64", "word-bits64", "word-load", "word-div64-proven", "fnv128", "fnv128a",
    "hex-append-encode", "hex-append-decode", "hex-into-encode", "hex-into-decode", "hex-dump", "hex-stream-encode", "hex-stream-decode", "hex-stream-dump", "hex-bytes-encode", "hex-prefix-decode",
    "ascii85-bytes-encode", "ascii85-into-encode", "ascii85-into-decode", "ascii85-prefix-decode", "ascii85-controls-decode", "ascii85-controls-prefix-decode", "ascii85-offset-decode",
    "fnv-state32", "fnv-state32a", "fnv-state64", "fnv-state64a", "fnv-state128", "fnv-state128a", "fnv-roundtrip32", "fnv-roundtrip32a", "fnv-roundtrip64", "fnv-roundtrip64a", "fnv-roundtrip128", "fnv-roundtrip128a", "fnv-stream32", "fnv-stream32a", "fnv-stream64", "fnv-stream64a", "fnv-stream128", "fnv-stream128a",
    "adler32-state", "adler32-roundtrip", "adler32-stream", "adler32-stream4096", "crc64-table", "crc64-state", "crc64-roundtrip", "crc64-stream", "crc64-stream4096", "crc64-table-build",
    "sha256", "sha224", "sha256-state", "sha224-state", "sha256-roundtrip", "sha224-roundtrip", "sha256-stream", "sha224-stream", "sha256-stream4096", "sha224-stream4096", "sha256-runtime",
];
fn s(v: impl Into<String>) -> Json { Json::Str(v.into()) }
fn n(v: usize) -> Json { Json::Int(v as i128) }
fn io<T>(r: std::io::Result<T>) -> Result<T> { r.map_err(|e| e.to_string()) }
fn digest(p: &Path) -> Result<String> { sha256::file_hash(p).map_err(|e| e.to_string()) }
fn doc(p: &Path) -> Result<Json> { json::parse(&io(fs::read_to_string(p))?).map_err(|e| e.to_string()) }
fn field<'a>(j: &'a Json, k: &str) -> Result<&'a Json> { j.get(k).ok_or_else(|| format!("missing report field {k}")) }
fn text<'a>(j: &'a Json, k: &str) -> Result<&'a str> { field(j,k)?.as_str().ok_or_else(|| format!("invalid report field {k}")) }
fn obj(entries: impl IntoIterator<Item=(&'static str, Json)>) -> Json { json::obj(entries) }
fn put(j: &mut Json, k: &str, v: Json) { j.as_object_mut().unwrap().insert(k.into(),v); }
fn array(values: &[u64]) -> Json { Json::Array(values.iter().map(|v| Json::Int(*v as i128)).collect()) }
fn median(values: &[u64]) -> f64 { let mut v=values.to_vec(); v.sort_unstable(); let m=v.len()/2; if v.len()%2==0 {(v[m-1] as f64+v[m] as f64)/2.0} else {v[m] as f64} }

#[derive(Default)]
struct Args { values: BTreeMap<String,Vec<String>>, flags: BTreeSet<String> }
impl Args {
    fn parse(input: &[String]) -> Result<Self> {
        let single=["compiler","opt-level","iterations","samples","warmup","output","reference-go","cpu","label","artifacts","before","after"];
        let lists=["sizes","workloads","source-override"];
        let mut a=Self::default(); let mut i=0;
        while i<input.len() {
            let key=input[i].strip_prefix("--").ok_or_else(|| format!("unexpected argument {}",input[i]))?;
            if key=="compiler-change" { a.flags.insert(key.into()); i+=1; continue; }
            if !single.contains(&key) && !lists.contains(&key) { return Err(format!("unknown option --{key}")); }
            i+=1; let start=i;
            if single.contains(&key) { if i<input.len() && !input[i].starts_with("--") { i+=1; } }
            else { while i<input.len() && !input[i].starts_with("--") { i+=1; } }
            if i==start {return Err(format!("--{key} requires a value"));}
            if key=="source-override" {a.values.entry(key.into()).or_default().extend_from_slice(&input[start..i]);}
            else if a.values.insert(key.into(),input[start..i].to_vec()).is_some() { return Err(format!("duplicate --{key}")); }
        } Ok(a)
    }
    fn get<'a>(&'a self,k:&str,default:&'a str)-> &'a str { self.values.get(k).map(|v|v[0].as_str()).unwrap_or(default) }
    fn required(&self,k:&str)->Result<&str>{self.values.get(k).map(|v|v[0].as_str()).ok_or_else(||format!("--{k} is required"))}
    fn number(&self,k:&str,default:usize)->Result<usize>{self.get(k,&default.to_string()).parse().map_err(|_|format!("--{k} must be nonnegative"))}
    fn sizes(&self)->Result<Vec<usize>>{self.values.get("sizes").cloned().unwrap_or_else(||vec!["32".into(),"1024".into(),"16384".into()]).iter().map(|v|v.parse().map_err(|_|"sizes must be nonnegative".into())).collect()}
    fn workloads(&self,required:bool)->Result<Vec<String>>{
        if required && !self.values.contains_key("workloads"){return Err("--workloads is required".into())}
        let v=self.values.get("workloads").cloned().unwrap_or_else(||WORKLOADS.iter().map(|v|v.to_string()).collect());
        for w in &v {if !WORKLOADS.contains(&w.as_str()){return Err(format!("unknown workload {w}"))}} Ok(v)
    }
}

// Use files rather than unread pipes: a verbose compiler cannot deadlock the timeout loop.
fn run(cmd: &mut Command, timeout: u64) -> Result<String> {
    let temp=io(sys::TempDir::new("stdlib-command-"))?;
    let out=temp.path().join("stdout"); let err=temp.path().join("stderr");
    let mut child=io(cmd.stdout(Stdio::from(io(File::create(&out))?)).stderr(Stdio::from(io(File::create(&err))?)).spawn())?;
    let start=Instant::now();
    let status=loop {
        if let Some(status)=io(child.try_wait())? {break status}
        if start.elapsed()>Duration::from_secs(timeout) {let _=child.kill(); let _=child.wait(); return Err(format!("command timed out after {timeout}s: {cmd:?}"))}
        thread::sleep(Duration::from_millis(2));
    };
    if !status.success(){return Err(format!("command failed ({status}): {cmd:?}\n{}",io(fs::read_to_string(err))?))}
    io(fs::read_to_string(out))
}
fn sample(exe:&Path,workload:&str,size:usize,iterations:usize)->Result<(u64,u64)> {
    let output=run(Command::new(exe).args([workload,&size.to_string(),&iterations.to_string()]).env("GOMAXPROCS","1").env("GOTELEMETRY","off"),120)?;
    let mut fields = output.split_whitespace();
    let elapsed = fields.next().ok_or("missing elapsed time")?
        .parse().map_err(|_| "invalid elapsed time")?;
    let checksum = fields.next().ok_or("missing checksum")?
        .parse().map_err(|_| "invalid checksum")?;
    if fields.next().is_some() {
        return Err(format!("invalid benchmark output {output:?}"));
    }
    Ok((elapsed, checksum))
}
fn driver()->String {
    let template = include_str!("../../../tooling/stdlib-bench.cinch");
    let mut parts = template.split("__CODE_");
    let mut source = String::with_capacity(template.len());
    source.push_str(parts.next().unwrap());
    for part in parts {
        let (name, rest) = part.split_once("__").expect("terminated workload placeholder");
        let code = WORKLOADS.iter().position(|known| *known == name)
            .expect("known workload placeholder");
        write!(source, "{code}").unwrap();
        source.push_str(rest);
    }
    let mut resolver="  -- | Resolve a validated workload name outside the measured interval.\n  workload-code :: String -> U32\n  workload-code mode =\n".to_string();
    for (code,name) in WORKLOADS.iter().enumerate(){
        writeln!(resolver, "    {} mode == \"{name}\" then {code}", if code == 0 { "if" } else { "else if" }).unwrap();
    }
    resolver.push_str("    else 4294967295\n\n  -- | Time only the repeated workload");
    source.replace("  -- | Time only the repeated workload",&resolver)
}
fn closure(root:&Path,source:&str,overrides:&BTreeMap<String,PathBuf>)->Result<BTreeMap<String,PathBuf>> {
    let base=stdlib_closure::base_package_modules(root)?;
    let mut found=BTreeMap::new(); let mut queue=vec![source.to_string()];
    while let Some(src)=queue.pop(){for module in stdlib_closure::imported_modules(src.as_bytes()){
        if base.contains(&module)||found.contains_key(&module){continue}
        let p=overrides.get(&module).cloned().unwrap_or_else(||root.join("seed/prelude").join(format!("{}.cinch",module.replace('.',"/"))));
        let src=io(fs::read_to_string(&p)).map_err(|e|format!("missing source dependency {module}: {e}"))?;
        found.insert(module,p); queue.push(src);
    }}
    for name in overrides.keys(){if !found.contains_key(name){return Err(format!("source override is not reachable: {name}"))}}
    Ok(found)
}
fn walk(p:&Path,out:&mut Vec<PathBuf>,extension:Option<&str>)->Result<()> {
    for entry in io(fs::read_dir(p))? {let p=io(entry)?.path();if p.is_dir(){walk(&p,out,extension)?}else if extension.map_or(p.extension().is_some(),|e|p.extension().and_then(|s|s.to_str())==Some(e)){out.push(p)}} Ok(())
}
fn source_digest(root:&Path,mut paths:Vec<PathBuf>)->Result<String>{
    paths.sort();
    let mut hash = sha256::Sha256::new();
    let mut buffer = [0u8; 65536];
    for path in paths {
        hash.update(path.strip_prefix(root).map_err(|e| e.to_string())?.to_string_lossy().as_bytes());
        hash.update(&[0]);
        let mut file = io(File::open(path))?;
        loop {
            let count = io(file.read(&mut buffer))?;
            if count == 0 { break; }
            hash.update(&buffer[..count]);
        }
        hash.update(&[0]);
    }
    Ok(hash.hexdigest())
}
#[cfg(target_os="linux")]
fn affinity(cpu:Option<usize>)->Result<Json>{
    unsafe extern "C" {fn sched_getaffinity(pid:i32,size:usize,mask:*mut u8)->i32;fn sched_setaffinity(pid:i32,size:usize,mask:*const u8)->i32;}
    let mut mask=[0u8;128];if unsafe{sched_getaffinity(0,mask.len(),mask.as_mut_ptr())}!=0{return Err(std::io::Error::last_os_error().to_string())}
    if let Some(cpu)=cpu {if cpu>=1024||mask[cpu/8]&(1<<(cpu%8))==0{return Err("--cpu must name an allowed CPU".into())}mask.fill(0);mask[cpu/8]|=1<<(cpu%8);if unsafe{sched_setaffinity(0,mask.len(),mask.as_ptr())}!=0{return Err(std::io::Error::last_os_error().to_string())}}
    Ok(Json::Array((0..1024).filter(|c|mask[c/8]&(1<<(c%8))!=0).map(n).collect()))
}
#[cfg(not(target_os="linux"))]
fn affinity(cpu:Option<usize>)->Result<Json>{if cpu.is_some(){Err("--cpu requires a host with CPU affinity support".into())}else{Ok(Json::Null)}}
fn cpu(a:&Args)->Result<Json>{affinity(a.values.get("cpu").map(|v|v[0].parse().map_err(|_|"--cpu must be nonnegative")).transpose()?)}
fn reference_workload(w:&str)->bool{["hex-","ascii85-","utf16","word-","fnv128","fnv-","adler32","crc64","sha256","sha224"].iter().any(|p|w.starts_with(p))}
fn write_report(p:&Path,j:&Json)->Result<()> {if let Some(parent)=p.parent().filter(|p|!p.as_os_str().is_empty()){io(fs::create_dir_all(parent))?}io(fs::write(p,format!("{}\n",j.to_pretty_indent(2))))}
fn repository_identity(root: &Path) -> Result<(String, bool)> {
    let (revision, changes) = if root.join(".jj/repo").is_file() {
        (
            run(Command::new("jj").args(["log", "-r", "@", "--no-graph", "-T", "commit_id"]).current_dir(root), 300)?,
            run(Command::new("jj").args(["diff", "--summary"]).current_dir(root), 300)?,
        )
    } else {
        (
            run(Command::new("git").args(["rev-parse", "HEAD"]).current_dir(root), 300)?,
            run(Command::new("git").args(["-c", "core.fsmonitor=false", "status", "--porcelain"]).current_dir(root), 300)?,
        )
    };
    Ok((revision.trim().to_string(), !changes.trim().is_empty()))
}
fn benchmark(a:&Args)->Result<()> {
    let root=sys::find_repo_root(); let sizes=a.sizes()?; let workloads=a.workloads(false)?;
    let (revision, dirty) = repository_identity(&root)?;
    let iterations=a.number("iterations",32)?;let samples=a.number("samples",5)?;let warmup=a.number("warmup",1)?;
    if iterations==0||samples==0{return Err("iterations/samples must be positive".into())}
    let opt=a.number("opt-level",2)?;if opt>3{return Err("--opt-level must be 0..3".into())}
    let output=PathBuf::from(a.required("output")?); let affinity=cpu(a)?;
    let compiler=io(fs::canonicalize(a.get("compiler",root.join("seed/target/debug/cinch").to_str().unwrap())))?;
    let source=driver();let mut overrides=BTreeMap::new();
    for arg in a.values.get("source-override").into_iter().flatten(){let (name,file)=arg.split_once('=').ok_or("override must be MODULE=PATH")?;
        if name.is_empty()||!name.as_bytes()[0].is_ascii_uppercase()||!name.bytes().all(|c|c.is_ascii_alphanumeric()||c==b'_'||c==b'.')||overrides.contains_key(name){return Err("invalid or duplicate source override".into())}
        let p=io(fs::canonicalize(file))?;let body=io(fs::read_to_string(&p))?;
        if !body.lines().any(|line| {
            let mut words = line.split_whitespace();
            words.next() == Some("module") && words.next() == Some(name) && words.next() == Some("where")
        }) { return Err(format!("override must declare module {name}")); }
        overrides.insert(name.into(), p);
    }
    let closure=closure(&root,&source,&overrides)?; let temp=io(sys::TempDir::new("cinch-stdlib-bench-"))?;let work=temp.path();
    let frozen=work.join("compiler");io(fs::copy(&compiler,&frozen))?;
    let mut compiler_files=Vec::new();walk(&root.join("seed/src"),&mut compiler_files,Some("rs"))?;compiler_files.extend([root.join("seed/Cargo.toml"),root.join("seed/Cargo.lock"),root.join("seed/build.rs")]);
    let mut runtime_files=Vec::new();walk(&root.join("seed/runtime/src"),&mut runtime_files,None)?;runtime_files.push(root.join("seed/runtime/Cargo.toml"));
    let sources=Json::Object(closure.iter().map(|(k,p)|Ok((k.clone(),s(digest(p)?)))).collect::<Result<_>>()?);
    let override_doc=Json::Object(overrides.iter().map(|(k,p)|Ok((k.clone(),obj([("path",s(p.to_string_lossy())),("sha256",s(digest(p)?))])))).collect::<Result<_>>()?);
    let clang=env::var("CINCH_CLANG").unwrap_or_else(|_|"clang".into());
    let cpu_name=fs::read_to_string("/proc/cpuinfo").ok().and_then(|s|s.lines().find_map(|l|l.strip_prefix("model name").and_then(|l|l.split_once(':')).map(|(_,v)|v.trim().to_string()))).unwrap_or_else(||env::consts::ARCH.into());
    let mut report=obj([
        ("format",n(1)),("opt_level",n(opt)),("label",s(a.get("label",""))),
        ("commit",s(revision)),
        ("compiler_path",s(compiler.to_string_lossy())),("compiler_sha256",s(digest(&frozen)?)),
        ("compiler_source_sha256",s(source_digest(&root,compiler_files)?)),("runtime_source_sha256",s(source_digest(&root,runtime_files)?)),
        ("runner_sha256",s(sha256::digest(include_bytes!("main.rs")))),("driver_sha256",s(sha256::digest(source.as_bytes()))),
        ("working_tree_dirty",Json::Bool(dirty)),
        ("sources",sources),("source_overrides",override_doc),("platform",s(run(Command::new("uname").arg("-a"),300)?.trim())),("machine",s(env::consts::ARCH)),("cpu",s(cpu_name)),("cpu_affinity",affinity),
        ("clang",s(run(Command::new(&clang).arg("--version"),300)?.lines().next().unwrap_or(""))),
        ("timing",s("runtime monotonic clock around operation loop; preparation, startup and output excluded")),
        ("measurement",s("public API pipeline; encoding includes conversion to observable bytes; text decoders include bytes-to-text conversion; stream operations include adapter construction")),
        ("iterations",n(iterations)),("warmup_processes",n(warmup)),
    ]);
    for (name,path) in &closure{io(fs::copy(path,work.join(format!("{name}.cinch"))))?;}
    io(fs::write(work.join("Main.cinch"),&source))?;let executable=work.join("bench");
    run(Command::new(&frozen).arg("build").arg(work.join("Main.cinch")).arg("-o").arg(&executable).args(["--opt-level",&opt.to_string()]).current_dir(work),300)?;
    put(&mut report,"executable_sha256",s(digest(&executable)?));put(&mut report,"llvm_sha256",s(digest(&executable.with_extension("ll"))?));
    let reference=if let Some(go)=a.values.get("reference-go") {
        let go=io(fs::canonicalize(&go[0]))?;let reference=work.join("reference");let reference_source=root.join("tooling/bench_stdlib_reference.go");
        let mut cmd=Command::new(&go);cmd.arg("build").arg("-o").arg(&reference).arg(&reference_source).current_dir(&root).envs([("GOCACHE","/tmp/cinch-go-benchmark-cache"),("GOTELEMETRY","off"),("GOMAXPROCS","1")]);run(&mut cmd,300)?;
        put(&mut report,"reference",obj([("sdk",s(run(Command::new(&go).arg("version").env("GOTELEMETRY","off"),300)?.trim())),("source_sha256",s(digest(&reference_source)?)),("executable_sha256",s(digest(&reference)?)),("GOMAXPROCS",s("1")),("workloads",Json::Array(WORKLOADS.iter().filter(|w|reference_workload(w)).map(|w|s(*w)).collect())),("scope",s("Equivalent public API results and observable checksums; allocation and immutable string semantics differ"))]));Some(reference)
    }else{None};
    if let Some(paths)=a.values.get("artifacts") {let artifacts=sys::resolve_path(Path::new(&paths[0]));io(fs::create_dir_all(&artifacts))?;io(fs::copy(&executable,artifacts.join("bench")))?;io(fs::copy(executable.with_extension("ll"),artifacts.join("bench.ll")))?;io(fs::write(artifacts.join("Main.cinch"),&source))?;if let Some(p)=&reference{io(fs::copy(p,artifacts.join("reference")))?;}run(Command::new(&clang).arg(format!("-O{opt}")).args(["-S","-x","ir"]).arg(artifacts.join("bench.ll")).arg("-o").arg(artifacts.join("bench.s")),300)?;put(&mut report,"artifacts",s(artifacts.to_string_lossy()));}
    let mut results=Vec::new();
    for workload in workloads {for &size in &sizes {
        let mut times=Vec::new();let mut checksum=None;
        for index in 0..warmup+samples {let (time,sum)=sample(&executable,&workload,size,iterations)?;if index>=warmup{if checksum.is_some_and(|old|old!=sum){return Err(format!("nondeterministic result for {workload}/{size}"))}checksum=Some(sum);times.push(time);}}
        let median=median(&times);let mut item=obj([("workload",s(&workload)),("raw_input_bytes",n(size)),("samples_ns",array(&times)),("checksum",Json::Int(checksum.unwrap() as i128)),("median_ns_per_operation",Json::Float(median/iterations as f64)),("raw_mib_per_second",if median>0.0&&size>0&&workload!="binary"&&workload!="varint"&&!workload.starts_with("word-"){Json::Float(size as f64*iterations as f64*1e9/median/1048576.0)}else{Json::Null})]);
        if let Some(reference)=&reference {if reference_workload(&workload) {let mut times=Vec::new();for index in 0..warmup+samples {let(time,sum)=sample(reference,&workload,size,iterations)?;if Some(sum)!=checksum{return Err(format!("reference checksum mismatch for {workload}/{size}"))}if index>=warmup{times.push(time)}}put(&mut item,"reference_samples_ns",array(&times));put(&mut item,"reference_median_ns_per_operation",Json::Float(self::median(&times)/iterations as f64));}}
        println!("{workload:16} {size:6} bytes {:12.1} ns/op",median/iterations as f64);results.push(item);
    }}
    put(&mut report,"results",Json::Array(results));write_report(&output,&report)
}
fn compare(a:&Args)->Result<()> {
    let before=PathBuf::from(a.required("before")?);let after=PathBuf::from(a.required("after")?);let output=PathBuf::from(a.required("output")?);
    let reports=[doc(&before)?,doc(&after)?];let workloads=a.workloads(true)?;let sizes=a.sizes()?;let iterations=a.number("iterations",256)?;let count=a.number("samples",9)?;
    if iterations==0||count==0{return Err("iterations/samples must be positive".into())}
    let affinity = if a.values.contains_key("cpu") { cpu(a)? } else {
        // Preserve the original Linux comparison's default CPU pin.
        affinity(if cfg!(target_os = "linux") { Some(0) } else { None })?
    };
    let compiler_change=a.flags.contains("compiler-change");
    let mut matched=vec!["runtime_source_sha256","driver_sha256","opt_level"];
    if compiler_change{matched.push("sources")}else{matched.extend(["compiler_sha256","compiler_source_sha256"])}
    let mut report=obj([("format",n(1)),("description",s(if compiler_change{"Alternating retained executables with matched library, driver, optimization and runtime sources; explicit compiler comparison"}else{"Alternating retained executables with matched compiler, driver, optimization and runtime sources"})),("iterations",n(iterations)),("cpu",field(&reports[0],"cpu")?.clone()),("cpu_affinity",affinity),("warmup_processes_per_case",n(1))]);
    for key in matched{if field(&reports[0],key)?!=field(&reports[1],key)?{return Err(format!("unmatched compilation input: {key}"))}put(&mut report,key,field(&reports[0],key)?.clone());}
    let mut executables=Vec::new();let mut inputs=BTreeMap::new();let mut compilers=BTreeMap::new();
    for (i,label) in ["before","after"].iter().enumerate(){let entry=&reports[i];let artifacts=PathBuf::from(text(entry,"artifacts")?);let exe=artifacts.join("bench");let hash=digest(&exe)?;let llvm=digest(&artifacts.join("bench.ll"))?;
        if hash!=text(entry,"executable_sha256")?||llvm!=text(entry,"llvm_sha256")?{return Err(format!("retained {label} executable or LLVM no longer matches input report"))}
        inputs.insert(label.to_string(),obj([("report",s(if i==0{before.to_string_lossy()}else{after.to_string_lossy()})),("sources",field(entry,"sources")?.clone()),("executable_sha256",s(hash)),("llvm_sha256",s(llvm))]));
        if compiler_change{compilers.insert(label.to_string(),obj([("compiler_sha256",field(entry,"compiler_sha256")?.clone()),("compiler_source_sha256",field(entry,"compiler_source_sha256")?.clone())]));}executables.push(exe);
    }
    put(&mut report,"inputs",Json::Object(inputs));if compiler_change{put(&mut report,"compilers",Json::Object(compilers));}
    let mut results=Vec::new();for workload in workloads{for &size in &sizes {
        for exe in &executables {sample(exe,&workload,size,iterations)?;}
        let mut times=[Vec::new(),Vec::new()];let mut checksum=None;
        for i in 0..count {for j in if i%2==0{[0,1]}else{[1,0]} {let(time,sum)=sample(&executables[j],&workload,size,iterations)?;if checksum.is_some_and(|old|old!=sum){return Err(format!("output mismatch for {workload}/{size}"))}checksum=Some(sum);times[j].push(time)}}
        let medians=[median(&times[0])/iterations as f64,median(&times[1])/iterations as f64];if medians[1]==0.0{return Err("cannot compare zero-duration samples".into())}
        let ratio=medians[0]/medians[1];results.push(obj([("workload",s(&workload)),("raw_input_bytes",n(size)),("checksum",Json::Int(checksum.unwrap() as i128)),("samples_ns",obj([("before",array(&times[0])),("after",array(&times[1]))])),("median_ns_per_operation",obj([("before",Json::Float(medians[0])),("after",Json::Float(medians[1]))])),("before_over_after",Json::Float(ratio))]));println!("{workload} {size}: {ratio:.3}x");
    }}put(&mut report,"results",Json::Array(results));write_report(&output,&report)
}
fn main(){let mut args=env::args().skip(1).collect::<Vec<_>>();if args.iter().any(|a|a=="--help"||a=="-h"){println!("cinch-stdlib-bench [compare] --output REPORT [--compiler CINCH] [--workloads NAME...] [--sizes N...] [--iterations N] [--samples N] [--warmup N] [--source-override MODULE=PATH] [--reference-go GO] [--cpu N] [--label LABEL] [--artifacts DIR]\ncompare requires --before REPORT --after REPORT --workloads NAME... [--compiler-change]");return}
    let is_compare=args.first().is_some_and(|s|s=="compare");if is_compare{args.remove(0);}let result=Args::parse(&args).and_then(|a|if is_compare{compare(&a)}else{benchmark(&a)});if let Err(e)=result{eprintln!("stdlib-bench: {e}");std::process::exit(1)}
}
#[cfg(test)]mod tests{use super::*;
    #[test]fn workload_placeholders_are_fully_resolved(){let d=driver();assert!(!d.contains("__CODE_"));assert!(d.contains("workload-code mode ="));for w in WORKLOADS{assert!(d.contains(&format!("mode == \"{w}\"")))}}
    #[test]fn median_preserves_even_sample_half(){assert_eq!(median(&[9,2,3,4]),3.5);assert_eq!(median(&[4,1,9]),4.0)}
    #[test]fn rejects_invalid_arguments(){assert!(Args::parse(&["--sizes".into()]).is_err());assert!(Args::parse(&["--unknown".into(),"3".into()]).is_err());assert!(Args::parse(&["--sizes".into(),"-1".into()]).unwrap().sizes().is_err());}
}

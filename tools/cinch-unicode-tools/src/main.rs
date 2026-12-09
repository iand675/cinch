use cinch_unicode_tools::{importer,model,read_json,render,root,Json,Result};
use std::collections::BTreeMap;
use std::io::{Read,Write};
use std::path::{Path,PathBuf};

fn write_or_check(path:&Path,text:&str,check:bool,message:&str) -> Result<()> {
    if check {if std::fs::read(path).ok().as_deref()!=Some(text.as_bytes()) {return Err(message.into());}}
    else {if let Some(parent)=path.parent() {std::fs::create_dir_all(parent).map_err(|e|e.to_string())?;}std::fs::write(path,text).map_err(|e|e.to_string())?;}Ok(())
}
fn run() -> Result<()> {
    let mut args=std::env::args().skip(1);let command=args.next().ok_or("expected import, tables, names, utf8, utf8-text, utf8-span, unicode-catalog, unicode-edges, unicode-kernel, groups, candidate or render-words")?;
    if command=="--help" || command=="help" {println!("cinch-unicode-tools COMMAND [OPTIONS]\n  import --sdk DIR --output JSON [--check]\n  tables --data JSON --module CINCH --manifest JSON [--check]\n  names --data JSON --layout JSON --module CINCH [--check]\n  utf8 | utf8-text | utf8-span | unicode-catalog | unicode-edges | unicode-kernel\n  groups                         JSON text-consumer selection names\n  render-words NAME BITS          JSON integer-array stdin, source stdout\n  candidate --output DIR [--baseline CINCH] [--class-only]\nPaths default to checked-in files under CINCH_ROOT or the discovered repository.");return Ok(());}
    if command=="render-words" {
        let name=args.next().ok_or("missing word table name")?;let bits=args.next().ok_or("missing word width")?.parse::<usize>().map_err(|e|e.to_string())?;
        if args.next().is_some() {return Err("unexpected render-words argument".into());}
        let mut input=String::new();std::io::stdin().read_to_string(&mut input).map_err(|e|e.to_string())?;
        let data=cinch_bootstrap::json::parse(&input).map_err(|e|e.to_string())?;
        let values=data.as_array().ok_or("expected integer array")?.iter().map(|v|v.as_u64().ok_or_else(||"expected unsigned word".to_owned())).collect::<Result<Vec<_>>>()?;
        return std::io::stdout().write_all(render::render_words(&name,bits,&values)?.as_bytes()).map_err(|e|e.to_string());
    }
    let mut options=BTreeMap::new();let mut check=false;let mut class_only=false;
    while let Some(arg)=args.next() {match arg.as_str() {"--check"=>check=true,"--class-only"=>class_only=true,"--sdk"|"--output"|"--data"|"--layout"|"--module"|"--manifest"|"--baseline"=>{options.insert(arg,args.next().ok_or("missing option value")?);},_=>return Err(format!("unexpected argument: {arg}"))}}
    let root=root();let path=|key:&str,default:&str|options.get(key).map(PathBuf::from).unwrap_or_else(||root.join(default));
    let allowed:&[&str]=match command.as_str() {"import"=>&["--sdk","--output"],"tables"=>&["--data","--module","--manifest"],"names"=>&["--data","--layout","--module"],"candidate"=>&["--output","--baseline"],_=>&[]};
    for key in options.keys() {if !allowed.contains(&key.as_str()) {return Err(format!("{key} is not supported by {command}"));}}
    if check && !["import","tables","names"].contains(&command.as_str()) {return Err("--check is only supported by import/tables/names".into());}
    if class_only && command!="candidate" {return Err("--class-only is only supported by candidate".into());}
    let output=match command.as_str() {
        "import"=>{
            let sdk=options.get("--sdk").map(PathBuf::from).unwrap_or_else(||PathBuf::from("/tmp/cinch-go-current/go"));
            let output=path("--output","tooling/data/unicode17-tables.json");let text=importer::snapshot(&sdk)?.to_pretty()+"\n";
            let license=std::fs::read_to_string(sdk.join("LICENSE")).map_err(|e|e.to_string())?;
            write_or_check(&output,&text,check,"stale Unicode source snapshot or license")?;
            write_or_check(&output.with_file_name("unicode17-BSD-LICENSE.txt"),&license,check,"stale Unicode source snapshot or license")?;None
        },
        "tables"=>{
            let database=model(&read_json(&path("--data","tooling/data/unicode17-tables.json"))?)?;
            let source=render::generated_tables(&database,true)?;let manifest=database.manifest.to_pretty()+"\n";
            write_or_check(&path("--module","seed/prelude/data/unicode/tables.cinch"),&source,check,"stale generated Unicode tables or layout manifest")?;
            write_or_check(&path("--manifest","tooling/data/unicode17-layout.json"),&manifest,check,"stale generated Unicode tables or layout manifest")?;
            Some(database.manifest.get("counts").ok_or("missing counts")?.to_python_default()+"\n")
        },
        "names"=>{
            let source=render::generated_names(&read_json(&path("--data","tooling/data/unicode17-tables.json"))?,&read_json(&path("--layout","tooling/data/unicode17-layout.json"))?)?;
            write_or_check(&path("--module","seed/prelude/data/unicode/names.cinch"),&source,check,"stale Unicode catalog source")?;None
        },
        "candidate"=>{
            let output=options.get("--output").ok_or("candidate requires --output")?;let output=Path::new(output);
            let baseline=if let Some(path)=options.get("--baseline") {std::fs::read_to_string(path).map_err(|e|e.to_string())?} else {render::generated_tables(&model(&read_json(&root.join("tooling/data/unicode17-tables.json"))?)?,false)?};
            let candidate=render::local_words(&baseline,class_only)?;
            let manifest=format!("{{\n  \"baseline_sha256\": \"{}\",\n  \"candidate_sha256\": \"{}\",\n  \"factual_words_changed\": false,\n  \"pure_scalar_operations\": 6,\n  \"class_only\": {class_only}\n}}\n",cinch_bootstrap::sha256::digest(baseline.as_bytes()),cinch_bootstrap::sha256::digest(candidate.as_bytes()));
            write_or_check(&output.join("Data.Unicode.Tables.cinch"),&candidate,false,"")?;
            write_or_check(&output.join("manifest.json"),&manifest,false,"")?;None
        },
        "utf8"=>Some(render::rendered_utf8(&root)?),"utf8-text"=>Some(render::rendered_utf8_text(&root)?),"utf8-span"=>Some(render::rendered_utf8_span(&root)?),
        "unicode-catalog"=>Some(render::rendered_unicode_catalog(&root)?),"unicode-edges"=>Some(render::rendered_unicode_edges(&root)?),"unicode-kernel"=>Some(render::rendered_unicode_kernel(&root)?),
        "groups"=>Some(Json::Array(render::text_groups(&root)?.into_iter().map(Json::Str).collect()).to_python_default()+"\n"),
        _=>return Err(format!("unknown command: {command}"))
    };
    if let Some(output)=output {std::io::stdout().write_all(output.as_bytes()).map_err(|e|e.to_string())?;}Ok(())
}
fn main() {if let Err(error)=run() {eprintln!("{error}");std::process::exit(1);}}

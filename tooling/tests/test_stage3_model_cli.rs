mod stage3_support;
mod model_fixtures;
use stage3_support::*;
use model_fixtures::*;
use std::{fs, process::Command};

fn model(args: &[&str]) -> (i32,String,String) { invoke(args,true,None) }
fn invoke(args: &[&str], interfaces: bool, cap: Option<&str>) -> (i32,String,String) {
    let mut c = Command::new(compiler()); c.current_dir(if interfaces { root() } else { stage_dir() }).env("CINCH_LEAK_CHECK","1").env_remove("CINCH_MODEL_FAIL_ON_CAPPED");
    if interfaces { c.args(["--interfaces",base().to_str().unwrap()]); }
    if let Some(v) = cap { c.env("CINCH_MODEL_FAIL_ON_CAPPED",v); }
    c.arg("model").args(args); let o = run(c);
    let stderr = String::from_utf8(o.stderr).unwrap(); assert_leak_free(&stderr);
    (o.status.code().expect("model terminated by signal"),String::from_utf8(o.stdout).unwrap(),stderr)
}
fn result(r: (i32,String,String), code: i32) -> String { assert_eq!(r.0,code,"stdout={}\nstderr={}",r.1,r.2); r.1 }
fn json(args: &[&str], code: i32) -> Json { parse(&result(model(args),code)) }

#[test] fn compiler_sources_include_model_cli() {
    let entry = fs::read_to_string(root().join("compiler/programs/Run.Pipeline.cinch")).unwrap();
    contains(&entry,"cinch/model-cli"); contains(&entry,"\"model\"");
    assert!(root().join("compiler/cinch/model-cli.cinch").is_file());
}
#[test] fn help_and_usage() {
    for args in [&[][..], &["--help"], &["-h"], &["help"], &["inspect","--help"], &["trace","-h"], &["dot","--help"]] {
        let s = result(model(args),0); for sub in ["inspect","trace","dot"] { contains(&s,&format!("cinch model {sub}")); }
    }
}
#[test] fn inspect_passing_text_json_and_auto_base_discovery() {
    let t = Temp::new(); let src = t.source("Main.cinch",SAMPLE_OK);
    let s = result(model(&["inspect",&src]),0);
    for n in ["machine Main.LockSys","symmetry: [Node]","POR independent pairs","bumpLeft || bumpRight","params: [N0, N1]","[PASS] safety bounds"] { contains(&s,n); }
    contains(&result(invoke(&["inspect",&src,"LockSys"],false,None),0),"machine Main.LockSys");
    let d = json(&["inspect",&src,"Main.LockSys","--json"],0); assert_eq!(d.arr().len(),1); let m = &d[0];
    assert_eq!(m["module"],text("Main")); assert_eq!(m["name"],text("LockSys")); assert_eq!(m["max_states"].num(),4096); assert_eq!(m["capped"],Json::Bool(false));
    assert!(m["state_count"].num()>0 && m["edge_count"].num()>0); assert!(m["deadlocks"].arr().is_empty());
    assert_eq!(m["symmetry_types"],array(&[text("Node")])); assert!(m["symmetry_merged"].num()>0);
    assert!(m["por_independent_pairs"].arr().contains(&array(&[text("bumpLeft"),text("bumpRight")])));
    assert_eq!(m["actions"].arr().len(),4); assert_eq!(m["actions"][0]["name"],text("acquire"));
    assert_eq!(m["actions"][0]["param_domains"],array(&[array(&[text("N0"),text("N1")])]));
    assert_eq!(m["contracts"].arr().len(),1); assert_eq!(m["contracts"][0]["name"],text("bounds")); assert_eq!(m["contracts"][0]["passed"],Json::Bool(true)); assert!(m["refinements"].arr().is_empty());
    // Interface switches also work after the subcommand, including = syntax.
    let pkg = base(); let p = pkg.to_str().unwrap();
    result(invoke(&["inspect",&src,"--interfaces",p],false,None),0);
    result(invoke(&["inspect",&src,&format!("--interfaces={p}")],false,None),0);
}
#[test] fn inspect_failing_model_reports_all_verdicts() {
    let t = Temp::new(); let src = t.source("Bad.cinch",SAMPLE_BUGGY);
    let s = result(model(&["inspect",&src]),1);
    for n in ["machine Main.Stuck","1 deadlock(s)","[FAIL] safety capOne","[FAIL] safety noDeadlock","deadlock states: #2"] { contains(&s,n); }
    let d = json(&["inspect",&src,"--json"],1); assert_eq!(d.arr().len(),1); let m = &d[0]; assert_eq!(m["state_count"].num(),3); assert_eq!(m["deadlocks"],array(&[Json::Num(2)])); assert_eq!(m["contracts"].arr().len(),2);
    for c in m["contracts"].arr() { assert_eq!(c["passed"],Json::Bool(false)); assert!(!c["detail"].str().is_empty()); }
}
#[test] fn inspect_no_machines() {
    let t = Temp::new(); let src = t.source("Main.cinch",SAMPLE_NO_MACHINES);
    contains(&result(model(&["inspect",&src]),0),"no `machine` declarations found"); assert!(json(&["inspect",&src,"--json"],0).arr().is_empty());
}
#[test] fn inspect_capped_flag_and_environment() {
    let t = Temp::new(); let src = t.source("Cap.cinch",SAMPLE_CAPPED); let full = t.source("Full.cinch",&SAMPLE_CAPPED.replace("max_states = 4","max_states = 16"));
    contains(&result(model(&["inspect",&src]),0),"[CAPPED at max_states=4]");
    let r = model(&["inspect",&src,"--model-fail-on-capped"]); contains(&r.2,"max_states = 4"); result(r,1);
    for v in ["1","true","TRUE","yes","YES"] { let r = invoke(&["inspect",&src],true,Some(v)); contains(&r.2,"max_states = 4"); result(r,1); }
    result(invoke(&["inspect",&src],true,Some("0")),0);
    let d = json(&["inspect",&full,"--model-fail-on-capped","--json"],0); assert_eq!(d[0]["capped"],Json::Bool(false)); assert_eq!(d[0]["state_count"].num(),8);
    result(invoke(&["inspect",&full],true,Some("1")),0);
}
#[test] fn inspect_refinements_and_liveness() {
    let t = Temp::new(); let src = t.source("Refines.cinch",SAMPLE_REFINES);
    let d = json(&["inspect",&src,"ConcM","--json"],0); assert_eq!(d.arr().len(),1); let m = &d[0];
    assert_eq!(m["fair"],array(&[text("concStep")])); assert_eq!(m["contracts"].arr().len(),1); assert_eq!(m["contracts"][0]["passed"],Json::Bool(true));
    assert_eq!(m["refinements"].arr().len(),1); let r = &m["refinements"][0]; assert_eq!(r["concrete"],text("ConcM")); assert_eq!(r["abstract"],text("AbsM")); assert_eq!(r["has_measure"],Json::Bool(true)); assert_eq!(r["passed"],Json::Bool(true));
    // A failed refinement remains inspectable and determines inspect's exit status.
    let bad = t.source("BadRef.cinch",&SAMPLE_REFINES.replace("s.phase == 2","s.phase == 1"));
    let d = json(&["inspect",&bad,"ConcM","--json"],1); assert_eq!(d[0]["refinements"][0]["passed"],Json::Bool(false));
}
#[test] fn trace_state_deadlock_and_where() {
    let t = Temp::new(); let ok = t.source("Ok.cinch",SAMPLE_OK); let bad = t.source("Bad.cinch",SAMPLE_BUGGY);
    let s = result(model(&["trace",&ok,"LockSys","--state","0"]),0); contains(&s,"Shortest trace in `LockSys` to state #0:"); contains(&s,"State 0 (init):");
    assert_eq!(s,result(model(&["trace",&ok,"Main.LockSys"]),0));
    assert_eq!(s,result(model(&["trace",&ok,"LockSys","--state","+0"]),0));
    let s = result(model(&["trace",&ok,"LockSys","--state","2"]),0); for n in ["State 0 (init):","-->","(changed:","(#2):"] { contains(&s,n); }
    let s = result(model(&["trace",&ok,"LockSys","--where",r"(\s -> s.left == 1 && s.right == 1)"]),0);
    for n in ["Shortest trace in `LockSys` to matching state #","State 0 (init):","changed:","left = 1, right = 1"] { contains(&s,n); }
    contains(&result(model(&["trace",&ok,"LockSys","--where",r"(\s -> s.left == 99)"]),1),"No reachable state in `LockSys` satisfies");
    let s = result(model(&["trace",&bad,"Stuck","--deadlock"]),0);
    for n in ["Shortest trace in `Stuck` to state #2:","--[inc]-->  (changed: n: 0 -> 1)","--[inc]-->  (changed: n: 1 -> 2)"] { contains(&s,n); }
    contains(&result(model(&["trace",&ok,"LockSys","--deadlock"]),0),"has no reachable deadlocks");
    let r = model(&["trace",&ok,"LockSys","--state","9999"]); contains(&r.2,"out of range"); result(r,1);
    // Seed precedence is where > deadlock > state, not argument order.
    contains(&result(model(&["trace",&bad,"Stuck","--state","0","--deadlock"]),0),"to state #2");
    contains(&result(model(&["trace",&bad,"Main.Stuck","--deadlock","--where",r"\s -> s.n == 1"]),0),"to matching state #1");
}
#[test] fn dot_stdout_and_file() {
    let t = Temp::new(); let ok = t.source("Ok.cinch",SAMPLE_OK); let bad = t.source("Bad.cinch",SAMPLE_BUGGY);
    let s = result(model(&["dot",&ok,"LockSys"]),0); for n in ["digraph \"LockSys\" {","rankdir=LR;","s0 [label=\"#0 init:","fillcolor=\"#e8f5e9\"","acquire(N0)"," -> "] { contains(&s,n); } assert!(s.trim().ends_with('}'));
    let out = t.0.join("graph.dot"); assert_eq!(result(model(&["dot",&ok,"LockSys","-o",out.to_str().unwrap()]),0),""); assert_eq!(fs::read_to_string(out).unwrap(),s);
    contains(&result(model(&["dot",&bad,"Stuck"]),0),"fillcolor=\"#ffd6d6\"");
    result(model(&["dot",&ok,"LockSys","-o",t.0.to_str().unwrap()]),1);
}
#[test] fn error_handling_and_exit_codes() {
    let t = Temp::new(); let ok = t.source("Ok.cinch",SAMPLE_OK); let bad = t.source("Syntax.cinch",SAMPLE_SYNTAX_ERROR);
    for args in [vec!["bogus"],vec!["inspect"],vec!["inspect",&ok,"--unknown-flag"],vec!["inspect",&ok,"LockSys","extra"],vec!["trace",&ok],vec!["trace",&ok,"LockSys","--state","notanint"],vec!["trace",&ok,"LockSys","--state","-1"],vec!["trace",&ok,"LockSys","--state"],vec!["trace",&ok,"LockSys","--where"],vec!["trace",&ok,"LockSys","--unknown"],vec!["dot",&ok],vec!["dot",&ok,"LockSys","-o"],vec!["dot",&ok,"LockSys","--unknown"],vec!["--interfaces"]] { result(model(&args),2); }
    result(model(&["trace",&ok,"LockSys","--state","18446744073709551616"]),2);
    for sub in ["inspect","trace","dot"] { let r = model(&[sub,&ok,"NoSuchMachine"]); contains(&r.2,"no machine named `NoSuchMachine`"); result(r,1); }
    let missing = t.0.join("missing.cinch");
    for args in [vec!["inspect",missing.to_str().unwrap()],vec!["inspect",&bad],vec!["trace",&ok,"LockSys","--where",r"\s -> s.noSuchField == 1"],vec!["trace",&ok,"LockSys","--where","!!!"],vec!["trace",&ok,"NoSuchMachine","--where",r"\s -> True"],vec!["inspect",&ok,"--interfaces",missing.to_str().unwrap()]] { let r = model(&args); assert!(!r.2.trim().is_empty()); result(r,1); }
}
#[test] fn local_imported_helpers() {
    let t = Temp::new();
    t.source("Util.cinch","module Util where\n  export bound\n  bound :: Nat\n  bound = 2\n");
    let src = t.source("Main.cinch",&SAMPLE_BUGGY.replace("module Main where","module Main where\n  import Util").replace("s.n < 2","s.n < bound"));
    let d = json(&["inspect",&src,"Stuck","--json"],1); assert_eq!(d[0]["state_count"].num(),3);
}

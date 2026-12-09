mod stage3_support;
mod lsp_fixtures;
use stage3_support::*;
use lsp_fixtures::*;
use std::fs;
const URI: &str = "file:///workspace/Main.cinch";
fn start(src: &str) -> (Lsp,Json) { let mut c = Lsp::new(); c.initialize(); let n = c.open(URI,src); (c,n) }
fn diags(n: &Json) -> &[Json] { n["params"]["diagnostics"].arr() }
fn empty_diags(n: &Json) { assert!(diags(n).is_empty(),"{n:?}"); }
fn kind(g: &Json, k: &str) { assert_eq!(g["status"]["kind"],text(k),"{g:?}"); }
fn steps(g: &Json, expected: &[(&str,&str)]) { let actual: Vec<_> = g["steps"].arr().iter().map(|s| (s["tactic"].str(),s["outcome"].str())).collect(); assert_eq!(actual,expected); }
fn has_hyp(g: &Json, name: &str, status: Option<&str>) { assert!(g["hypotheses"].arr().iter().any(|h| h["name"].str() == name && status.is_none_or(|s|h["status"].str()==s)),"{g:?}"); }
fn invalidated(g: &Json) { let hs: Vec<_> = g["hypotheses"].arr().iter().filter(|h|h["status"].str()=="invalidated").collect(); assert!(!hs.is_empty(),"{g:?}"); contains(hs[0]["invalidationDetail"].str(),"stale evidence"); }
#[test] fn lsp_modules_and_cli_wired() {
    for f in ["cinch/proof-goals.cinch","cinch/lsp.cinch"] { assert!(root().join("compiler").join(f).is_file()); }
    let s = fs::read_to_string(root().join("compiler/programs/Run.Pipeline.cinch")).unwrap(); contains(&s,"cinch/lsp"); contains(&s,"\"lsp\"");
}
#[test] fn initialize_capabilities_and_shutdown() {
    let mut c = Lsp::new(); let init = c.initialize(); let caps = &init["result"]["capabilities"];
    assert_eq!(caps["textDocumentSync"].num(),1); for key in ["hoverProvider","definitionProvider"] { assert_eq!(caps[key],Json::Bool(true)); }
    assert_eq!(caps["completionProvider"]["triggerCharacters"],array(&[text(".")]));
    assert_eq!(caps["semanticTokensProvider"]["full"],Json::Bool(true)); assert_eq!(caps["experimental"]["proofGoalProvider"],Json::Bool(true));
    assert_eq!(c.request("textDocument/rename",obj(&[]))["error"]["code"].num(),-32601); c.close();
}
#[test] fn proved_tactics_hover_and_cursor_anywhere() {
    let src = PROVED_TACTICS_HOVER_AND_CURSOR_ANYWHERE_IN_SPAN_SRC; let (mut c,n) = start(src); empty_diags(&n);
    for offset in [0,2,5,7] {
        let md = c.hover(URI,src,"by omega",offset); for n in ["Proved by `omega`","⊢","h : n <= 16384"] { contains(&md,n); }
        let g = c.goal(URI,src,"by omega",offset); kind(&g,"proved"); assert_eq!(g["status"]["byTactic"],text("omega")); assert_eq!(g["declaration"],text("frame-bound")); has_hyp(&g,"h",Some("active"));
    }
    let g = c.goal(URI,src,"Proof.search \"assumption\"",14); kind(&g,"proved"); assert_eq!(g["status"]["byTactic"],text("assumption")); has_hyp(&g,"bound",None);
}
#[test] fn failing_proof_and_goals_list() {
    let src = FAILING_PROOF_AND_PROOF_GOALS_LIST_SRC; let (mut c,n) = start(src); assert!(!diags(&n).is_empty());
    let md = c.hover(URI,src,"by omega",3); contains(&md,"Unsolved goal"); contains(&md,"⊢ i < n");
    let g = c.goal(URI,src,"by omega",3); kind(&g,"failed"); assert_eq!(g["goal"],text("i < n")); assert_eq!(g["declaration"],text("bad"));
    let gs = c.goals(URI); assert_eq!(gs.arr().len(),2); assert_eq!(gs[0]["declaration"],text("bad")); kind(&gs[0],"failed"); assert_eq!(gs[1]["declaration"],text("good")); kind(&gs[1],"proved");
}
#[test] fn stale_mutable_fact_shows_invalidated_hypothesis() {
    let src = STALE_MUTABLE_FACT_SHOWS_INVALIDATED_HYPOTHESIS_SRC; let (mut c,n) = start(src);
    assert!(diags(&n).iter().any(|d|d["message"].str().contains("stale evidence")));
    let md = c.hover(URI,src,"by omega",4); for n in ["Unsolved goal","invalidated","stale evidence"] { contains(&md,n); }
    let g = c.goal(URI,src,"by omega",4); kind(&g,"failed"); contains(g["status"]["reason"].str(),"stale evidence"); invalidated(&g);
}
#[test] fn multistep_tactic_block_reports_outcomes() {
    let src = MULTISTEP_TACTIC_BLOCK_REPORTS_PER_STEP_OUTCOMES_SRC; let (mut c,n) = start(src); empty_diags(&n);
    let md = c.hover(URI,src,"assumption",2); contains(&md,"Proved by `linear`"); contains(&md,"Tactic trace");
    let g = c.goal(URI,src,"assumption",2); kind(&g,"proved"); assert_eq!(g["status"]["byTactic"],text("linear")); steps(&g,&[("refl","failed"),("assumption","failed"),("linear","succeeded")]);
}
#[test] fn proof_hole_and_value_hole() {
    let src = PROOF_HOLE_AND_VALUE_HOLE_SRC; let (mut c,_) = start(src); let gs = c.goals(URI); assert_eq!(gs.arr().len(),2);
    for (i,site,goal) in [(0,"proofHole","i < n"),(1,"valueHole","String")] { kind(&gs[i],"hole"); assert_eq!(gs[i]["siteKind"],text(site)); assert_eq!(gs[i]["goal"],text(goal)); }
}
#[test] fn multifile_workspace_hover_definition_completion_and_tokens() {
    let util = MULTIFILE_WORKSPACE_HOVER_DEFINITION_COMPLETION_AND_SEMANTIC_TOKENS_UTIL_SRC;
    let main = MULTIFILE_WORKSPACE_HOVER_DEFINITION_COMPLETION_AND_SEMANTIC_TOKENS_MAIN_SRC;
    let util_uri = "file:///workspace/Util.cinch"; let mut c = Lsp::new(); c.initialize(); empty_diags(&c.open(util_uri,util)); empty_diags(&c.open(URI,main));
    let md = c.hover(URI,main,"quad 21",0); contains(&md,"quad ::"); contains(&md,"Int");
    let d = c.at("textDocument/definition",URI,main,"quad 21",0); assert_eq!(d["result"]["uri"],text(util_uri)); assert_eq!(d["result"]["range"]["start"]["line"].num(),4);
    let comp = c.at("textDocument/completion",URI,main,"quad 21",2); assert!(comp["result"]["items"].arr().iter().any(|i|i["label"].str()=="quad"));
    let sem = c.request("textDocument/semanticTokens/full",doc(URI)); let data = sem["result"]["data"].arr(); assert!(data.len()>=5 && data.len()%5==0);
    let g = c.goal(URI,main,"by decide",3); assert_eq!(g["range"]["start"]["line"].num(),position(main,"by decide",3).0 as i64); kind(&g,"proved");
    let bad = main.replace("1 + 1 == 2","1 + 1 == 3"); assert!(!diags(&c.change(URI,&bad)).is_empty()); kind(&c.goal(URI,&bad,"by decide",3),"failed"); empty_diags(&c.close_doc(URI));
}
#[test] fn pluggable_or_else_and_direct_failing_proof() {
    let src = PLUGGABLE_OR_ELSE_TACTIC_AND_DIRECT_FAILING_PROOF_AND_DISPROVED_SRC; let (mut c,n) = start(src); assert!(!diags(&n).is_empty());
    let gs = c.goals(URI); assert_eq!(gs.arr().len(),3); let g = &gs[0]; assert_eq!(g["declaration"],text("pluggable-fallback")); kind(g,"proved"); assert_eq!(g["status"]["byTactic"],text("omega")); steps(g,&[("refl","failed"),("omega","succeeded")]);
    let g = &gs[1]; assert_eq!(g["declaration"],text("bad-disproved")); kind(g,"failed"); contains(g["status"]["reason"].str(),"disproved");
    let g = &gs[2]; assert_eq!(g["declaration"],text("bad-direct")); assert_eq!(g["siteKind"],text("proofFailure")); kind(g,"failed"); contains(g["goal"].str(),"Eq b a"); has_hyp(g,"h",None);
}
#[test] fn todo_goals_hover_fin_and_warnings() {
    let src = TODO_PROOF_GOALS_HOVER_FIN_AND_WARNINGS_SRC; let (mut c,n) = start(src); let ds = diags(&n);
    assert!(!ds.iter().any(|d|d["severity"].num()==1)); let ws: Vec<_> = ds.iter().filter(|d|d["severity"].num()==2).collect(); assert_eq!(ws.len(),4);
    for w in &ws { contains(w["message"].str(),"unfinished proof (`by todo`)"); assert!(w["range"]["end"]["character"].num()>w["range"]["start"]["character"].num()); }
    for reason in ["handle carry later","caller guarantees i < n"] { assert!(ws.iter().any(|w|w["message"].str().contains(reason))); }
    for offset in [0,2,4,6] { let md = c.hover(URI,src,"= by todo",2+offset); for n in ["**Unfinished proof (`by todo`)**","h : n <= 10","⊢"] { contains(&md,n); } let g = c.goal(URI,src,"= by todo",2+offset); assert_eq!(g["declaration"],text("plain-todo")); assert_eq!(g["siteKind"],text("proofTodo")); assert_eq!(g["status"],obj(&[("kind",text("todo")),("reason",Json::Null)])); assert_eq!(g["tactic"],text("todo")); has_hyp(&g,"h",Some("active")); }
    for offset in [0,4,10,20,27] { let md = c.hover(URI,src,"by todo \"handle carry later\"",offset); contains(&md,"**Unfinished proof (`by todo`)** — handle carry later"); contains(&md,"⊢"); let g = c.goal(URI,src,"by todo \"handle carry later\"",offset); assert_eq!(g["declaration"],text("reason-todo")); assert_eq!(g["siteKind"],text("proofTodo")); assert_eq!(g["status"],obj(&[("kind",text("todo")),("reason",text("handle carry later"))])); assert_eq!(g["tactic"],text("todo \"handle carry later\"")); }
    for offset in [0,4,12,30] {
        let needle = "by todo \"caller guarantees i < n\"";
        let md = c.hover(URI,src,needle,offset);
        contains(&md,"**Unfinished proof (`by todo`)**");
        contains(&md,"caller guarantees i < n");
        contains(&md,"⊢ i < n");
        let g = c.goal(URI,src,needle,offset);
        assert_eq!(g["declaration"],text("make-fin"));
        assert_eq!(g["siteKind"],text("proofTodo"));
        assert_eq!(g["status"],obj(&[("kind",text("todo")),("reason",text("caller guarantees i < n"))]));
        assert_eq!(g["goal"],text("i < n"));
    }
    for offset in [0,7,15] {
        let needle = "Proof.todo \"direct reason\"";
        let md = c.hover(URI,src,needle,offset);
        contains(&md,"**Unfinished proof (`by todo`)**");
        contains(&md,"direct reason");
        contains(&md,"⊢ i < n");
        let g = c.goal(URI,src,needle,offset);
        assert_eq!(g["declaration"],text("direct-todo"));
        assert_eq!(g["siteKind"],text("proofTodo"));
        assert_eq!(g["status"],obj(&[("kind",text("todo")),("reason",text("direct reason"))]));
        assert_eq!(g["goal"],text("i < n"));
    }
}
#[test] fn mixed_goals_in_source_order() {
    let (mut c,_) = start(MIXED_PROOF_GOALS_LIST_IN_SOURCE_ORDER_SRC); let gs = c.goals(URI); assert_eq!(gs.arr().len(),5);
    for (g,(decl,k)) in gs.arr().iter().zip([("g1-proved","proved"),("g2-todo-plain","todo"),("g3-todo-reason","todo"),("g4-failed","failed"),("g5-hole","hole")]) { assert_eq!(g["declaration"],text(decl)); kind(g,k); }
    assert_eq!(gs[1]["status"]["reason"],Json::Null); assert_eq!(gs[2]["status"]["reason"],text("later"));
}
#[test] fn omega_fallback_to_todo() {
    let src = OR_ELSE_OMEGA_FALLBACK_TO_TODO_SRC; let (mut c,n) = start(src); let ds = diags(&n); assert!(!ds.iter().any(|d|d["severity"].num()==1)); let ws: Vec<_> = ds.iter().filter(|d|d["severity"].num()==2).collect(); assert_eq!(ws.len(),1); contains(ws[0]["message"].str(),"need stronger invariant");
    let gs = c.goals(URI); assert_eq!(gs.arr().len(),2); let g = &gs[0]; assert_eq!(g["declaration"],text("ok-fallback")); assert_eq!(g["siteKind"],text("tactic")); kind(g,"proved"); assert_eq!(g["status"]["byTactic"],text("omega")); steps(g,&[("omega","succeeded"),("todo \"never reached\"","skipped")]);
    let g = &gs[1]; assert_eq!(g["declaration"],text("caught-fallback")); assert_eq!(g["siteKind"],text("tactic")); assert_eq!(g["status"],obj(&[("kind",text("todo")),("reason",text("need stronger invariant"))])); steps(g,&[("omega","failed"),("todo","succeeded")]); assert_eq!(g["steps"][1]["detail"],text("need stronger invariant"));
    for offset in [0,5,14,24] { let md = c.hover(URI,src,"by omega <|> todo \"need stronger invariant\"",offset); for n in ["**Unfinished proof (`by todo`)** — need stronger invariant","Tactic trace","`omega`: ✗ failed","`todo`: ✓ succeeded"] { contains(&md,n); } }
}
#[test] fn todo_stale_hypotheses_and_warning_policies() {
    let src = TODO_WITH_STALE_HYPOTHESIS_AND_DENY_WARNINGS_SRC; let (mut c,_) = start(src); let g = c.goal(URI,src,"by todo \"re-prove after mutation\"",4); assert_eq!(g["status"],obj(&[("kind",text("todo")),("reason",text("re-prove after mutation"))])); invalidated(&g);
    for attr in ["#[deny-warnings]","#[profile(\"jpl\")]"] {
        let denied = TODO_WITH_STALE_HYPOTHESIS_AND_DENY_WARNINGS_DENIED_SRC.replace("#[deny-warnings]",attr); let n = c.change(URI,&denied); let ds = diags(&n);
        assert_eq!(ds.iter().filter(|d|d["severity"].num()==1).count(),1,"{n:?}"); assert_eq!(ds.iter().filter(|d|d["severity"].num()==2).count(),0,"{n:?}");
    }
}

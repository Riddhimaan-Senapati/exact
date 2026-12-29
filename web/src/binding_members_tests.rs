use super::*;

#[test]
fn covered_rows_without_locals_share_one_set_of_removed_paths() {
    let compiled = contract::compile(include_str!(
        "../../apps/web-fixture/navigation-shell/app.contract"
    ))
    .unwrap();
    let runtime = scope_runtime(&Plan::new(&compiled), "", None);
    let checks = r#"
const gone='[[1,2]]',nested='[[1,2],[3,4]]',sibling='[[1,20]]';
const scope={entries:new Set(['b|n0|'+nested,'r|1|'+sibling]),
             children:new Map([['n1|'+gone,{}],['n2|'+sibling,{}]])};
sets=0;
const kept=scopePrune(scope,['p|'+gone]);
if(sets!==2)throw Error('expected one path set and one retained entry set, got '+sets);
if(kept.entries.size!==1||!kept.entries.has('r|1|'+sibling))throw Error('wrong entries');
if(kept.children.size!==1||!kept.children.has('n2|'+sibling))throw Error('wrong children');
"#;
    crate::tests::run_js(&format!(
        "let sets=0;class Set extends globalThis.Set {{constructor(...a){{super(...a);sets++;}}}}{runtime}{checks}"
    ));
}

#[test]
fn seeded_scopes_allocate_only_for_the_first_owner_of_each_kind() {
    let compiled =
        contract::compile(include_str!("../../apps/web-fixture/tabs/app.contract")).unwrap();
    let mut plan = Plan::new(&compiled);
    let source = include_str!("route-instances.js");
    let instances = crate::tests::form(source, &["graph", "route-locals", "ordinary-local"]);
    let counters = r#"
let sets=0,maps=0;
class Set extends globalThis.Set { constructor(...args){ super(...args); sets++; } }
class Map extends globalThis.Map { constructor(...args){ super(...args); maps++; } }
const routeDepth=[1],read=()=>[0],bindingCache=new Map([['row',1]]);
function check(s,m) {
  if(sets!==s||maps!==m)throw Error('scope collections: '+sets+' sets, '+maps+' maps');
}
"#;
    let checks = r#"
sets=maps=0;
routeSeen=scopeNew();
check(0,0);
const empty=scopeCapture('empty',()=>0).scope;
scopeKeep('again',empty);
check(0,1);
for(let i=0;i<2;i++)scopeCapture('child'+i,()=>{
  scopeUse('b','row');
  scopeUse('b','row');
  routeLocal(0,'[[0,1]]');
  routeLocal(0,'[[0,1]]');
});
check(4,1);
const first=routeSeen;
scopeRetire(null,first);
routeSeen=scopeNew();
scopeKeep('child0',first.children.get('child0'));
scopeRetire(first,routeSeen);
if(routeLocals.size!==1||bindingCache.size!==1)throw Error('lost shared owner');
scopeRetire(routeSeen,empty);
if(routeLocals.size||bindingCache.size||scopeRefs.size||cacheRefs.size)throw Error('leaked owner');
"#;
    for fast in [false, true] {
        plan.facts.release_single_session = fast;
        let runtime = scope_runtime(&plan, &instances, Some(1));
        assert_eq!(runtime.contains("function addAll("), fast);
        let run = |source: &str| crate::tests::bun::run(&format!("{counters}{source}{checks}"));
        let result = run(&runtime);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let mut eager = runtime;
        eager
            .patch("scopeNew=()=>({", "scopeNew=()=>({unused:new Set(),")
            .unwrap();
        let refused = run(&eager);
        assert!(
            String::from_utf8_lossy(&refused.stderr).contains("scope collections: 1 sets, 0 maps")
        );
    }
}

#[test]
fn seeded_scope_hooks_refuse_missing_and_duplicate_anchors() {
    let source = SCOPE_COMMIT_HOOKS
        .iter()
        .map(|(from, _)| *from)
        .collect::<Vec<_>>()
        .join(";");
    assert!(hooks(&source, SCOPE_COMMIT_HOOKS).is_ok());
    for (from, _) in SCOPE_COMMIT_HOOKS {
        for to in [String::new(), from.repeat(2)] {
            assert!(hooks(&source.replace(from, &to), SCOPE_COMMIT_HOOKS).is_err());
        }
    }
}

#[test]
fn every_choice_in_the_cache_scripts_has_a_selection() {
    let compiled = contract::compile(include_str!(
        "../../apps/web-fixture/navigation-shell/app.contract"
    ))
    .unwrap();
    let plan = Plan::new(&compiled);
    plan.facts.binding_graph.set(true);
    for on in [false, true] {
        plan.facts.cache_journal.set(on);
        plan.facts.route_blur.set(on);
        plan.facts.flat_view.set(on);
        for script in [
            cache_runtime(&plan, on, false, true, on),
            scope_runtime(&plan, "", on.then_some(1)),
            crate::derive::runtime(on, on, false),
        ] {
            assert!(!script.contains("{*/"), "{script}");
        }
    }
}

#[test]
fn cold_region_turns_have_no_instance_scope() {
    let compiled = contract::compile("component App\n  view\n    text \"Hello\"\n").unwrap();
    let mut plan = Plan::new(&compiled);
    plan.facts.binding_graph.set(true);
    plan.facts.cold_region = Some(crate::plan::ColdRegion {
        prelude: String::new(),
        module_url: false,
        has_url: true,
        slots: Vec::new(),
    });
    for journal in [false, true] {
        plan.facts.cache_journal.set(journal);
        let turn = cache_turn(&plan, include_str!("region-turn.js"), true, false).unwrap();
        assert!(!turn.contains("scopeNew()"));
        assert!(!turn.contains("routeSeen"));
    }
}

#[test]
fn cache_turn_hooks_are_selected_and_each_has_one_anchor() {
    let compiled = contract::compile("component App\n  view\n    text \"Hello\"\n").unwrap();
    let plan = Plan::new(&compiled);
    for template in [include_str!("mutation.js"), include_str!("region-turn.js")] {
        plan.facts.cache_journal.set(false);
        assert!(!cache_turn(&plan, template, false, false)
            .unwrap()
            .contains("cacheUndo"));
        plan.facts.cache_journal.set(true);
        let journal = cache_turn(&plan, template, false, false).unwrap();
        assert_eq!(journal.matches("cacheUndo=[];").count(), 1);
        assert_eq!(journal.matches("cacheUndo=null;").count(), 1);
        // Synchronous focus and blur on the changing tree must queue a new turn.
        assert!(
            journal.contains("commitView();cacheUndo=null;")
                || journal.contains("patch(r,prepared);cacheUndo=null;")
        );
        for marker in ["/*cache.entry*/", "/*cache.begin*/", "/*cache.accept*/"] {
            for replacement in [String::new(), marker.repeat(2)] {
                assert!(
                    cache_turn(&plan, &template.replace(marker, &replacement), false, false)
                        .is_err()
                );
            }
        }
    }
}

#[test]
fn local_writes_keep_siblings_and_refresh_ancestors_and_descendants() {
    let source = include_str!("../tests/fixtures/covered-owned-version.contract")
        .replace(
            "  action toggle:",
            "  action point(over: bool):\n    enabled = over\n  action toggle:",
        )
        .replace("button press=toggle", "button hover=point press=toggle");
    let compiled = contract::compile(&source).unwrap();
    let mut plan = Plan::new(&compiled);
    plan.facts.release_single_session = true;
    plan.facts.binding_graph.set(true);
    plan.facts.cache_journal.set(true);
    plan.facts.flat_view.set(true);
    let instances = crate::tests::form(
        include_str!("route-instances.js"),
        &["route-locals", "ordinary-local", "graph", "siblings"],
    );
    let runtime =
        cache_runtime(&plan, true, false, false, true) + &scope_runtime(&plan, &instances, Some(1));
    let probe = r#"
const routeDepth=[2],read=()=>[0];
const a='[[1,"x:0"],[2,"y:0"]]', b='[[1,"x:0"],[2,"y:1"]]';
const parent='[[1,"x:0"]]',child='[[1,"x:0"],[2,"y:0"],[3,"z:0"]]';
let count=0;
const row=(key,n=0)=>kept('n1',key,[bindingVersions[0],n],()=>++count);
const check=(expected,actual)=>{if(expected!==actual)throw Error(expected+' != '+actual)};
cacheUndo=[];
row(parent);row(a);row(child);row(b);
routeWrite(0,child,1);
check(4,row(b));
check(5,row(parent));
check(6,row(a));
check(7,row(child));
const saved=bindingVersions.slice();
cacheUndo=[];
routeWrite(0,a,2);
check(4,row(b));
cacheRefuse();
bindingVersions=saved;
check(4,row(b));
cacheUndo=[];
routeWrite(0,b,3);
routeWrite(0,a,4);
check(8,row(b));
routeWrite(0,a,5);
check(9,row(b,1));
bindingVersions=bindingVersions.map(v=>v+1);
check(10,row(b,1));
const fill='[[1,"x:0"],["u",2],["s",0]]';
check(11,row(fill));
check(12,row(""));
routeWrite(0,a,6);
check(13,row(fill));
check(14,row(""));
"#;
    crate::tests::run_js(&format!("{EQUALITY}{runtime}{probe}"));
}

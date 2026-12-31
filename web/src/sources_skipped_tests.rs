use super::super::{
    decode_answer, decode_reply, engine_words, helpers, keyed_row, scalar_row, APP_FIELDS,
};
use super::Marks;
use crate::plan::Plan;

/// LLP 1016.005 D6, for an answer of HTTP, of app.ts and of a page of rows.
#[test]
fn a_marked_list_leaves_out_the_items_that_do_not_match() {
    let table = include_str!("../../plan/tests/skipped_lists.json");
    let json: serde_json::Value = serde_json::from_str(table).unwrap();
    let compiled = contract::compile(json["contract"].as_str().unwrap()).unwrap();
    let plan = Plan::new(&compiled);
    let mut decoders = String::new();
    for row in &plan.resources {
        let name = plan.str(row.source);
        let marks = Marks::of(&plan, name);
        let first = decode_answer(&plan, row, "v", Some(name)).unwrap();
        let http = scalar_row(&plan, row, false).unwrap();
        let keyed = keyed_row(&plan, row).unwrap();
        let app = crate::app_data::esm::resource_row(&plan, row).unwrap();
        let page = decode_reply(&plan, row.ty, "v", Some(name), true, None, marks).unwrap();
        decoders.push_str(&format!(
            "{name}:[v=>{first},{http}.decode,{keyed}.decode,{app}.decode,
            (v,charge=()=>{{}},text=v=>v)=>{page}],"
        ));
    }
    let maximum =
        crate::list_maximum::runtime(&plan, false, crate::list_maximum::Carrier::Transaction);
    let pages = include_str!("sources-pages.js");
    let page_list = &pages[pages.find("function pageList(").unwrap()..];
    let page_list = &page_list[..page_list.find("/*page-app{*/").unwrap()];
    crate::tests::run_js(&format!(
        r#"{}{}{maximum}{page_list}
        const table={table},decoders={{{decoders}}};
        const said=[];console.warn=line=>said.push(line);
        for(const c of table.cases)for(const [i,decode] of decoders[c.source].entries()){{
          const read=text=>{{try{{return JSON.stringify(decode(JSON.parse(text)))}}catch{{return null}}}};
          const at=c.name+' '+i,answer=read(c.answer);
          await null;
          const lines=said.splice(0),kept=c.kept&&read(c.kept);
          await null;
          if(answer!==kept)throw Error(at+': '+answer+' not '+kept);
          if(kept===null)continue;
          if(lines.length!==c.warnings.length)throw Error(at+': '+lines);
          c.warnings.forEach((w,n)=>{{
            const line=lines[n],start=w.list+' left out '+w.left_out+' of '+w.of+' items. The first was item '+w.first+': ';
            if(!line.startsWith(start))throw Error(at+': '+line);
            if(line.endsWith(' The declared type is probably wrong.')!==w.every)throw Error(at+': '+line);
            if(line.includes('hunter2'))throw Error(at+': '+line);
          }});
        }}"#,
        helpers(&plan),
        engine_words(&plan, APP_FIELDS.into()),
    ));
}

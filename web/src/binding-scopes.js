const scopeNew=()=>({}),/*locals{*/scopeRefs=new Map(),/*}else{*//*}locals*/cacheRefs=new Map();
function scopeUse(kind,identity){(routeSeen.entries??=new Set()).add(kind+'|'+identity);}
function scopeKeep(identity,scope){if(scope)(routeSeen.children??=new Map()).set(identity,scope);}
function scopeCapture(identity,compute/*shaped{*/,site,key,inputs/*prior{*/,prior/*}else{*//*}prior*//*}else{*//*}shaped*/){const parent=routeSeen,scope=scopeNew();routeSeen=scope;try{return {value:compute(/*shaped{*/site,key,inputs/*prior{*/,prior/*}else{*//*}prior*//*}else{*//*}shaped*/),scope};}finally{routeSeen=parent;scopeKeep(identity,scope);}}/*checked-roots{*/
let $roots;
function $(read){
  if(!$roots)return read('');
  let hit=$roots.get(read);
  if(!hit){
    const prev=routeSeen;
    routeSeen=scopeNew();
    try{
      const value=read('');
      hit={value,entries:routeSeen.entries};
      $roots.set(read,hit);
    }finally{routeSeen=prev}
  }
  if(!hit.entries)return hit.value;
  const target=routeSeen.entries??=new Set();
  for(const entry of hit.entries)target.add(entry);
  return hit.value;
}/*}else{*//*}checked-roots*/

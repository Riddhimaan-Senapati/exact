const scopeNew=()=>({}),/*locals{*/scopeRefs=new Map(),/*}else{*//*}locals*/cacheRefs=new Map();
function scopeUse(kind,identity){/*ordered{*/
  const keys=routeSeen.entries??=[],key=kind+'|'+identity;
  if(keys.length<128)keys.push(key);
  else(keys.size==null?routeSeen.entries=new Set(keys):keys).add(key);
/*}else{*/(routeSeen.entries??=new Set()).add(kind+'|'+identity);/*}ordered*/}
function scopeKeep(identity,scope){if(scope)(routeSeen.children??=new Map()).set(identity,scope);}
function scopeCapture(identity,compute/*shaped{*/,site,key,inputs/*prior{*/,prior/*}else{*//*}prior*//*}else{*//*}shaped*/){const parent=routeSeen,scope=scopeNew();routeSeen=scope;try{return {value:compute(/*shaped{*/site,key,inputs/*prior{*/,prior/*}else{*//*}prior*//*}else{*//*}shaped*/),scope};}finally{routeSeen=parent;scopeKeep(identity,scope);}}

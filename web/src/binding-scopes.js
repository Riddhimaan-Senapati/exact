const scopeNew=()=>({}),/*locals{*/scopeRefs=new Map(),/*}else{*//*}locals*/cacheRefs=new Map();
function scopeUse(kind,identity){(routeSeen.entries??=new Set()).add(kind+'|'+identity);}
function scopeKeep(identity,scope){if(scope)(routeSeen.children??=new Map()).set(identity,scope);}
/*share-roots{*/var scopeReads;
function scopeRoot(id,read){
  if(!scopeReads)return read();
  if(scopeReads.has(id)){scopeUse('d',id+'|');return scopeReads.get(id);}
  const value=read();scopeReads.set(id,value);return value;
}
/*}else{*//*}share-roots*/function scopeCapture(identity,compute/*shaped{*/,site,key,inputs/*prior{*/,prior/*}else{*//*}prior*//*}else{*//*}shaped*/){const parent=routeSeen,scope=scopeNew();routeSeen=scope;/*share-roots{*/const priorReads=scopeReads;scopeReads??=new Map();/*}else{*//*}share-roots*/try{return {value:compute(/*shaped{*/site,key,inputs/*prior{*/,prior/*}else{*//*}prior*//*}else{*//*}shaped*/),scope};}finally{/*share-roots{*/scopeReads=priorReads;/*}else{*//*}share-roots*/routeSeen=parent;scopeKeep(identity,scope);}}

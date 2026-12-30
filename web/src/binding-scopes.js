const scopeNew=()=>({}),/*locals{*/scopeRefs=new Map(),/*}else{*//*}locals*/cacheRefs=new Map();
function scopeUse(kind,identity){(routeSeen.entries??=new Set()).add(kind+'|'+identity);}
function scopeKeep(identity,scope){if(scope)(routeSeen.children??=new Map()).set(identity,scope);}
/*roots{*/let rootReads;
function rootRead(id,read){
  if(!rootReads)return read('');
  const hit=rootReads[id];
  if(hit){
    if(hit.scope!==routeSeen){
      scopeUse('d',id+'|');
      hit.scope=routeSeen;
    }
    return hit.value;
  }
  const value=read('');
  rootReads[id]={scope:routeSeen,value};
  return value;
}
/*}else{*//*}roots*/function scopeCapture(identity,compute/*shaped{*/,site,key,inputs/*prior{*/,prior/*}else{*//*}prior*//*}else{*//*}shaped*/){/*roots{*/const outer=rootReads;rootReads??=[];/*}else{*//*}roots*/const parent=routeSeen,scope=scopeNew();routeSeen=scope;try{return {value:compute(/*shaped{*/site,key,inputs/*prior{*/,prior/*}else{*//*}prior*//*}else{*//*}shaped*/),scope};}finally{/*roots{*/rootReads=outer;/*}else{*//*}roots*/routeSeen=parent;scopeKeep(identity,scope);}}

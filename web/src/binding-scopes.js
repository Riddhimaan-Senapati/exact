const scopeNew=()=>({}),/*locals{*/scopeRefs=new Map(),/*}else{*//*}locals*/cacheRefs=new Map();
function scopeUse(kind,identity/*roots{*/,root/*}else{*//*}roots*/){/*roots{*/
  if(root){
    const token=routeSeen.token??={},block=root.block;
    if(block.token!==token){block.token=token;block.bits=root.bit;}
    else if(block.bits&root.bit)return;
    else block.bits|=root.bit;
  }
  /*}else{*//*}roots*/(routeSeen.entries??=new Set()).add(/*roots{*/root?root.entry:/*}else{*//*}roots*/kind+'|'+identity);}
function scopeKeep(identity,scope){if(scope)(routeSeen.children??=new Map()).set(identity,scope);}
function scopeCapture(identity,compute/*shaped{*/,site,key,inputs/*prior{*/,prior/*}else{*//*}prior*//*}else{*//*}shaped*/){const parent=routeSeen,scope=scopeNew();routeSeen=scope;try{return {value:compute(/*shaped{*/site,key,inputs/*prior{*/,prior/*}else{*//*}prior*//*}else{*//*}shaped*/),scope};}finally{routeSeen=parent;scopeKeep(identity,scope);}}

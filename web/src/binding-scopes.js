const scopeNew=()=>({}),/*locals{*/scopeRefs=new Map(),/*}else{*//*}locals*/cacheRefs=new Map();
function scopeUse(kind,identity){(routeSeen.entries??=new Set()).add(kind+'|'+identity);}
function scopeKeep(identity,scope){if(scope)(routeSeen.children??=new Map()).set(identity,scope);else if(scope===null)routeSeen.children?.delete(identity);}
function scopeCapture(identity,compute/*shaped{*/,site,key,inputs/*prior{*/,prior/*}else{*//*}prior*//*}else{*//*}shaped*/){const prev=routeSeen;let scope=routeSeen=scopeNew();try{const value=compute(/*shaped{*/site,key,inputs/*prior{*/,prior/*}else{*//*}prior*//*}else{*//*}shaped*/);
if(!scope.entries&&!scope.children/*locals{*/&&!scope.locals/*}else{*//*}locals*//*split{*/&&!identity.startsWith('split|')/*}else{*//*}split*/)scope=null;
return {value,scope}}finally{routeSeen=prev;scopeKeep(identity,scope);}}

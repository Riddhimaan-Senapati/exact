const scopeNew=()=>({}),/*locals{*/scopeRefs=new Map(),/*}else{*//*}locals*/cacheRefs=new Map();
function scopeUse(kind,identity){(routeSeen.entries??=new Set()).add(kind+'|'+identity);}
function scopeKeep(identity,scope){/*fast{*/
  if(!scope)return;
  if(scope.entries||scope.locals||scope.children/*split{*/||identity.startsWith('split|')/*}else{*//*}split*/)(routeSeen.children??=new Map()).set(identity,scope);
  else routeSeen.children?.delete(identity);
/*}else{*/if(scope)(routeSeen.children??=new Map()).set(identity,scope);/*}fast*/}
function scopeCapture(identity,compute/*shaped{*/,site,key,inputs/*prior{*/,prior/*}else{*//*}prior*//*}else{*//*}shaped*/){const parent=routeSeen,scope=scopeNew();routeSeen=scope;try{return {value:compute(/*shaped{*/site,key,inputs/*prior{*/,prior/*}else{*//*}prior*//*}else{*//*}shaped*/),scope};}finally{routeSeen=parent;scopeKeep(identity,scope);}}

const scopeNew=()=>({}),/*locals{*/scopeRefs=new Map(),/*}else{*//*}locals*/cacheRefs=new Map();
/*derive-keys{*/const entryKey=k=>k[0]==='b'||k[0]==='r'?k.slice(2):k;
/*}else{*//*}derive-keys*/function scopeUse(kind,identity){(routeSeen.entries??=new Set()).add(/*derive-keys{*/kind==='d'?identity:/*}else{*//*}derive-keys*/kind+'|'+identity);}
function scopeKeep(identity,scope){if(scope)(routeSeen.children??=new Map()).set(identity,scope);}
function scopeCapture(identity,compute/*shaped{*/,site,key,inputs/*prior{*/,prior/*}else{*//*}prior*//*}else{*//*}shaped*/){const parent=routeSeen,scope=scopeNew();routeSeen=scope;try{return {value:compute(/*shaped{*/site,key,inputs/*prior{*/,prior/*}else{*//*}prior*//*}else{*//*}shaped*/),scope};}finally{routeSeen=parent;scopeKeep(identity,scope);}}

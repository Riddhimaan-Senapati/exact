const scopeNew=()=>({}),counts=()=>({/*locals{*/locals:new Map(),/*}else{*//*}locals*/b:new Map()/*binding-only{*//*}else{*/,r:new Map()/*derives{*/,d:new Map()/*}else{*//*}derives*//*}binding-only*/}),cacheRefs=counts(),kinds=Object.keys(cacheRefs);
function scopeUse(kind,identity){(routeSeen[kind]??=new Set()).add(identity);}
function scopeKeep(identity,scope){if(scope)(routeSeen.children??=new Map()).set(identity,scope);}
function scopeCapture(identity,compute/*shaped{*/,site,key,inputs/*prior{*/,prior/*}else{*//*}prior*//*}else{*//*}shaped*/){const parent=routeSeen,scope=scopeNew();routeSeen=scope;try{return {value:compute(/*shaped{*/site,key,inputs/*prior{*/,prior/*}else{*//*}prior*//*}else{*//*}shaped*/),scope};}finally{routeSeen=parent;scopeKeep(identity,scope);}}

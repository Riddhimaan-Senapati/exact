const scopeNew=()=>({}),/*locals{*/scopeRefs=new Map(),/*}else{*//*}locals*/cacheRefs=new Map();
/*names{*/const rootNames=[];
function scopeUse(kind,identity){
const used=routeSeen.entries??=new Set();
if(kind==='d'&&typeof identity==='number'){
 const pair=rootNames[identity]??=[identity+'|','d|'+identity+'|'];
 used.add(pair[1]);
 return pair[0];
}
used.add(kind+'|'+identity);
return identity;
}/*}else{*/function scopeUse(kind,identity){(routeSeen.entries??=new Set()).add(kind+'|'+identity);}/*}names*/
function scopeKeep(identity,scope){if(scope)(routeSeen.children??=new Map()).set(identity,scope);}
function scopeCapture(identity,compute/*shaped{*/,site,key,inputs/*prior{*/,prior/*}else{*//*}prior*//*}else{*//*}shaped*/){const parent=routeSeen,scope=scopeNew();routeSeen=scope;try{return {value:compute(/*shaped{*/site,key,inputs/*prior{*/,prior/*}else{*//*}prior*//*}else{*//*}shaped*/),scope};}finally{routeSeen=parent;scopeKeep(identity,scope);}}

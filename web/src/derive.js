const deriveCache=/*journal{*/cacheTrack(new Map())/*}else{*/new Map()/*}journal*/;
/*recent{*/const scopeNames=[];
function scopeRoot(id){
  const ref=scopeNames[id]??={identity:id+'|',tag:'d|'+id+'|'};
  const block=id>>>5,bit=1<<(id&31);
  if(routeSeen.block!==block){
    routeSeen.block=block;
    routeSeen.bits=0;
  }
  if(!(routeSeen.bits&bit)){
    routeSeen.bits|=bit;
    (routeSeen.entries??=new Set()).add(ref.tag);
  }
  return ref.identity;
}
/*}else{*//*}recent*//*groups{*/function shareFields(a,b,groups){
  if(a===b)return b;
  let same=a.length===b.length,out;
  for(let i=0;i<Math.min(a.length,b.length);i++){
    const x=a[i],y=b[i];
    if(Object.is(x,y))continue;
    const value=groups?shareFields(x,y,false):cacheEqual(x,y)?x:y;
    if(!Object.is(value,x))same=false;
    if(!Object.is(value,y))(out??=b.slice())[i]=value;
  }
  return same?a:out??b;
}
/*}else{*//*}groups*/function derived(id,key,inputs,compute/*groups{*/,groups/*}else{*//*}groups*/){const identity=/*recent{*/key===''?scopeRoot(id):id+'|'+key;if(key!=='')scopeUse('d',identity);const /*}else{*//*root{*/id/*}else{*/id+'|'+key/*}root*//*scoped{*/;scopeUse('d',identity);const /*}else{*/,/*}scoped*//*}recent*/old=deriveCache.get(identity);if(old&&cacheEqual(old.inputs,inputs))return old.inputs=inputs,old.value;const next=compute(),value=/*groups{*/groups&&old?shareFields(old.value,next,true):/*}else{*//*}groups*/old&&cacheEqual(old.value,next)?old.value:next;deriveCache.set(identity,{inputs,value});return value;}

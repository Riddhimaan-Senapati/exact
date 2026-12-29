const deriveCache=/*journal{*/cacheTrack(new Map())/*}else{*/new Map()/*}journal*/;
/*groups{*/function shareFields(a,b,groups){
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
/*}else{*//*}groups*/function derived(id,key,inputs,compute/*groups{*/,groups/*}else{*//*}groups*/){
  /*scoped{*/const reads=key===''&&routeSeen.reads,hit=reads&&reads.get(id);
  if(hit&&cacheEqual(hit.entry.inputs,inputs)){
    if(hit.scope!==routeSeen){
      (routeSeen.entries??=new Set()).add(hit.tag);
      hit.scope=routeSeen;
    }
    hit.entry.inputs=inputs;
    return hit.entry.value;
  }
  /*}else{*//*}scoped*/const identity=/*root{*/id/*}else{*/id+'|'+key/*}root*//*scoped{*/;scopeUse('d',identity);const /*}else{*/,/*}scoped*/old=deriveCache.get(identity);
  if(old&&cacheEqual(old.inputs,inputs)){
    old.inputs=inputs;
    /*scoped{*/if(reads)reads.set(id,{entry:old,scope:routeSeen,tag:'d|'+identity});
    /*}else{*//*}scoped*/return old.value;
  }
  const next=compute(),value=/*groups{*/groups&&old?shareFields(old.value,next,true):/*}else{*//*}groups*/old&&cacheEqual(old.value,next)?old.value:next;
  /*scoped{*/const entry={inputs,value};
  deriveCache.set(identity,entry);
  if(reads)reads.set(id,{entry,scope:routeSeen,tag:'d|'+identity});
  /*}else{*/deriveCache.set(identity,{inputs,value});/*}scoped*/return value;
}

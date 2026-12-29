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
/*}else{*//*}groups*//*paths{*/deriveCache.forget=label=>{
  const sep=label.indexOf('|',2),id=+label.slice(2,sep),key=label.slice(sep+1);
  if(!key)return deriveCache.delete(id+'|');
  const rows=deriveCache.get(id);
  if(rows?.delete(key)&&!rows.size)deriveCache.delete(id);
};
/*}else{*//*}paths*/function derived(id,key,inputs,compute/*groups{*/,groups/*}else{*//*}groups*/){/*paths{*/
  key=String(key);
  let cache=key?deriveCache.get(id):deriveCache;
  const identity=key||id+'|',old=cache?.get(identity),label=old?.label??'d|'+id+'|'+key;
  scopeUse(label);
/*}else{*/const identity=/*root{*/id/*}else{*/id+'|'+key/*}root*//*scoped{*/;scopeUse('d',identity);const /*}else{*/,/*}scoped*/old=deriveCache.get(identity);/*}paths*/if(old&&cacheEqual(old.inputs,inputs))return old.inputs=inputs,old.value;const next=compute(),value=/*groups{*/groups&&old?shareFields(old.value,next,true):/*}else{*//*}groups*/old&&cacheEqual(old.value,next)?old.value:next;/*paths{*/
  if(!cache)deriveCache.set(id,cache=/*journal{*/cacheTrack(new Map())/*}else{*/new Map()/*}journal*/);
  cache.set(identity,{inputs,value,label});
/*}else{*/deriveCache.set(identity,{inputs,value});/*}paths*/return value;}

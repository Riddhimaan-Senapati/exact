/*indexed{*/const deriveRoots=[];
class DeriveCache extends Map {
  set(key,entry){
    if(entry.id!==undefined)deriveRoots[entry.id]=entry;
    return super.set(key,entry)
  }
  delete(key){
    const id=super.get(key)?.id;
    if(id!==undefined)deriveRoots[id]=undefined;
    return super.delete(key)
  }
  clear(){
    deriveRoots.length=0;
    super.clear()
  }
}
/*}else{*//*}indexed*/const deriveCache=/*journal{*/cacheTrack(/*}else{*//*}journal*/new /*indexed{*/DeriveCache/*}else{*/Map/*}indexed*/()/*journal{*/)/*}else{*//*}journal*/;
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
/*}else{*//*}groups*/function derived(id,key,inputs,compute/*groups{*/,groups/*}else{*//*}groups*/){/*indexed{*/
  const root=key==='',cached=root&&deriveRoots[id],identity=cached?cached.identity:id+'|'+key;
  if(cached)scopeUse(null,cached.tag);
  else scopeUse('d',identity);
  const old=root?cached:deriveCache.get(identity);
  /*}else{*/const identity=/*root{*/id/*}else{*/id+'|'+key/*}root*//*scoped{*/;scopeUse('d',identity);const /*}else{*/,/*}scoped*/old=deriveCache.get(identity);/*}indexed*/if(old&&cacheEqual(old.inputs,inputs))return old.inputs=inputs,old.value;
  const next=compute(),value=/*groups{*/groups&&old?shareFields(old.value,next,true):/*}else{*//*}groups*/old&&cacheEqual(old.value,next)?old.value:next;
  deriveCache.set(identity,/*indexed{*/root?{inputs,value,id,identity,tag:'d|'+identity}:/*}else{*//*}indexed*/{inputs,value});
  return value;
}

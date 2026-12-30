const deriveCache=/*journal{*/cacheTrack(/*recent{*/new class extends Map {
  recent=[];
  set(identity,entry){
    this.recent[entry.id&511]=entry;
    return super.set(identity,entry);
  }
  delete(identity){
    const entry=this.get(identity);
    if(entry)this.recent[entry.id&511]=null;
    return super.delete(identity);
  }
  clear(){
    this.recent.length=0;
    super.clear();
  }
}/*}else{*/new Map()/*}recent*/)/*}else{*/new Map()/*}journal*/;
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
/*}else{*//*}groups*/function derived(id,key,inputs,compute/*groups{*/,groups/*}else{*//*}groups*/){/*recent{*/
  let old=deriveCache.recent[id&511];
  if(!old||old.id!==id||old.key!==key){
    old=deriveCache.get(id+'|'+key);
    if(old)deriveCache.recent[id&511]=old;
  }
  const identity=old?old.identity:id+'|'+key,tag=old?old.tag:'d|'+identity;
  scopeUse('d',identity,tag);
  /*}else{*/const identity=/*root{*/id/*}else{*/id+'|'+key/*}root*//*scoped{*/;scopeUse('d',identity);const /*}else{*/,/*}scoped*/old=deriveCache.get(identity);/*}recent*/if(old&&cacheEqual(old.inputs,inputs))return old.inputs=inputs,old.value;const next=compute(),value=/*groups{*/groups&&old?shareFields(old.value,next,true):/*}else{*//*}groups*/old&&cacheEqual(old.value,next)?old.value:next;deriveCache.set(identity,{/*recent{*/id,key,identity,tag,/*}else{*//*}recent*/inputs,value});return value;}

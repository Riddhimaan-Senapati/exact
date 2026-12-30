/*path-map{*/// A declaration owns either one path or a map of its live paths. The journal
// and the last owner still address an entry by the original "id|path" name.
function deriveMap(){
  const slots=[];
  return {
    size:0,
    read(id,key){
      const row=slots[id];
      return row?.key===key?row:row?.get?.(key);
    },
    get(name){
      const i=name.indexOf('|');
      return this.read(+name.slice(0,i),name.slice(i+1));
    },
    set(name,value){
      const id=parseInt(name,10),row=slots[id],key=value.key;
      if(!row||row.key===key){
        if(!row)this.size++;
        slots[id]=value;
      }else{
        const rows=row.key===undefined?row:slots[id]=new Map([[row.key,row]]);
        const n=rows.size;
        this.size+=rows.set(key,value).size-n;
      }
      return this;
    },
    delete(name){
      const i=name.indexOf('|'),id=+name.slice(0,i),key=name.slice(i+1),row=slots[id];
      if(!row)return false;
      if(row.key===key)slots[id]=undefined;
      else{
        if(!row.delete?.(key))return false;
        if(row.size===1)slots[id]=row.values().next().value;
      }
      this.size--;
      return true;
    },
    clear(){slots.length=this.size=0;}
  };
}
/*}else{*//*}path-map*/const deriveCache=/*journal{*/cacheTrack(/*}else{*//*}journal*//*path-map{*/deriveMap()/*}else{*/new Map()/*}path-map*//*journal{*/)/*}else{*//*}journal*/;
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
/*}else{*//*}groups*/function derived(id,key,inputs,compute/*groups{*/,groups/*}else{*//*}groups*/){/*path-map{*/
  key=String(key);
  const old=deriveCache.read(id,key),entry=old?.entry??'d|'+id+'|'+key;
  scopeUse(null,entry);
  /*}else{*/const identity=/*root{*/id/*}else{*/id+'|'+key/*}root*//*scoped{*/;scopeUse('d',identity);const /*}else{*/,/*}scoped*/old=deriveCache.get(identity);/*}path-map*/if(old&&cacheEqual(old.inputs,inputs))return old.inputs=inputs,old.value;const next=compute(),value=/*groups{*/groups&&old?shareFields(old.value,next,true):/*}else{*//*}groups*/old&&cacheEqual(old.value,next)?old.value:next;deriveCache.set(/*path-map{*/id+'|'+key/*}else{*/identity/*}path-map*/,{inputs,value/*path-map{*/,key,entry/*}else{*//*}path-map*/});return value;}

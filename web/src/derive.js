const deriveCache=/*journal{*/cacheTrack(/*recent{*/new class extends Map{
  revision=0;
  set(k,v){this.revision++;return super.set(k,v)}
  delete(k){this.revision++;return super.delete(k)}
  clear(){this.revision++;super.clear()}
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
const cell=cacheUndo?((cacheUndo.reads??=[])[id%251]??={}):{};
if(cell.id!==id||cell.key!==key){
  cell.id=id;
  cell.key=key;
  cell.identity=id+'|'+key;
  cell.member='d|'+cell.identity;
  cell.revision=-1;
}
(routeSeen.entries??=new Set()).add(cell.member);
if(cell.revision!==deriveCache.revision){
  cell.old=deriveCache.get(cell.identity);
  cell.revision=deriveCache.revision;
}
const {identity,old}=cell;
/*}else{*/const identity=/*root{*/id/*}else{*/id+'|'+key/*}root*//*scoped{*/;scopeUse('d',identity);const /*}else{*/,/*}scoped*/old=deriveCache.get(identity);/*}recent*/if(old&&cacheEqual(old.inputs,inputs))return old.inputs=inputs,old.value;const next=compute(),value=/*groups{*/groups&&old?shareFields(old.value,next,true):/*}else{*//*}groups*/old&&cacheEqual(old.value,next)?old.value:next;deriveCache.set(identity,{inputs,value});return value;}

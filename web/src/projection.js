function $projection(id,key,value,check,name){
  const identity=id+'|'+key;
  scopeUse('d',identity);
  const old=deriveCache.get(identity);
  if(old){
    if(Object.is(value,old.value))return value;
    // Remember an equal copy without changing the result seen by earlier readers.
    if(cacheEqual(value,old.latest??old.value)){
      old.latest=value;
      return old.value;
    }
  }
  check(value,name);
  deriveCache.set(identity,{value});
  return value;
}

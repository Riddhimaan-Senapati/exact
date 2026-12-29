let $roots;
function $view(read){
  return ()=>{
    $roots=new Map();
    try{return read()}finally{$roots=null}
  }
}
function $root(identity,key,read){
  const values=$roots;
  if(!values||key!=='')return read(key);
  const value=values.get(identity);
  if(value!==undefined){
    scopeUse('d',identity);
    return value;
  }
  const next=read(key);
  values.set(identity,next);
  return next;
}

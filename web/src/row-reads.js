let $rowReads;
function $rowView(view){
  const outer=$rowReads;
  $rowReads=new Map();
  try{return view()}
  finally{$rowReads=outer}
}
function $sameFrame(a,b){
  if(a===b)return true;
  if(a.length!==b.length)return false;
  for(let i=0;i<a.length;i++)if(!Object.is(a[i],b[i]))return false;
  return true;
}
function $rowRead(read){
  return (key,items,indices)=>{
    const last=$rowReads?.get(read);
    if(last&&last.scope===routeSeen&&last.key===key&&$sameFrame(items,last.items)&&$sameFrame(indices,last.indices))return last.value;
    const value=read(key,items,indices);
    $rowReads?.set(read,{scope:routeSeen,key,items,indices,value});
    return value;
  };
}

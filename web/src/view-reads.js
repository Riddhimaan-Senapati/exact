let $viewReads;
function $readView(render){
  const prior=$viewReads;
  $viewReads=[];
  try{return render();}finally{$viewReads=prior;}
}
function $viewReader(slot,read){
  return key=>{
    const seen=$viewReads;
    if(!seen||key!=='')return read(key);
    if(seen[slot]!==routeSeen){
      seen[slot+1]=read(key);
      seen[slot]=routeSeen;
    }
    return seen[slot+1];
  };
}

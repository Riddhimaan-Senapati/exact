let nextRoot=0,rootFrame;
function readView(draw){
  const outer=rootFrame;
  rootFrame={scope:routeSeen,values:[]};
  try{return draw()}finally{rootFrame=outer}
}
function viewRoot(read){
  const id=nextRoot++;
  return key=>{
    if(!rootFrame||key!=='')return read(key);
    const {scope,values}=rootFrame;
    if(Object.hasOwn(values,id))return values[id];
    const caller=routeSeen;
    routeSeen=scope;
    try{
      const value=read(key);
      values[id]=value;
      return value;
    }finally{routeSeen=caller}
  };
}

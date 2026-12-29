let fieldFrame;
function eachField(list,key,emit,site){
  const outer=fieldFrame;
  fieldFrame={list};
  try{return each(list.map((v,i)=>[v,i]),key,emit,site);}
  finally{fieldFrame=outer}
}
function sameFieldList(a,b){
  const frame=fieldFrame;
  if(!frame||a!==frame.list)return shapeSameInputs(a,b);
  if(b!==frame.previous){
    frame.same=shapeSameInputs(a,b);
    frame.previous=b;
  }
  return frame.same;
}

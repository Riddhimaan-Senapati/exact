let viewPair;
function pairedView(render){
  return ()=>{
    viewPair=[];
    try{return render();}finally{viewPair=null;}
  };
}
const cacheEqual=(a,b)=>Object.is(a,b)||(Array.isArray(a)&&Array.isArray(b)&&
  (viewPair&&a.length>=64?compareRecord(a,b,viewPair):shapeSameInputs(a,b)));
function compareRecord(a,b,pair){
  const i=(a.length&15)*3;
  if(pair[i]===a&&pair[i+1]===b)return pair[i+2];
  const same=shapeSameInputs(a,b);
  pair[i]=a;
  pair[i+1]=b;
  pair[i+2]=same;
  return same;
}

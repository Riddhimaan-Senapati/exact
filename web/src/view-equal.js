let viewPairs;
function compareView(read){
  viewPairs=[];
  try{return read();}finally{viewPairs=undefined;}
}
function equalLists(a,b){
  if(!viewPairs||a.length<8||a.length!==b.length)return shapeSameInputs(a,b);
  const i=(a.length&63)*3;
  if(viewPairs[i]===a&&viewPairs[i+1]===b)return viewPairs[i+2];
  const same=shapeSameInputs(a,b);
  viewPairs[i]=a;
  viewPairs[i+1]=b;
  viewPairs[i+2]=same;
  return same;
}
const cacheEqual=(a,b)=>Object.is(a,b)||(Array.isArray(a)&&Array.isArray(b)&&equalLists(a,b));

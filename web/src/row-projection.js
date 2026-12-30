// The first read in each scope registers the key and checks the record.
// A view drops this reference on return, including after a refusal.
let projection;
function projected(id,key,input,label){
  const last=projection;
  if(last&&last.id===id&&last.input===input&&last.scope===routeSeen&&last.key===key)return last.value;
  const value=derived(id,key,[input],()=>finite(input,label));
  if(last){last.id=id;last.input=input;last.key=key;last.scope=routeSeen;last.value=value}
  return value;
}

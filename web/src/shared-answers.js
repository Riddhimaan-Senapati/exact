let $held=[];
const $peers={/*peers*/};
function $answerKey(row){return row.signature??/*esm{*/row.lastKey??/*}else{*//*}esm*/JSON.stringify(row.identity);}
function $request(row){return row.active/*esm{*/??row.seq/*}else{*//*}esm*/;}
function $peersOf(row,index){return $peers[/*keyed{*/row.family??/*}else{*//*}keyed*/index];}
// Keep the arguments of each accepted value, even if another request is due.
function $answered(index,request){
  const row=resources[index];
  if($peersOf(row,index))row.answer=/*drops{*/row.dropped===request?null:/*}else{*//*}drops*/$answerKey(row);
}
/*drops{*/// A reply that was on its way at sign-out cannot supply an answer to lend.
function $dropAnswers(){
  $held=[];
  for(const row of resources){row.dropped=$request(row);row.answer=null;}
}
/*}else{*//*}drops*/
// A row that asked in this turn starts from the answer that a peer held before this turn.
function $takeAnswers(){
  let took=false;
  for(const [index,row]of resources.entries()){
    if(!row.enabled){row.answer=null;continue;}
    const peers=$peersOf(row,index),was=$held[index];
    if(!peers/*keyed{*/||row.members/*}else{*//*}keyed*/||!row.pending)continue;
    const key=$answerKey(row);
    // The same request is still on its way.
    if(row.answer===key||was?.enabled/*keyed{*/&&was.key===row.key/*}else{*//*}keyed*/&&$request(was)===$request(row))continue;
    const held=peers/*keyed{*/.flatMap(i=>$held[i]?.members||[i])/*}else{*//*}keyed*/.map(i=>$held[i])
      .find(r=>r?.enabled&&!r.failed&&r.answer===key);
    if(held){row.value=held.value;row.answer=key;took=true;}
  }
  return took;
}
// Later questions can read a taken answer. A second pass keeps the module calls of the first.
function $shareAnswers(){
  while($takeAnswers()){
    /*current{*/$settled();/*}else{*//*}current*/
    /*esm{*/const jobs=$appPending;/*}else{*//*}esm*/
    /*gates*/
    /*esm{*/$appPending=[...jobs,...$appPending];/*}else{*//*}esm*/
  }
}

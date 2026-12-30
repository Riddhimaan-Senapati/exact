function $changed(i){
  if(!$bv[i]++&&$bv.bits)$bv.bits[i>>>5]|=1<<i;
}
function $snapshot(a,b){
  let bits=$bv.bits;
  if(!bits){
    bits=$bv.bits=new Uint32Array(Math.ceil($bv.length/32));
    for(let i=0;i<$bv.length;i++)if($bv[i])bits[i>>>5]|=1<<i;
  }
  if((bits[a>>>5]>>>a&127)===127)return $bv.slice(a,b);
  let pairs;
  for(let j=a>>>5;j<=((b-1)>>>5);j++){
    let word=bits[j];
    while(word){
      const i=32*j+31-Math.clz32(word);
      word&=~(1<<i);
      if(i<a||i>=b)continue;
      if(!pairs)pairs=[];
      if(pairs.length===12)return $bv.slice(a,b);
      pairs.push(i,$bv[i]);
    }
  }
  return pairs||0;
}

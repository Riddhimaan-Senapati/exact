// A snapshot slices $bv, so restoring it discards the group cache.
// Only use a log entry while its stamp is still live on the slot.
let $stamp=0;
const $edits=Array(16);
function $touch(slot){
  $bv[slot]=++$stamp;
  $edits[$stamp&15]=slot;
}
function $latest(mask){
  const groups=$bv.groups??=new Map(),old=groups.get(mask);
  const after=old?.at||0;
  let value=old?.value||0;
  if(after===$stamp)return value;
  for(let at=$stamp;at>after&&at>$stamp-16;at--){
    const slot=$edits[at&15];
    if($bv[slot]===at&&mask[slot]==='1'){
      value=at;
      break;
    }
  }
  if(value<=after&&after<$stamp-16){
    for(let i=0;i<$bv.length;i++)if($bv[i]>value&&mask[i]==='1')value=$bv[i];
  }
  groups.set(mask,{at:$stamp,value});
  return value;
}

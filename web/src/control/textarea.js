function writeTextarea(n,value){
  const old=n.value;
  if(old===value)return;
  if(n!==document.activeElement||/*atoms{*/!n._styled&&(/*}else{*//*}atoms*/!old/*control.unsupported*//*atoms{*/)/*}else{*//*}atoms*/){n.value=value;return}
  if(value/*control.single*/)value=value.replace(/[\r\n]/g,'');
  let i=0,end=old.length,to=value.length;
/*multiline{*/
  // A draft can have long unchanged runs on either side of one edit.
  while(i+256<=end&&value.startsWith(old.slice(i,i+256),i))i+=256;
/*}else{*//*}multiline*/
  while(i<end&&old[i]===value[i])i++;
/*multiline{*/
  while(end-i>=256&&to-i>=256&&value.endsWith(old.slice(end-256,end),to)){
    end-=256;
    to-=256;
  }
/*}else{*//*}multiline*/
  for(;end>i&&to>i&&old[end-1]===value[to-1];end--)to--;
  let {selectionStart:a,selectionEnd:b,selectionDirection}=n;
  if(b>i){
    // Shift a selection in the unchanged suffix. Drop a selection over new text.
    b=Math.max(b,end)-end+to;
    a=a<end?b:a-end+to
  }
  // Two ASCII characters always break apart except for CR followed by LF.
  if(Intl.Segmenter&&[a,b].some(p=>/\r|[^\x00-\x7f]/.test(value.slice(p-1,p+1)))){
    const chars=new Intl.Segmenter().segment(value);
    for(const p of [a,b]){
      const c=chars.containing(p);
      if(c?.index<p){
        // If the edit extends the previous character, skip the rest of the replacement too.
        const last=p===i&&to>p?chars.containing(to-1):c;
        a=b=last.index+last.segment.length
      }
    }
  }
/*atoms{*/  if(n._styled)return n._styled.rewrite(value,a,b);
/*}else{*//*}atoms*/  n.setRangeText(value.slice(i,to),i,end);
  n.setSelectionRange(a,b,selectionDirection)
}

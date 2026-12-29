function writeTextarea(n,value){
  const old=n.value;
  if(old===value)return;
  if(n!==document.activeElement||/*atoms{*/!n._styled&&(/*}else{*//*}atoms*/!old/*control.unsupported*//*atoms{*/)/*}else{*//*}atoms*/){n.value=value;return}
  if(value/*control.single*/)value=value.replace(/[\r\n]/g,'');
  let i=0,end=old.length,to=value.length;
  while(i<end&&old[i]===value[i])i++;
  for(;end>i&&to>i&&old[end-1]===value[to-1];end--)to--;
  let {selectionStart:a,selectionEnd:b,selectionDirection:d}=n;
  if(b>i){
    // Shift a selection in the unchanged suffix. Drop a selection over new text.
    b=Math.max(b,end)-end+to;
    a=a<end?b:a-end+to
  }
  // A new character can span an end of the selection. Put the caret after it.
  let chars;
  if(Intl.Segmenter)for(const p of a===b?[a]:[a,b])if(p&&p<value.length){
    chars??=new Intl.Segmenter().segment(value);
    let c=chars.containing(p);
    if(c?.index<p){
      // If the edit extends the previous character, skip the rest of the replacement too.
      if(p===i&&to>p)c=chars.containing(to-1);
      a=b=c.index+c.segment.length
    }
  }
/*atoms{*/  if(n._styled)return n._styled.rewrite(value,a,b);
/*}else{*//*}atoms*/  n.setRangeText(value&&value.slice(i,to),i,end);
  n.setSelectionRange(a,b,d)
}

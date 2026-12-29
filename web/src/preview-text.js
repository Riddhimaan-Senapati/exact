function previewText(text,value){
  const old=text.data;
  if(old===value)return;
  let end=old.length,next=value.length;
  if(Math.min(end,next)<4096){text.data=value;return;}
  const sizes=[4096,256,16,1];
  for(const n of sizes){
    while(end>=n&&next>=n&&old.slice(end-n,end)===value.slice(next-n,next)){
      end-=n;
      next-=n;
    }
  }
  let start=0;
  const limit=Math.min(end,next);
  for(const n of sizes){
    while(start+n<=limit&&old.slice(start,start+n)===value.slice(start,start+n))start+=n;
  }
  text.replaceData(start,end-start,value.slice(start,next));
}

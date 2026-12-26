let routeResult=null,routeReceivers=[];
function routeResults({stack}){
  const {receive,value}=routeResult||{},from=stack.at(-1)[0],to=routeTop()[0];
  if(from!==to){
    if(receive)routeReceivers=[...routeReceivers,{from,to,receive}];
    else if(routeResult)routeReceivers.find(r=>r.from===to&&r.to===from)?.receive(value);
  }
  routeResult=null;
  routeReceivers=routeReceivers.filter(({from,to})=>nav.tabs.some(([,visits])=>visits.some((visit,i)=>visit[0]===to&&visits[i-1]?.[0]===from)));
}

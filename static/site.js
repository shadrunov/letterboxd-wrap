for(const section of document.querySelectorAll('section')){
  const buttons = [...section.querySelectorAll('header button:not([data-activity-period])')];
  buttons.forEach((button,index)=>button.onclick=()=>{
    buttons.forEach(b=>b.setAttribute('aria-pressed',String(b===button)));
    section.querySelectorAll('.panel').forEach((panel,i)=>panel.hidden=i!==index);
  });
}
const activityPeriods=document.querySelectorAll('[data-activity-period]');
const activityCharts=document.querySelectorAll('[data-activity-chart]');
for(const button of activityPeriods){
  button.onclick=()=>{
    const period=button.dataset.activityPeriod;
    for(const tab of activityPeriods) tab.setAttribute('aria-pressed',String(tab===button));
    for(const chart of activityCharts) chart.hidden=chart.dataset.activityChart!==period;
  };
}
const share=document.querySelector('#share');
share.onclick=async()=>{
  try{
    if(navigator.share) await navigator.share({title:document.title,url:location.href});
    else {await navigator.clipboard.writeText(location.href);share.textContent='Copied';setTimeout(()=>share.textContent='Share',1800);}
  } catch(e){if(e.name!=='AbortError')window.prompt('Copy link',location.href);}
};
const tip=document.createElement('div');
tip.id='tip';
document.body.append(tip);
let closeTimer;
let current;
function dismiss(){
  clearTimeout(closeTimer);
  closeTimer=setTimeout(()=>{tip.classList.remove('active');current=null},350);
}
function tooltip(e){
  const target=e.target.closest('[data-tip]');
  if(!target){if(current&&!closeTimer)dismiss();return}
  clearTimeout(closeTimer);
  closeTimer=null;
  if(current===target)return;
  current=target;
  const [main,...lines]=target.dataset.tip.split('|');
  tip.replaceChildren();
  if(target.closest('.distribution')){
    const stars=document.createElement('span');
    stars.className='stars';
    stars.textContent=main;
    tip.append(stars,lines.join(' '));
  }else{
    tip.textContent=main;
    if(lines.length){
      const detail=document.createElement('small');
      detail.textContent=lines.join('\n');
      tip.append(detail);
    }
  }
  const rect=(target.querySelector('i')||target).getBoundingClientRect();
  const x=rect.left+rect.width/2;
  tip.style.left=Math.max(4,Math.min(innerWidth-tip.offsetWidth-4,x-tip.offsetWidth/2))+'px';
  tip.style.top=Math.max(4,rect.top-tip.offsetHeight-12)+'px';
  tip.classList.add('active');
}
document.addEventListener('pointermove',tooltip);
document.addEventListener('focusin',tooltip);
document.addEventListener('focusout',dismiss);
document.documentElement.addEventListener('pointerleave',dismiss);
document.addEventListener('scroll',()=>{tip.classList.remove('active');current=null});
for(const number of document.querySelectorAll('.statistic .value,.week-summary strong')){
  if(/^\d+$/.test(number.textContent)) number.textContent=Number(number.textContent).toLocaleString('en-US');
}
const accounts=document.querySelector('.accounts');
document.addEventListener('click',event=>{
  if(!accounts.contains(event.target))accounts.open=false;
});
document.addEventListener('keydown',event=>{
  if(event.key==='Escape'&&accounts.open){
    accounts.open=false;
    accounts.querySelector('summary').focus();
  }
});
for(const image of document.querySelectorAll('.portrait img')){
  image.onerror=()=>image.remove();
  if(image.complete&&!image.naturalWidth)image.remove();
}
for(const group of document.querySelectorAll('.expandable')){
  if(group.closest('.crew'))continue;
  const items=[...group.querySelectorAll(':scope > a')];
  const limit=group.matches('.people')?10:group.matches('.eight')?8:204;
  if(items.length<=limit) continue;
  const button=document.createElement('button');
  button.className='more';
  function toggle(expanded){
    for(const item of items.slice(limit)) item.hidden=!expanded;
    button.textContent=expanded?'Show less':'Show more';
    button.setAttribute('aria-expanded',String(expanded));
  }
  toggle(false);
  button.onclick=()=>toggle(button.getAttribute('aria-expanded')!=='true');
  group.append(button);
}
for(const panel of document.querySelectorAll('.crew')){
  const extra=panel.querySelectorAll('.rank:nth-of-type(n+6)');
  if(!extra.length)continue;
  const button=document.createElement('button');
  button.className='more';
  function toggle(expanded){
    extra.forEach(row=>row.hidden=!expanded);
    button.textContent=expanded?'Show less':'Show more';
    button.setAttribute('aria-expanded',String(expanded));
  }
  toggle(false);
  button.onclick=()=>toggle(button.getAttribute('aria-expanded')!=='true');
  panel.append(button);
}

for(const section of document.querySelectorAll('section')){
  const buttons = [...section.querySelectorAll('header button')];
  buttons.forEach((button,index)=>button.onclick=()=>{
    buttons.forEach(b=>b.setAttribute('aria-pressed',String(b===button)));
    section.querySelectorAll('.panel').forEach((panel,i)=>panel.hidden=i!==index);
  });
}
const share=document.querySelector('#share');
share.onclick=async()=>{
  try{
    if(navigator.share) await navigator.share({title:document.title,url:location.href});
    else {await navigator.clipboard.writeText(location.href);share.textContent='Link copied';}
  } catch(e){if(e.name!=='AbortError')window.prompt('Copy link',location.href);}
};
const tip=document.createElement('div');
tip.id='tip';
document.body.append(tip);
document.addEventListener('pointermove',e=>{
  const target=e.target.closest('[data-tip]');
  tip.hidden=!target;
  if(!target)return;
  tip.textContent=target.dataset.tip;
  tip.style.left=Math.max(4,Math.min(innerWidth-tip.offsetWidth-4,e.clientX-tip.offsetWidth/2))+'px';
  tip.style.top=Math.max(4,e.clientY-tip.offsetHeight-12)+'px';
});
document.addEventListener('scroll',()=>tip.hidden=true);
for(const number of document.querySelectorAll('.statistic .value')){
  if(/^\d+$/.test(number.textContent)) number.textContent=Number(number.textContent).toLocaleString('en-US');
}

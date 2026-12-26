const stage=document.getElementById('stage')
const paths=[
'M4 27L11 20M6 16L16 26M10 19L22 4L30 2L27 12L14 23Z M15 18L24 9 M3 27L7 30',
'M4 14L7 7L15 4L22 6L27 13L26 27L21 29L19 22L21 18L6 16Z M6 20H14L17 25L10 28L4 26Z M9 11H13 M18 10L24 14',
'M4 6L10 4Q16 13 22 4L28 6L31 12L25 16L23 29H9L7 16L1 12Z M8 15L16 19L24 15 M12 24H20 M16 17V28',
'M6 4H16L21 11L17 15L28 21L22 29L9 23L8 15L4 11Z M9 16L18 13 M13 23L17 17 M19 26L23 20',
'M6 5H26L28 10L25 12L30 23L21 28L16 20L11 28L2 23L7 12L4 10Z M6 10H26 M13 12L11 19 M20 12L21 19 M16 5V10',
'M8 3H24L21 11L23 21L27 25L26 29H4V24L12 19L10 11Z M10 11H21 M13 19L20 16 M5 25H22',
'M5 5L9 3L14 8L21 4L26 7L20 13L15 12L10 13Z M17 14L22 16L17 25L10 29L12 18Z'
]
const iconColors=['#e79277','#b5cd69','#ce8c75','#78a9da','#a2c4da','#a3b6d2','#c399dd']
const sets=[
  [
    ['武器','火龙大剑·改',[4,2,1],[0,1,0],180],
    ['头部','火龙头盔',[3,1],[0,0],40],
    ['身体','火龙胸甲',[2,1],[0,0],60],
    ['腕部','铠裂腕甲',[2],[0],45],
    ['腰部','铠裂腰甲',[1],[0],45],
    ['脚部','铠裂腿甲',[3],[0],45],
    ['护石','攻击护石Ⅰ',[],[],0]
  ],
  [
    ['武器','铁刀',[1],[0],120],['头部','猎人头盔',[],[],28],['身体','猎人铠甲',[1],[0],36],['腕部','猎人腕甲',[],[],32],['腰部','猎人腰甲',[1],[0],34],['脚部','猎人腿甲',[],[],38],['护石','防御护石',[],[],0]
  ]
]
let mode=0, view='equip', item=0, socket=1, choice=1, modeChoice=1, forgeChoice=0, previous='equip'
let money=5000,ore=7,upgrades=[false,false,false,false]

// The sample catalog keeps decoration identity, socket size and skill separate.
const jewelDefs=[
 ['取下装饰品',0,0,0,0,0],
 ['达人珠',1,1,1,5,20], ['痛击珠',2,2,1,3,30],
 ['匠珠',3,3,1,3,50], ['攻击珠Ⅱ',4,4,2,2,80],
 ['铁壁珠',2,5,1,4,30], ['研磨珠',1,9,1,3,20],
 ['体术珠',2,10,1,5,30], ['回避珠',2,11,1,3,30],
 ['跳跃珠',2,12,1,4,30], ['超心珠',2,13,1,2,40],
 ['缩短珠',2,14,1,3,40], ['速纳珠',2,15,1,3,30],
 ['防音珠',3,16,1,2,50], ['耐震珠',3,17,1,3,50],
 ['达人珠Ⅱ',4,1,2,2,80], ['铁壁珠Ⅱ',4,5,2,2,80],
 ['体术珠Ⅱ',4,10,2,2,80], ['回避珠Ⅱ',4,11,2,1,80],
 ['拔属珠',2,8,1,2,30]
].map(([name,size,skillId,points,stock,price])=>({name,size,skillId,points,stock,price}))
const jewels=jewelDefs.map(d=>d.name)
const jewelIds=jewelDefs.map((_,i)=>i).slice(1)
// Initial stock excludes the jewels already in #01 and #02.
let jewelStock=jewelDefs.map(d=>d.stock)
const sellPrice=jewelDefs.map(d=>d.price)
const gemSize=n=>jewelDefs[n]?.size||0
const gemSkill=n=>jewelDefs[n]?.skillId||0

// Skill color is shared by the loose jewel and its inlay.
const stoneTints={1:stoneColors[1],2:stoneColors[2],3:stoneColors[3],4:stoneColors[4],5:'#edb568',8:'#f8c063',9:'#eacb80',10:'#95d576',11:'#78c8e8',12:'#96e3b0',13:'#ed6581',14:'#aba1f4',15:'#b4cdd9',16:'#f7d782',17:'#dc9271'}
const jewelTint=n=>stoneTints[gemSkill(n)]||stoneColors[gemSize(n)]
const gemGlyph=n=>looseStone(gemSize(n),jewelTint(n),true)


const places={equip:'道具箱　〉 更换装备',status:'菜单　〉 人物状态',forge:'铁匠工房　〉 武器客制',mode:'道具箱　〉 切换装备系统'}
const modelabel=m=>m?'Classic':'Newtype'
const inventory=()=>sets[mode]
const equip=()=>inventory()[item]
const ask=(s,v,cl='')=>'<div class="r"><span class="statlabel">'+s+'</span><b class="'+cl+'">'+v+'</b></div>'
const sec=s=>'<div class="section">'+s+'</div>'
const gearIcon=i=>'<span class="ico"><svg viewBox="0 0 32 32"><path d="'+paths[i]+'" stroke="#150f0b" stroke-width="1.6" stroke-linejoin="round" stroke-linecap="round" fill="'+(mode?'#93adc5':iconColors[i])+'"/></svg></span>'
const icon=(n,j,k)=>n?slot(n,gemSize(j),k?'armor':'weapon',jewelTint(j)):'━'
const key=(b,l,fn)=>'<button class="footkey" data-cmd="'+fn+'"><span class="key k'+b+'">'+b+'</span>'+l+'</button>'

// Skill, armor and charm values from the YAML files in equipment-newtype/tests/fixtures/base/
const rules={"caps":[0,7,3,0,4,2,1,1],"attack":[0,3,6,9,12],"atkAffinity":[0,0,0,0,5],"weak":[0,15,30,50],"zone":45,"eye":[0,5,10,15,20,25,30,35],"restore":5,"innate":{"R1":{"attack_boost":2},"R2":{"weakness_exploit":2},"R3":{"guard":1},"R6":{"attack_boost":1},"T2":{"attack_boost":2}},"series":{"rathalos":["R1","R2"],"ceanataur":["R3","R4","R5"]}}
const skill=['','看破','弱点特效','匠','攻击','防御性能','会心击【属性】','锋利度回复','拔刀术【属性】','高速磨刀','体术','回避性能','回避距离','超会心','集中','纳刀术','耳塞','耐震']
const skillKey={critical_eye:1,weakness_exploit:2,attack_boost:4,guard:5,critical_element:6,draw_element:8}
let skillFocus=0,focusRight=false,showSources=false,bagLevel=0
function paneLabels(){
 if(saleAmount||editName||presetMenuOpen())return null
 if(view==='looks')return armorMenu===null?['部位',focusPart?'外观':'组合']:null
 if(view==='mode')return modeChoice===0?['系统','技能']:null
 if(mode)return null
 if(view==='bag')return bagRows().length?['装饰品','技能等级']:null
 const left={equip:socketEdit?(pickingGem()?'装饰品':'孔位'):'装备',status:'装备',pick:'候选',presets:'组合',record:'登记'}[view]
 return left?[left,'技能']:null
}
function switchPane(right){
 if(!paneLabels())return
 if(view==='looks'){
   if(right&&!browsingArmor())return armorAction('confirm')
   if(!right&&browsingArmor()){
     lastLookChoice=armorChoice
     armorChoice=null
     return render()
   }
   return
 }
 focusRight=right
 if(view==='bag'&&right&&!bagLevel)bagLevel=jewelDefs[bagGem].points
 render()
}
function selectedSkill(s){
 const a=['presets','mode'].includes(view)?s:totals()
 return currentSkill(a,s,focusIds(a,s))
}
function contributes(s,i,k){
 return s.parts[i].some(row=>row.id===k)||s.series.some(row=>row.id===k&&row.activeParts.includes(i))
}
function sourceClass(s,i){
 return focusRight&&showSources&&contributes(s,i,selectedSkill(s))?' sourcePart':''
}
const skillOrder=[8,4,2,1,3,5,9,10,11,12,13,14,15,16,17,6,7]
const setBonuses=[
 {id:6, name:'火龙',min:2,gear:rules.series.rathalos},
 {id:7, name:'铠裂',min:3,gear:rules.series.ceanataur}
]
const isSeries=k=>setBonuses.some(def=>def.id===k)
rules.caps.push(3,3,5,5,3,3,3,3,5,3)
rules.skillText={3:'延长武器的锋利度槽。',5:'减轻格挡时受到的冲击。',6:'会心时，属性伤害也会提高。',
 9:'缩短磨刀时间。',10:'减少回避等动作的耐力消耗。',11:'延长回避时的无敌时间。',
 12:'增加回避时的移动距离。',13:'提高会心攻击造成的伤害。',14:'加快蓄力与计量槽积蓄。',
 15:'加快收刀速度。',16:'减轻怪物咆哮的影响。',17:'减轻地面震动的影响。'}
rules.innate['01']=rules.innate['02']={draw_element:1}
const fireBlade={key:'fire',value:30}
const weaponElements={'01':fireBlade,'02':fireBlade}
function totals(m=mode,preview=false){return statsFor(sets[m],m,preview)}
function statsFor(v,m=0,preview=false){
 const raw=skill.map(()=>0), sources=skill.map(()=>[]),members=v.map(e=>e[1])
 const parts=v.map(()=>[])
 const add=(id,n,who,part=-1,hole=-1)=>{
   raw[id]+=n;sources[id].push([who,n])
   if(part>=0)parts[part].push({id,n,who,hole})
 }
 v.forEach((e,i)=>{
  if(!m)for(const [key,n] of Object.entries(rules.innate[e.id]||{}))add(skillKey[key],n,e[1],i)
  e[3].forEach((set,j)=>{
   const gem=preview&&i===item&&j===socket?choice:set
   if(gem){const d=jewelDefs[gem];add(d.skillId,d.points,d.name,i,j)}
  })
 })
 const series=m?[]:setBonuses.map(def=>{
   const activeParts=v.flatMap((gear,idx)=>def.gear.includes(gear.id)?[idx]:[])
   const count=activeParts.length, active=count>=def.min
   if(active)add(def.id,1,def.name+' '+def.min+' 件')
   return {...def,activeParts,contributors:activeParts.map(i=>members[i]),count,active}
 })
 const skills=raw.map((n,k)=>rules.caps[k]?Math.min(rules.caps[k],n):n)
 const resists=Object.fromEntries(elements.map(([key])=>[key,v.reduce((sum,row)=>sum+(row[5]?.[key]??0),0)]))
 return {parts,series,weapon:v[0][1],resists,health:150,stamina:150,attack:v[0][4]+rules.attack[skills[4]],def:v.slice(1).reduce((a,e)=>a+e[4],0),crit:rules.eye[skills[1]]+rules.atkAffinity[skills[4]],skills,raw,sources,element:weaponElements[v[0].id]}
}
function viewedStats(){
 if(view==='presets')return statsFor(compareRows(preset()))
 if(view==='record')return statsFor(sets[0])
 if(view==='pick')return statsFor(currentCandidate().map(id=>gearById[id]))
 if(view==='mode')return statsFor(sets[modeChoice],modeChoice)
 if(view==='forge'&&!mode)return benchPreview()
 return totals(mode,pickingGem())
}
function focusIds(now,then){
 return skillOrder.filter(k=>now.skills[k]||then.skills[k]||then.series.some(row=>row.id===k&&row.count>0))
}
function currentSkill(now,then,ids){
 if(skillFocus&&ids.includes(skillFocus))return skillFocus
 if(pickingGem())return gemSkill(choice||equip()[3][socket])||ids[0]
 if(view==='equip'||view==='commands'){
   const gem=gemSkill(equip()[3][socket])
   if(socketEdit&&gem&&ids.includes(gem))return gem
   const particular=ids.find(k=>then.sources[k].some(s=>s[0]===equip()[1]))
   if(particular)return particular
   const series=ids.find(k=>isSeries(k)&&contributes(then,item,k))
   if(series)return series
 }
 return ids.find(k=>then.skills[k]>now.skills[k])??ids.find(k=>now.skills[k]!==then.skills[k])??ids[0]
}
function stepSkill(delta){
 const b=viewedStats(),a=['presets','mode'].includes(view)?b:totals(),ids=focusIds(a,b)
 if(ids.length)skillFocus=ids[(ids.indexOf(currentSkill(a,b,ids))+delta+ids.length)%ids.length]
}
function effectLine(k,old,next){
 const lv=next||old
 if(k===8)return `拔刀后 5 秒内，<br>属性伤害提高 ${lv*10}%。`
 if(rules.skillText[k])return rules.skillText[k]
 if(k===1)return `会心率提高 ${rules.eye[lv]}%。`
 if(k===2)return `命中肉质 ≥${rules.zone} 的部位时，<br>会心率提高 ${rules.weak[lv]}%。`
 if(k===4)return lv===4?`攻击力提高 ${rules.attack[lv]} 点，<br>会心率提高 ${rules.atkAffinity[lv]}%。`:`攻击力提高 ${rules.attack[lv]} 点。`
 if(k===7)return `格挡成功后，下次近战命中<br>回复 ${rules.restore} 点锋利度。`
 return ''
}
function sourceLine(k,b){
 if(isSeries(k))return b.series.find(s=>s.id===k).contributors.join('、')
 const grouped=new Map()
 b.sources[k].forEach(([origin,n])=>grouped.set(origin,(grouped.get(origin)||0)+n))
 const overflow=b.raw[k]-b.skills[k]
 return [...grouped].map(([s,n])=>s+' +'+n).join('　')+(overflow>0?'　溢出 '+overflow:'')
}

// Equipment instances, the hunter's five visual slots and individual weapon finishes are independent.
const gearById = Object.fromEntries(sets[0].map((g,i)=>[i?'R'+i:'01',g]))
Object.assign(gearById,{
 '02':['武器','火龙大剑·改',[3,2,1],[0,2,0],198],
 S1:['头部','霜白发饰',[2,1],[0,0],48],
 S2:['身体','霜白胸甲',[3,1],[0,0],66],
 S3:['腕部','霜白腕甲',[2],[0],52],
 S4:['腰部','霜白腰甲',[2,1],[0,0],50],
 S5:['脚部','霜白护腿',[3],[0],54],
 T2:['护石','攻击护石Ⅱ',[],[],0]
})
for(const [id,gear] of Object.entries(gearById))gear.id=id
const ember=['01','R1','R2','R3','R4','R5','R6'], snow=['02','S1','S2','S3','S4','S5','R6']
let gearIds=ember.slice(), armorLook=[0,0,0,0,0], bladeLook={'01':0,'02':1}
let presetIndex=0, regName='', report=''
let focusPart=1, previewArmor=[], previewBlade=0, pickId='01', fromView='equip'
const partNames=[null,'头部','身体','腕部','腰部','脚部']
const armorNames=[
 ['显示本体','显示本体','显示本体','显示本体','显示本体','显示本体'],
 [null,'火龙发带','火龙胸甲','火龙腕甲','火龙腰甲','火龙护腿'],
 [null,'霜白发饰','霜白胸甲','霜白腕甲','霜白腰甲','霜白护腿']]
const bladeNames=['显示本体','霜晶大剑']
const ownBlade=id=>bladeLook[id]
const currentBlade=()=>ownBlade(gearIds[0])
const uniform=(v)=>Array(5).fill(v)
const armorPresets=[]
let preferredLook=null
const sameLook=(a,b)=>a.every((value,i)=>value===b[i])
function namedArmor(parts,part=0){
 if(part)return parts[part-1]?armorNames[parts[part-1]][part]:gearById[gearIds[part]][1]
 if(!parts.some(Boolean))return '显示本体'
 const focus=view==='looks'&&armorLibrary&&armorChoice>0&&armorMenu!==2?selectedLook():null
 return protectedName(focus?.name||armorPresets[armorStyleOf(parts,0)-1]?.name||'自选混搭')
}
const defaultArmor=ids=>ids.slice(1,6).map((id,i)=>id===ember[i+1]?1:2)
const presentArmor=(a,ids)=>defaultArmor(ids).map((v,i)=>a[i]||v)
const slotsOf=ids=>ids.map(id=>gearById[id][3].slice())
const breaker=['02',...ember.slice(1)]
const savedPresets=[['火龙混装',ember],['雪岭狩猎',snow],['弱点特效',breaker]].map(([name,ids])=>({name,ids:ids.slice(),slots:slotsOf(ids)}))
const preset=()=>savedPresets[presetIndex]
const serial=n=>String(n+1).padStart(2,'0')
const isPicker=()=>['presets','record','looks','weapon','pick','bag'].includes(view)
const compareRows=p=>p.ids.map((id,i)=>{
 const row=gearById[id].slice()
 row.id=id
 row[3]=p.slots[i].slice()
 return row
})
const protectedName=x=>x.replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;')
Object.assign(places,{looks:'道具箱　〉 防具幻化',weapon:'装备详情　〉 武器外观',presets:'道具箱　〉 装备组合',record:'装备组合　〉 登记当前配装',pick:'道具箱　〉 更换武器'})
function targetLook(p=view==='presets'?preset():null){
 const ids=p?p.ids:view==='pick'?currentCandidate():gearIds
 const armor=!p&&view==='looks'?fittedArmor():armorLook
 // Only the instance editor may override its own live finish for a preview.
 const blade=!p&&view==='weapon'?previewBlade:ownBlade(ids[0])
 return {armor,blade,ids}
}
function highlightPreset(n){
 presetIndex=(n+savedPresets.length)%savedPresets.length
}
function registerPreset(){
 registerParent=-1; presetAction=-1
 const entry={name:regName.trim()||'我的组合 '+serial(savedPresets.length),ids:gearIds.slice(),slots:slotsOf(gearIds)}
 savedPresets.push(entry)
 highlightPreset(savedPresets.length-1)
 report='已登记「'+entry.name+'」'
 return setView('presets')
}
function putOnPreset(){
 const p=preset(),stock=stockAfterPreset(p)
 if(stock.some(n=>n<0))return
 jewelStock=stock
 gearIds=p.ids.slice()
 gearIds.forEach((id,i)=>gearById[id][3]=p.slots[i].slice())
 sets[0]=gearIds.map(id=>gearById[id])
 item=0;socket=0;slotHistory.fill(0)
 report='已套用「'+p.name+'」'
 return setView('equip')
}
function applyVisual(){
 if(view==='weapon'&&previewBlade!==currentBlade()){
   const id=gearIds[0]
   bladeLook[id]=previewBlade
   report='#'+id+'　'+bladeNames[previewBlade]
 }
 if(view==='pick'&&pickId!==gearIds[item]){
   gearIds[item]=pickId;sets[0][item]=gearById[pickId];socket=0;slotHistory[item]=0
   report='已穿戴'+gearById[pickId][1]+(item?'':' #'+pickId)
 }
 return setView('equip')
}

// Left column edits a five-slot draft. The right column previews one choice
// without mutating that draft. Only the explicit apply command changes the hunter.
let lastLookChoice=null,armorChoice=null,armorMenu=null,armorConfirm=null,armorLibrary=false
const browsingArmor=()=>view==='looks'&&armorChoice!==null
const changedArmor=()=>!sameLook(previewArmor,armorLook)
const armorCommands=['选用组合','修改名称','用当前搭配覆盖','删除组合']
const selectedLook=()=>armorPresets[armorChoice-1]
function armorStyleOf(outfit,part=focusPart){
 if(part)return outfit[part-1]
 if(!outfit.some(Boolean))return 0
 if(preferredLook&&sameLook(preferredLook.parts,outfit)&&armorPresets.includes(preferredLook))return armorPresets.indexOf(preferredLook)+1
 const i=armorPresets.findIndex(p=>sameLook(p.parts,outfit))
 return i<0?-1:i+1
}
function armorOptions(){
 if(!armorLibrary)return armorNames.map((_,i)=>i)
 const list=armorPresets.map((_,i)=>i+1)
 if(previewArmor.some(Boolean))list.unshift(-1)
 return list
}
function fittedArmor(){
 if(!browsingArmor()||armorChoice===-1||armorMenu===2)return previewArmor
 if(armorLibrary)return selectedLook()?.parts||previewArmor
 return previewArmor.map((style,i)=>i===focusPart-1?armorChoice:style)
}
function armorActions(){
 return previewArmor.some(Boolean)&&!sameLook(selectedLook().parts,previewArmor)?[0,1,2,3]:[0,1,3]
}
function moveArmor(step){
 if(armorConfirm!==null)armorConfirm=1-armorConfirm
 else if(armorMenu!==null){
   const ids=armorActions()
   armorMenu=ids[(ids.indexOf(armorMenu)+step+ids.length)%ids.length]
 }
 else if(browsingArmor()){
   const options=armorOptions()
   if(options.length)armorChoice=options[(options.indexOf(armorChoice)+step+options.length)%options.length]
 }else {
   focusPart=(focusPart+step+6)%6
   armorLibrary=focusPart===0
   lastLookChoice=null
 }
 return render()
}
function armorAction(cmd){
 if(browsingArmor()&&!['confirm','back'].includes(cmd))return
 if(armorConfirm!==null){
   if(cmd==='confirm'&&armorConfirm===0){
     if(armorMenu===2){preferredLook=selectedLook();preferredLook.parts=previewArmor.slice()}
     else {armorPresets.splice(armorChoice-1,1);armorChoice=Math.min(armorChoice,armorPresets.length)||armorOptions()[0]||0}
     armorMenu=null
   }
   armorConfirm=null
 }else if(armorMenu!==null){
   if(cmd==='back')armorMenu=null
   else if(armorMenu===0){
     preferredLook=selectedLook()
     previewArmor=preferredLook.parts.slice()
     armorMenu=armorChoice=null
   }else if(armorMenu===1)return openNameEditor(selectedLook().name)
   else if(armorMenu===3||previewArmor.some(Boolean)&&!sameLook(selectedLook().parts,previewArmor))armorConfirm=0
 }else if(browsingArmor()){
   if(cmd==='confirm'&&armorLibrary&&armorChoice===0)return
   if(cmd==='confirm'&&armorLibrary&&armorChoice===-1){
     if(!previewArmor.some(Boolean))return
     let n=armorPresets.length
     while(armorPresets.some(p=>p.name==='我的幻化 '+serial(n)))n++
     return openNameEditor('我的幻化 '+serial(n))
   }
   if(cmd==='confirm'&&armorLibrary&&armorChoice>0)armorMenu=0
   else {
     if(cmd==='confirm'){previewArmor=fittedArmor().slice();preferredLook=null}
     armorChoice=null
   }
 }else if(cmd==='confirm'){
   const choices=armorOptions(),selected=armorStyleOf(previewArmor)
   armorChoice=choices.includes(lastLookChoice)?lastLookChoice:choices.includes(selected)?selected:choices[0]??0
   lastLookChoice=null
 }
 else if(cmd==='clear')previewArmor=uniform(0)
 else if(cmd==='apply'&&changedArmor()){
   armorLook=previewArmor.slice()
   report='已应用防具幻化'
 }else if(cmd==='back')return setView(fromView)
 else return
 return render()
}
function armorClick(d){
 if(d.cmd==='page')return navigate('ArrowRight')
 if(d.cmd)return action(d.cmd)
 if(d.focuspart!==undefined&&armorMenu===null){
   armorChoice=lastLookChoice=null
   focusPart=+d.focuspart
   armorLibrary=focusPart===0
   return action('confirm')
 }
 if(d.lookAction!==undefined){
   if(armorConfirm!==null)armorConfirm=+d.lookAction
   else armorMenu=+d.lookAction
   return armorAction('confirm')
 }
 if(d.armor!==undefined&&armorOptions().includes(+d.armor)){
   if(armorChoice===+d.armor)return action('confirm')
   armorChoice=+d.armor
   return render()
 }
}

let commandIndex=0,homeIndex=0,cancelTarget='equip',homeReturn=false
const slotHistory=Array(7).fill(0)
const gearLabel=()=>item===0?'更换武器':item===6?'更换护石':'更换防具'
const possibleItems=()=>Object.keys(gearById).filter(id=>gearById[id][0]===equip()[0]).sort()
const currentCandidate=()=>gearIds.map((id,n)=>n===item?pickId:id)
const homeRows=()=>mode?[['equip','更换装备'],['mode','切换装备系统']]:[['equip','更换装备'],['presets','装备组合'],['looks','防具幻化'],['bag','装饰品'],['mode','切换装备系统']]
const commands=()=>[['pick',gearLabel()],...(item===0?[['weapon','武器外观']]:[]),...(equip()[2].length?[['sockets','编辑装饰品']]:[])]
Object.assign(places,{home:'道具箱　〉 装备管理',commands:'道具箱　〉 更换装备',weapon:'更换装备　〉 武器外观'})
function selectPart(n){
 slotHistory[item]=socket
 if(item!==n)commandIndex=0
 item=n
 socket=Math.min(slotHistory[item],Math.max(0,equip()[2].length-1))
 skillFocus=0
}
function setSocket(n){
 const len=equip()[2].length
 if(!len)return
 socket=(n+len)%len;slotHistory[item]=socket;skillFocus=0
}
function openGearMenu(){
 if(mode)return equip()[2].length?openSockets('equip'):render()
 commandIndex=0
 return setView('commands')
}

// Picking a socket and trying a decoration only move the cursor within Equipment.
let socketEdit=null
const pickingGem=()=>socketEdit?.picking===true
function openSockets(parent='equip',picking=false){
 if(!equip()[2].length)return
 view='equip'
 socketEdit={parent,picking}
 setSocket(socket)
 if(picking)chooseStartingGem()
 render()
}
function socketAction(cmd){
 if(cmd==='back'&&!pickingGem())return setView(socketEdit.parent)
 if(cmd==='confirm'&&!pickingGem()){
   socketEdit.picking=true
   chooseStartingGem()
 }else if(cmd==='back'||cmd==='confirm'){
   if(cmd==='confirm'){
     if(!canFit(choice))return
     const gems=equip()[3],current=gems[socket]
     if(!mode&&current!==choice){
       if(current)jewelStock[current]++
       if(choice)jewelStock[choice]--
     }
     gems[socket]=choice
   }
   socketEdit.picking=false
   choice=equip()[3][socket]
 }else if(cmd==='clear'&&pickingGem()&&equip()[3][socket]){
   choice=0
 }else return
 skillFocus=0
 render()
}
function moveSocket(vertical,delta){
 if(!pickingGem()){
   if(!vertical)return
   setSocket(socket+delta)
 }else if(vertical){
   const options=nextChoices()
   if(!options.length)return
   choice=options[(options.indexOf(choice)+options.length+delta)%options.length]
   skillFocus=0
 }else return turnJewelPage(delta)
 render()
}
function chooseCommand(i){
 const option=commands()[i];if(!option)return
 commandIndex=i
 if(option[0]==='sockets')return openSockets('commands')
 return setView(option[0])
}
function goHome(){
 const rows=homeRows()
 homeIndex=Math.max(0,rows.findIndex(r=>r[0]===view))
 return setView('home')
}
function chooseHome(n){
 const r=homeRows()[n];if(!r)return
 homeIndex=n
 return setView(r[0])
}

// The bag only lists loose jewels. Presets reserve no copies.
let bagGem=1,saleAmount=0,bagParent='equip'
places.bag='装备管理　〉 装饰品'
const bagRows=()=>jewelIds.filter(n=>jewelStock[n]>0)
const formatZ=n=>n.toLocaleString('en-US')+' z'
function canFit(n){
 const current=equip()[3][socket]
 if(!n)return !!current
 return gemSize(n)>0&&gemSize(n)<=equip()[2][socket]&&(mode||current===n||jewelStock[n]>0)
}
function nextChoices(){
 return [...(mode?[1,2,3,4]:jewelIds),0].filter(canFit)
}

const jewelsPerPage=7
function jewelPage(ids,selected){
 const index=Math.max(0,ids.indexOf(selected)),number=Math.floor(index/jewelsPerPage)
 const start=number*jewelsPerPage
 return {number,count:Math.ceil(ids.length/jewelsPerPage),offset:index-start,rows:ids.slice(start,start+jewelsPerPage)}
}
function pagedJewels(){
 return !statsOpen&&!saleAmount&&(pickingGem()?nextChoices().length>jewelsPerPage:view==='bag'&&bagRows().length>jewelsPerPage)
}
function turnJewelPage(step){
 if(!pagedJewels())return
 const picking=pickingGem(),ids=picking?nextChoices():bagRows(),page=jewelPage(ids,picking?choice:bagGem)
 const target=(page.number+step+page.count)%page.count
 const selected=ids[Math.min(ids.length-1,target*jewelsPerPage+page.offset)]
 if(picking){choice=selected;skillFocus=0}
 else chooseBag(selected)
 render()
}
function jewelPager(page){
 if(page.count<=1)return ''
 const button=(step,key,name)=>`<button data-gem-page="${step}" aria-label="${name}" ${saleAmount?'disabled':''}>${key}</button>`
 return `<div class="jewelPager">${button(-1,'◀','上一页')}<span>${page.number+1} / ${page.count}</span>${button(1,'▶','下一页')}</div>`
}
function chooseStartingGem(){
 const set=equip()[3][socket],options=nextChoices()
 choice=options.includes(set)?set:options[0]||0
}

function stockAfterPreset(p){
 const stock=jewelStock.slice()
 // The preset only releases decorations from its own target instances.
 for(const id of p.ids)for(const n of gearById[id][3])if(n)stock[n]++
 for(const row of p.slots)for(const n of row)if(n)stock[n]--
 return stock
}
function presetShortage(p){
 return stockAfterPreset(p).map((n,k)=>n<0?jewels[k]+' ×'+(-n):'').filter(Boolean).join('、')
}
function restoreBagFocus(){
 const ids=bagRows()
 bagGem=ids.find(n=>n>=bagGem)??ids.at(-1)??0
}
function chooseBag(n){
 if(!saleAmount&&jewelStock[n]>0)bagGem=n
}
function moveSale(delta){
 if(saleAmount) saleAmount=Math.min(jewelStock[bagGem],Math.max(1,saleAmount+delta))
 else{
   const ids=bagRows()
   if(ids.length)bagGem=ids[(ids.indexOf(bagGem)+ids.length+delta)%ids.length]
 }
}
function bagHandle(cmd){
 if(cmd==='back'){
   if(!saleAmount)return setView(bagParent)
   saleAmount=0
 }else if(cmd==='confirm'){
   const num=jewelStock[bagGem]
   if(!num||mode)return
   if(!saleAmount)saleAmount=1
   else {
     if(saleAmount>num)return
     const total=saleAmount*sellPrice[bagGem]
     report='已出售 '+jewels[bagGem]+' ×'+saleAmount+'　+'+formatZ(total)
     jewelStock[bagGem]-=saleAmount
     money+=total
     saleAmount=0
     restoreBagFocus()
   }
 }else if(cmd==='most'&&saleAmount)saleAmount=saleAmount===jewelStock[bagGem]?1:jewelStock[bagGem]
 else if(cmd==='less'&&saleAmount)moveSale(-1)
 else if(cmd==='more'&&saleAmount)moveSale(1)
 render()
}

// One ordered table drives both the header and the two shoulders.
const tabPages=[
 ['equip','更换装备'],['presets','装备组合',true],['looks','防具幻化',true],
 ['bag','装饰品',true],['forge','铁匠工房'],['mode','切换系统']
]
const activeTabs=()=>tabPages.filter(([,label,newtypeOnly])=>!mode||!newtypeOnly)
const tabId=()=>({commands:'equip',pick:'equip',record:'presets'}[view]||view)
const canTurnPage=()=>!statsOpen&&!editName&&!saleAmount&&!presetMenuOpen()&&view!=='commands'&&armorMenu===null&&activeTabs().some(([id])=>id===tabId())
function tabBar(){
 const list=activeTabs(),selected=tabId()
 if(!list.some(([id])=>id===selected))return ''
 const enabled=canTurnPage()
 const lock=enabled?'':'disabled'
 const side=(step,letter,text)=>`<button class="shoulder ${letter}" data-step="${step}" aria-label="${letter} ${text}" ${lock}>${letter}</button>`
 return `<nav class="gameTabs ${enabled?'':'locked'}" aria-label="装备标签">${side(-1,'L','上一页')}<div class="tabList">${list.map(([id,label])=>`<button class="tab${selected===id?' chosen':''}" data-view="${id}" aria-pressed="${selected===id}" ${lock}>${label}</button>`).join('')}</div>${side(1,'R','下一页')}</nav>`
}
function changeTab(target){
 if(!canTurnPage()||target===tabId()||!activeTabs().some(([id])=>id===target))return
 report=''
 item=0
 socket=mode?0:1
 slotHistory.fill(0)
 registerParent=-1
 setView(target)
}
function turnPage(step){
 if(!canTurnPage())return
 const list=activeTabs()
 const pos=list.findIndex(([id])=>id===tabId())
 changeTab(list[(pos+step+list.length)%list.length][0])
}
function sceneHead(){
 const bar=tabBar()
 const title=view==='forge'&&mode?'铁匠工房　〉 原版武器':view==='pick'?'道具箱　〉 '+gearLabel():places[view]
 const tag=`<span class="tag ${mode?'classic':''}">${modelabel(mode)}</span>`
 const cash=['looks','weapon'].includes(view)?'':`<span class="cash"><span class="coin">z</span>${money.toLocaleString('en-US')} z</span>`
 return bar?`<header class="pageHead">${tag}${bar}${cash}</header>`:`<header><span>${title}</span>${tag}${cash}</header>`
}

const presetRows=7
let presetAction=-1,registerParent=-1
const presetOptions=['套用组合','登记当前配装']
const presetMenuOpen=()=>view==='presets'&&presetAction>=0
const presetPageStart=()=>Math.floor(presetIndex/presetRows)*presetRows
function movePresetPage(direction){
 const count=Math.ceil(savedPresets.length/presetRows)
 if(count<2)return
 const next=(Math.floor(presetIndex/presetRows)+direction+count)%count
 highlightPreset(Math.min(next*presetRows+presetIndex%presetRows,savedPresets.length-1))
}
function startRegistration(){
 registerParent=presetAction
 presetAction=-1
 return setView('record')
}
function activatePresetOption(n){
 if(n===0){
   if(presetShortage(preset()))return
   presetAction=-1
   return putOnPreset()
 }
 if(n===1){presetAction=1;return startRegistration()}
}
function presetInput(cmd){
 if(cmd==='back'){presetAction=-1;return render()}
 if(cmd==='confirm')return activatePresetOption(presetAction)
 if(cmd==='up'||cmd==='down'){
   if(!presetShortage(preset()))presetAction=1-presetAction
   return render()
 }
}
function enterPresetOptions(){
 presetAction=presetShortage(preset())?1:0
 return render()
}

let editName=false, nameDraft=''
function openNameEditor(initial=''){
 editName=true
 nameDraft=initial||regName||'我的组合 '+serial(savedPresets.length)
 render()
 const field=stage.querySelector('#presetName')
 field.focus({preventScroll:true})
 field.select()
}
function editComboName(command){
 if(command==='finish'){
   const value=nameDraft.trim()
   if(!value){stage.querySelector('#presetName').focus();return}
   if(view==='looks'){
     if(armorMenu===1)selectedLook().name=value
     else {
       armorPresets.push({name:value,parts:previewArmor.slice()})
       armorChoice=armorPresets.length
       preferredLook=selectedLook()
     }
     armorMenu=null
   }else regName=value
 }else if(command!=='back')return
 nameDraft='';editName=false;return render()
}
// The demo data below belongs to the design sample only. The resistance
// contribution is keyed by element so the UI order is independent of engine packing.
const elements=[['fire','火'],['water','水'],['thunder','雷'],['ice','冰'],['dragon','龙']]
const trialResists={
 R1:{fire:3,water:0,thunder:-2,ice:1,dragon:-3},
 R2:{fire:3,water:0,thunder:-2,ice:1,dragon:-3},
 R3:{fire:-1,water:2,thunder:-2,ice:-1,dragon:1},
 R4:{fire:-1,water:2,thunder:-2,ice:0,dragon:1},
 R5:{fire:-1,water:2,thunder:-2,ice:-1,dragon:1},
 S1:{fire:-3,water:1,thunder:0,ice:3,dragon:0},
 S2:{fire:-3,water:1,thunder:0,ice:3,dragon:1},
 S3:{fire:-2,water:1,thunder:1,ice:2,dragon:0},
 S4:{fire:-2,water:1,thunder:1,ice:2,dragon:0},
 S5:{fire:-2,water:1,thunder:1,ice:2,dragon:1}
}
for(const [id,stats] of Object.entries(trialResists))gearById[id][5]=stats
let statsOpen=false
const canShowStats=()=>!presetMenuOpen()&&!editName&&!saleAmount&&
 (view==='mode'||(!mode&&['equip','pick','presets','record','status','forge'].includes(view)))
function benchPreview(){
 const mods=upgrades.map((on,i)=>on||forgeChoice===i)
 const gun=['武器','火龙轻弩',[],[],mods[1]?294:280]
 return {...statsFor([gun,...sets[0].slice(1)]),mods}
}
function abilityTitle(){
 if(view==='presets')return serial(presetIndex)+'　'+protectedName(preset().name)
 if(view==='record')return '登记当前配装'
 if(view==='pick')return '试装　'+gearById[pickId][1]+(item?'':' #'+pickId)
 if(pickingGem()&&canFit(choice))return choice?'试装　'+jewels[choice]:'取下装饰品'
 if(view==='forge')return '客制预览　'+['弹仓','枪口','瞄准镜','速射'][forgeChoice]
 if(view==='mode')return modelabel(modeChoice)
 return '当前配装'
}
function abilitySource(){
 const stats=viewedStats()
 const id=view==='presets'?preset().ids[0]:view==='pick'?currentCandidate()[0]:gearIds[0]
 const number=view==='forge'?'08':view==='mode'&&modeChoice?'':id
 return {...stats,number}
}


// Five CSS viewports on the matching concept art. All share its 1672 by 941 camera.
const cuts=[
 ['679,225 779,226 759,321 694,322'],
 ['611,385 665,321 726,316 774,345 824,347 851,310 924,326 979,453 939,486 892,495 878,501 855,503 824,542 808,545 814,529 705,472 661,496 642,473 632,456 623,443 647,405 657,389 620,397'],
 ['624,514 649,493 678,477 701,476 771,509 799,524 813,532 805,551 828,567 837,586 858,573 869,538 906,489 940,484 960,516 958,549 944,552 906,573 892,601 867,635 843,638 830,625 802,634 785,597 747,578 704,548 666,553 632,565',
 '900,550 940,493 964,561 930,555'],
 ['552,706 609,578 631,559 665,541 701,537 717,549 675,568 653,614 630,661 637,711 578,771',
 '746,565 770,563 791,578 806,629 848,626 878,711 872,759 835,759 782,721 744,682 750,628 758,605'],
 ['609,812 648,679 650,612 675,570 709,550 736,561 757,602 754,659 743,678 719,698 725,803 740,886 637,899',
 '855,643 868,607 900,571 960,564 990,588 962,768 1018,901 876,894 878,729']
]
const bladeWindow='438,780 484,613 510,348 560,338 578,210 641,205 637,368 618,395 626,442 585,581 555,678 524,737 483,792'
function cutPanel(border,texture){
 const points=border.split(' ').map(pt=>{const [x,y]=pt.split(',');return (x/16.72).toFixed(3)+'% '+(y/9.41).toFixed(3)+'%'}).join(',')
 return `<div class="paper ${texture}" style="clip-path:polygon(${points})"></div>`
}
function hunterArt(m){
 if(m||view==='forge')return ''
 const {armor,blade,ids}=targetLook(), a=presentArmor(armor,ids)
 const plate=a.every(n=>n===2)?'<div class="paper snow"></div>':cuts.map((paths,i)=>a[i]===2?paths.map(d=>cutPanel(d,'snow')).join(''):'').join('')
 return `<div class="art" aria-hidden="true">${plate}${blade?cutPanel(bladeWindow,'blade'):''}</div>`
}
function miniArt(v,part=0,weapon=false){
 const xy=weapon?'31.7% 45%':['46.2% 48%','43.4% 27.4%','47% 45%','44% 58%','39.5% 68%','55.5% 83%'][part]
 return `<i class="portrait ${weapon?'sword':part?'part':'whole'}" style="--pic:url('images/${weapon&&v?'blade':!weapon&&v===2?'snow':'camp'}.png');--spot:${xy}"></i>`
}
function notice(){
 if(!report)return ''
 return `<div class="feedback" role="status">${protectedName(report)}</div>`
}

function bonus(n){const d=jewelDefs[n];return skill[d.skillId]+' +'+d.points}
function displayJewel(i,s){
 return pickingGem()&&item===i&&s===socket?choice:inventory()[i][3][s]
}
function slotButton(i,j,side=false){
 const g=inventory()[i],cap=g[2][j],gem=side?g[3][j]:displayJewel(i,j)
 if(!cap)return '<span class="socket absent" aria-hidden="true">━</span>'
 const selected=i===item&&j===socket&&!!socketEdit
 const label=(side?g[1]:'详情')+' 第'+(j+1)+'孔，'+cap+'级，'+(gem?jewels[gem]+'，'+gemSize(gem)+'级珠':'空槽')
 if(!side||view==='status')return `<span class="socket ${selected?'marked':''}" role="img" aria-label="${label}">${icon(cap,gem,i)}</span>`
 return `<button class="socket ${selected?(pickingGem()&&canFit(choice)?'marked':'pick'):''}" data-sock="${i},${j}" aria-pressed="${selected}" aria-expanded="${selected&&pickingGem()}" ${selected&&pickingGem()?'aria-controls="jewelPicker"':''} aria-label="${label}">${icon(cap,gem,i)}</button>`
}
function loadout(){
 const stats=viewedStats()
 return `<aside class="panel loadout" aria-label="装备与镶嵌">${inventory().map(([name,title],i)=>`<div class="gear${item===i&&!(view==='status'&&(focusRight||mode))?' active':''}${sourceClass(stats,i)}"><button class="gitem" data-item="${i}" aria-label="${name} ${title}${i===0&&!mode?' #'+gearIds[0]:''}">${gearIcon(i)}<span class="gname">${title}${!i&&!mode?` <span class="serial">#${gearIds[0]}</span>`:''}</span></button><div class="vslots">${[0,1,2].map(j=>slotButton(i,j,true)).join('')}</div></div>`).join('')}</aside>`
}
function detail(index=item,snapshot=viewedStats()){
 const gear=inventory()[index]
 const [,title,slots,gems,stat]=gear
 const level=mode||(index>0&&index<6)?'<span>Lv.1</span>':''
 const rows=index===0?ask('攻击力',stat)+ask('会心率','0%')+elementRow(weaponElements[gear.id])+ask('锋利度','<span class="sharp"></span>'):index<6?ask('防御力',stat)+(mode?ask('系列','猎人'):''):mode?ask('装备技能','防御'):''
 const selectedGem=socketEdit&&!pickingGem()&&gems[socket]?'<span class="socketName">'+jewels[gems[socket]]+'</span>':''
 const cells=slots.length?sec('镶嵌槽'+selectedGem)+`<div class="bigslots">${[0,1,2].map(i=>slotButton(index,i)).join('')}</div>`:''
 return `<aside class="panel detail itemDetail"><h2>装备详情${level}</h2><h3>${title}${!mode&&!index?` <span class="serial">#${gearIds[0]}</span>`:''}</h3>${rows?'<div class="stats">'+rows+'</div>':''}${cells}${pieceEffects(inventory()[index],index,snapshot)}</aside>`
}

function jewelPicker(){
 const gear=equip(),set=gear[3][socket],page=jewelPage(nextChoices(),choice)
 const rows=page.rows.map(n=>`<button class="jrow ${n===choice?'active':''}" data-gem="${n}" tabindex="${n===choice?0:-1}" aria-pressed="${n===choice}" ${n===set?'aria-current="true"':''} aria-label="${jewels[n]}${n?'，'+gemSize(n)+'级珠，'+bonus(n):''}">
   <span>${n?gemGlyph(n):'—'}</span><b>${jewels[n]}</b>${n?`<span class="effect">${bonus(n)}</span>`:''}</button>`).join('')
 return `<div class="jewelAnchor${item>=5?' bottomAnchor':''}" style="--part:${item}"><section class="panel jewelPicker" id="jewelPicker" role="group" aria-label="${gear[1]} 第${socket+1}孔 装饰品">${rows||'<div class="noJewels" role="status">暂无可用珠子</div>'}${jewelPager(page)}</section></div>`
}
function pieceEffects(gear,index,snapshot){
 if(mode)return ''
 const grouped=new Map()
 for(const {id,n,who,hole} of snapshot.parts[index]){
   if(!grouped.has(id))grouped.set(id,{points:0,sources:new Map(),focus:false})
   const group=grouped.get(id)
   group.points+=n
   const label=hole<0?'本体':who
   group.sources.set(label,(group.sources.get(label)??0)+1)
   if(hole>=0&&hole===socket&&!!socketEdit)group.focus=true
 }
 const skillRows=[...grouped].map(([id,g])=>{
   const origins=[...g.sources].map(([name,num])=>name+(num>1?' ×'+num:'')).join(' · ')
   return `<div class="pieceLine ${g.focus?'matching':''}"><span>${skill[id]} <b>+${g.points}</b></span><span class="pieceOrigin">${origins}</span></div>`
 }).join('')
 let result=skillRows?sec('装备技能')+skillRows:''
 for(const series of snapshot.series){
   if(!series.activeParts.includes(index))continue
   const {name,id,count,min,active}=series
   const counter=name+' '+count+'/'+min
   result+=sec('系列效果<span class="threshold '+(active?'plus':'')+'">'+counter+'</span>')+
     '<div class="setFeature '+(active?'met':'dimSet')+'"><b>'+skill[id]+'</b><p>'+effectLine(id,0,1).replace('<br>','')+'</p></div>'
 }
 return result?`<section class="pieceEffects ${grouped.size>=3?'many':''}" aria-label="单件技能与效果">${result}</section>`:''
}
function classicSummary(){
 const r=totals(),s=pickingGem()?totals(mode,true):r
 const compare=(v,z,tail='')=>v===z?v+tail:`${v}${tail} <span class="${z>v?'plus':'gold'}">→ ${z}${tail}</span>`
 return `<aside class="panel status"><h2>人物状态</h2><div class="stats">${ask('体力','150','plus')}${ask('耐力','150','gold')}</div><h3>攻击状态</h3>${ask('攻击力',compare(r.attack,s.attack))}${ask('会心率',compare(r.crit,s.crit,'%'))}${elementRow(s.element)}<h3>防御状态</h3>${ask('防御力',s.def)}<h3>技能</h3>${[4,2,1,3].filter(k=>r.skills[k]||s.skills[k]).map(k=>ask(skill[k],compare('Lv.'+r.skills[k],'Lv.'+s.skills[k]))).join('')}</aside>`
}

function skillPanel(){
 const b=viewedStats(),a=['presets','mode'].includes(view)?b:totals(),all=focusIds(a,b)
 if((view==='mode'?modeChoice:mode)||!all.length)return ''
 const selected=currentSkill(a,b,all),bonuses=all.filter(isSeries),normal=all.filter(k=>!isSeries(k))
 const capacity=8-bonuses.length
 const start=Math.floor(Math.max(0,normal.indexOf(selected))/capacity)*capacity
 const ids=normal.slice(start,start+capacity).concat(bonuses)
 const pages=normal.length>capacity?'<span class="skillPage">'+(start/capacity+1)+' / '+Math.ceil(normal.length/capacity)+'</span>':''
 const expanded=focusRight&&showSources
 const level=(k,n)=>{
   const s=b.series.find(s=>s.id===k)
   return s?s.name+' '+s.count+'/'+s.min:'Lv.'+n
 }
 const row=k=>{
   const x=a.skills[k],y=b.skills[k],direction=y>x?'up':y<x?'down':'same'
   let value=level(k,y)
   if(!y)value=isSeries(k)?value+(x?' 失效':''):'失效'
   else if(!x)value=isSeries(k)?value:'新增 '+value
   else if(x!==y)value='Lv.'+x+' → '+y
   const src=sourceLine(k,y||isSeries(k)&&b.series.some(s=>s.id===k&&s.count)?b:a)
   const linked=!focusRight&&['equip','status','pick'].includes(view)&&contributes(b,item,k)
   const active=focusRight&&selected===k
   return `<button class="skillRow ${active?'active':linked?'sourcePart':''} ${direction} ${!y?'inactive':''}" data-skill="${k}" aria-pressed="${active}" aria-expanded="${active&&expanded}">
    <span class="skillName"><b>${skill[k]}</b><span>${value}</span></span>
    <span class="skillDescription">${effectLine(k,x,y)}</span>
    ${active&&expanded?`<span class="sourceDetail">${src.split('　').map(t=>`<span>${t}</span>`).join('')}</span>`:''}
   </button>`
 }
 return `<aside class="panel skillPanel ${ids.length>=8?'dense fullSkills':ids.length>=7?'dense':''} ${ids.length<5?'shortList':''} ${expanded?'expanded':''}"><div class="skillHead"><h2>发动技能</h2>${pages}</div>
 ${ids.filter(k=>!isSeries(k)).map(row).join('')}
 ${ids.some(isSeries)?sec('系列效果')+ids.filter(isSeries).map(row).join(''):''}</aside>`
}
function summary(){
 if(!mode&&['equip','commands','status'].includes(view))return skillPanel()
 return classicSummary()
}
function heroStats(){
 const r=totals()
 return `<aside class="panel detail characterStats"><h2>能力与外观</h2><div class="stats">${ask('体力',r.health,'plus')}${ask('耐力',r.stamina,'gold')}${ask('攻击力',r.attack)}${ask('会心率',r.crit+'%')}${ask('防御力',r.def)}${elementRow(r.element)}</div>
 ${sec('当前显示')}${ask('武器外观',bladeNames[currentBlade()])}${ask('防具幻化',namedArmor(armorLook))}</aside>`
}
function statusView(){
 return loadout()+(mode?'':focusRight?heroStats():detail())+summary()
}
function forge(){
 if(mode) return `<aside class="panel" style="left:1.9%;width:27%;height:auto;bottom:auto;padding:1em"><h2>原版铁匠工房</h2><h3>铁刀</h3>${ask('攻击力',120)}${sec('装饰孔')}<div style="width:2em">${slot(1,0)}</div></aside>${summary()}`
 const entries=['弹仓','枪口','瞄准镜','速射'], k=forgeChoice, installed=upgrades[k]
 const costs=[100,110,110,110], cost=costs[k]
 const caption=['通常弹 2 扩容','安装长枪管','安装瞄准镜','通常弹 2 四连发'][k]
 const vals=[['通常弹 2','6','8'],['攻击力','280','294'],['瞄准镜','无','已安装'],['速射','3 发','4 发']][k]
 return `<div class="gunhead"><small>轻弩　·　#08</small><h3>火龙轻弩</h3></div>
 <section class="rail">${entries.map((title,i)=>`<button class="gunopt ${k===i?'pick':''}" data-part="${i}"><svg viewBox="0 0 32 32"><path d="${['M5 9L16 4L27 9V24L16 28L5 24ZM5 10L16 15L27 10M16 15V28M10 20V13M22 20V13','M3 11H8V21H3ZM8 12H22V20H8ZM22 10H26L30 13V19L26 22H22ZM12 12V20M16 12V20','M3 12H7V20H3ZM7 13H19L23 9H28V23H23L19 19H7ZM12 19V23H9V26H20V23H17V19','M3 12L7 6L11 12V26H3ZM12 12L16 6L20 12V26H12ZM21 12L25 6L29 12V26H21ZM3 22H29'][i]}" stroke="currentColor" stroke-width="1.65" stroke-linejoin="round" fill="#654b23"/></svg><b>${title}</b><small>${upgrades[i]?'已客制':i===0?'6 发':i===3?'3 连发':'标准'}</small></button>`).join('')}</section>
 <aside class="panel rightbench"><h2>客制预览</h2><h3 class="sel">${caption}</h3>${ask('状态',installed?'已生效':'未提交',installed?'plus':'gold')}${sec('性能变化')}${ask(vals[0],installed?vals[2]:vals[1]+' → '+vals[2],'plus')}
 ${k===0?`<div class="cartridges">${Array.from({length:8},(_,i)=>`<i class="${i>5&&!installed?'newbullet':''}"></i>`).join('')}</div>${ask('贯通弹 2','4 → 4')}`:ask('通常弹 2',upgrades[0]?'8 发':'6 发')}
 ${sec('所需素材')}${k===0?ask('铁矿石',ore+' / 2','plus'):ask('素材','无需素材')}${ask('费用',cost+' z')}${ask('剩余金钱',(money-(installed?0:cost)).toLocaleString('en-US')+' z','gold')}</aside>`
}
function modes(){
 return `<aside class="panel" style="left:1.9%;width:27.1%;bottom:auto;padding:1.2em"><h2>切换装备系统</h2>${[1,0].map(m=>`<button class="opt ${modeChoice===m?'active':''}" data-m="${m}"><b>${modelabel(m)}</b><small class="plus">${mode===m?'使用中':'预览'}</small></button>`).join('')}<p class="desc">穿戴、组合与幻化独立保存。<br>金钱和素材共用。</p></aside>
 <aside class="panel" style="right:${modeChoice?'2%':'26.5%'};width:23.15%;bottom:auto;padding:1.1em"><h2>切换预览</h2><h3>${sets[modeChoice][0][1]}</h3>${ask('攻击力',totals(modeChoice).attack)}${ask('防御力',totals(modeChoice).def)}${ask('会心率',totals(modeChoice).crit+'%')}</aside>${skillPanel()}`
}

function combatPreview(header='穿戴后'){
 const a=totals(),b=viewedStats()
 function change(k,unit=''){const l=a[k]+unit,r=b[k]+unit;return l===r?r:`<span class="sub">${l}</span>　<span class="${b[k]>a[k]?'plus':'gold'}">→ ${r}</span>`}
 return `${sec(header)}${ask('攻击力',change('attack'))}${ask('防御力',change('def'))}${ask('会心率',change('crit','%'))}`
}
function previewSource(id=gearIds[0],v=currentBlade()){
 return `${ask('武器本体',gearById[id][1]+' #'+id)}${ask('武器外观',bladeNames[v])}`
}
function equipmentOverview(ids,rows){
   const stats=statsFor(rows)
   return `<div class="combination">${rows.map((e,i)=>`<div class="cgear${sourceClass(stats,i)}"><small>${e[0]}</small><span>${e[1]}${i?'':' <em>#'+ids[0]+'</em>'}</span><span class="compactslots">${e[2].map((cap,j)=>icon(cap,e[3][j],i)).join('')}</span></div>`).join('')}</div>`
 }
function presetPreview(ids,rows,heading,missing=''){
 const r=statsFor(rows)
 return `<aside class="panel wing rightWing presetInfo${missing?' missing':''}"><h2>${heading}</h2>${equipmentOverview(ids,rows)}
 ${sec('能力值')}${ask('攻击力',r.attack)}${ask('会心率',r.crit+'%')}${ask('防御力',r.def)}${elementRow(r.element)}
 ${missing?`<div class="shortage">缺少 ${missing}</div>`:''}</aside>`
}
function presetCommands(missing){
 const row=presetIndex-presetPageStart()
 return `<div class="shade" data-close="1"></div><section class="panel actionMenu presetMenu" role="dialog" aria-modal="true" aria-label="${protectedName(preset().name)} 操作" style="--at-row:${row}">${
  presetOptions.map((label,i)=>`<button class="opt ${i===presetAction?'active':''}" ${missing&&i===0?'disabled':''} data-preset-action="${i}" aria-pressed="${i===presetAction}">${label}</button>`).join('')
 }</section>`
}
function presetsView(){
 const p=preset(),rows=compareRows(p),missing=presetShortage(p),start=presetPageStart(),popup=presetMenuOpen()
 const entries=savedPresets.slice(start,start+presetRows).map((entry,j)=>{
   const n=j+start
   return `<button class="opt presetChoice ${n===presetIndex?'active':''}" data-preset="${n}" aria-pressed="${n===presetIndex}"><span class="nume">${serial(n)}</span>${gearIcon(0)}<span class="presetLabel">${protectedName(entry.name)}</span></button>`
 }).join('')
 return `<div class="presetScene ${popup?'menuUnderlay':''}" ${popup?'inert':''}>
 <aside class="panel wing leftWing compact presetList"><div class="leafhead"><h2>装备组合</h2><small>${serial(presetIndex)} / ${serial(savedPresets.length-1)}</small></div>
 <div class="presets">${entries}</div></aside>
 ${presetPreview(p.ids,rows,'装备与镶嵌',missing)}${skillPanel()}</div>${popup?presetCommands(missing):''}`
}
function nameEditor(){
 return `<div class="shade nameShade" data-close="1"></div><section class="panel nameDialog" role="dialog" aria-modal="true" aria-label="更改组合名称"><h2>组合名称</h2>
 <input type="text" id="presetName" maxlength="12" autocomplete="off" aria-label="组合名称" placeholder="我的组合 ${serial(savedPresets.length)}" value="${protectedName(nameDraft)}">
 </section>`
}
function registrationView(){
 return `<div ${editName?'inert':''}><aside class="panel wing leftWing compact"><h2>登记当前配装</h2><div class="recordSummary"><span>组合名称</span><b>${protectedName(regName||'我的组合 '+serial(savedPresets.length))}</b></div></aside>
 ${presetPreview(gearIds,sets[0],'当前装备与镶嵌')}${skillPanel()}</div>${editName?nameEditor():''}`
}
function registrationHints(){
 return editName?key('A','完成','finish')+key('B','取消','back')
   :key('A','确认登记','confirm')+abilityKey()+key('Y','改名','rename')+key('B','取消','back')
}
function presetHints(){
 if(presetMenuOpen())return key('A','选择','confirm')+key('B','返回','back')
 const step=savedPresets.length>presetRows?'<span class="pageHint">◀ ▶　翻页</span>':''
 return key('A','操作','confirm')+abilityKey()+key('Y','登记当前配装','record')+key('B','返回','back')+step
}

function lookOption(kind,n,label,active,applied,selected=active){
 const weapon=kind==='blade',withImage=weapon||n>0
 const pic=withImage?miniArt(n,weapon?0:focusPart,weapon):`<span class="plainLook" aria-hidden="true">${n<0?'✧':'◇'}</span>`
 const mark=applied?'<span class="wearing">当前</span>':!weapon&&selected?'<span class="stagedMark" aria-label="已选">✓</span>':''
 return `<button class="opt lookOption${withImage?' pictureLook':''}${active?' active':''}" data-${kind}="${n}" aria-pressed="${selected}" ${applied?'aria-current="true"':''} tabindex="${active?0:-1}">
   ${pic}<span>${label}</span>${mark}
 </button>`
}
function armorHints(){
 if(editName)return registrationHints()
 if(armorMenu!==null)return key('A',armorConfirm===null?'选择':'确认','confirm')+key('B','取消','back')
 if(browsingArmor()){
   const label=!armorLibrary?'选定':armorChoice>0?'操作':'命名保存'
   return (armorOptions().length?key('A',label,'confirm'):'')+
     (armorOptions().length>7?key('←→','翻页','page'):'')+key('B','取消','back')
 }
 return key('A',armorLibrary?'查看组合':'选择外观','confirm')+
   (previewArmor.some(Boolean)?key('X','全部还原','clear'):'')+
   (changedArmor()?key('Y','应用幻化','apply'):'')+key('B','返回','back')
}
function looksView(){
 const browsing=browsingArmor(),staged=armorStyleOf(previewArmor,armorLibrary?0:focusPart)
 const shown=fittedArmor(),name=namedArmor(shown)
 const heading=armorStyleOf(shown,0)>0?name:'当前搭配'
 const preview=sameLook(armorLook,shown)?'':'<span class="lookTrial">试穿</span>'
 const parts=partNames.slice(1).map((part,k)=>{
   const i=k+1,chosen=!armorLibrary&&i===focusPart
   const focus=chosen?(browsing?' contextPart':' active'):''
   return `<button class="opt partLine${focus}" data-focuspart="${i}" aria-expanded="${browsing&&chosen}" aria-controls="armorOptions">
     ${gearIcon(i)}<span class="partTag">${part}</span>
     <span class="partValue${shown[k]?' pendingLook':''}">${namedArmor(shown,i)}</span>
   </button>`
 }).join('')
 const library=`<button class="opt partLine${armorLibrary?browsing?' contextPart':' active':''}" data-focuspart="0"><span class="gold lookIndex">◆</span>幻化组合<span class="gold">${armorPresets.length}</span></button>`
 let title=armorLibrary?'幻化组合':partNames[focusPart]+'外观',options=''
 if(armorMenu!==null){
   const confirm=armorConfirm!==null, selected=confirm?armorConfirm:armorMenu
   title='组合操作'
   if(confirm){
     const saved=protectedName(selectedLook().name)
     title=armorMenu===2?'用当前搭配覆盖「'+saved+'」？':'删除「'+saved+'」？'
   }
   options=(confirm?[0,1]:armorActions()).map(i=>{
     const label=confirm?['确认','取消'][i]:armorCommands[i]
     return `<button class="opt lookOption${i===selected?' active':''}" data-look-action="${i}">${label}</button>`
   }).join('')
 }else{
   const list=armorOptions(),page=Math.max(0,Math.floor(list.indexOf(browsing?armorChoice:staged)/7))
   if(list.length>7)title+='　'+(page+1)+' / '+Math.ceil(list.length/7)
   options=list.slice(page*7,page*7+7).map(n=>{
     const label=armorLibrary?(n<0?'保存当前搭配':protectedName(armorPresets[n-1].name)):armorNames[n][focusPart]
     const mark=n>=0&&n===staged?'<span class="stagedMark" aria-label="已选">✓</span>':''
     const icon=armorLibrary?`<span class="gold lookIndex">${n<0?'+':serial(n-1)}</span>`:n?gearIcon(focusPart):'<span class="gold lookIndex">↶</span>'
     return `<button class="opt lookOption${browsing&&armorChoice===n?' active':''}" data-armor="${n}">${icon}<span class="lookName">${label}</span>${mark}</button>`
   }).join('')||'<div class="emptyLooks">尚未保存组合</div>'
 }
 return `<div ${editName?'inert':''}><aside class="panel wing leftWing armorParts" ${armorMenu!==null?'inert':''}><h2>${heading}${preview}</h2><div class="lookGrid">${parts}${library}</div></aside>
 <aside class="panel wing rightWing compact lookCatalog${browsing?' browsing':''}" id="armorOptions"><h2>${title}</h2>${options}</aside></div>${editName?nameEditor():''}`
}

function weaponHints(){
 const changed=previewBlade!==currentBlade()
 return key('A',changed?'应用外观':'确定','confirm')+
   (previewBlade?key('X','显示本体','clear'):'')+key('B',changed?'取消':'返回','back')
}
function weaponView(){
 const id=gearIds[0],applied=ownBlade(id)
 const options=bladeNames.map((label,n)=>lookOption('blade',n,label,n===previewBlade,n===applied)).join('')
 return `<aside class="panel wing leftWing compact weaponSubject"><h2>当前武器</h2>
 <div class="weaponIdentity">${gearIcon(0)}<span class="gname">${gearById[id][1]} <span class="serial">#${id}</span></span></div></aside>
 <aside class="panel wing rightWing compact lookCatalog browsing" aria-label="大剑外观"><h2>大剑外观</h2>${options}</aside>`
}
function gearCommands(){
 const rows=commands(),top=Math.min(10.1+item*11.34,88.8-rows.length*7.3-2.1)
 return `<div class="shade" data-close="1"></div><section class="panel actionMenu" role="dialog" aria-modal="true" aria-label="${equip()[1]} 操作" style="top:${top}%">${rows.map(([id,label],i)=>`<button class="opt ${i===commandIndex?'active':''}" data-option="${i}" aria-pressed="${i===commandIndex}">${label}</button>`).join('')}</section>`
}
function homeView(){
 return `<aside class="panel wing leftWing compact homeMenu"><h2>装备管理</h2>${homeRows().map(([id,label],i)=>`<button class="opt ${homeIndex===i?'active':''}" data-home="${i}" aria-pressed="${homeIndex===i}">${label}</button>`).join('')}</aside>`
}
function pickView(){
 const id=pickId, gear=currentCandidate().map(key=>gearById[key]), g=gear[item]
 const stats=item===0?previewSource(id,ownBlade(id))+elementRow(weaponElements[g.id]):ask(g[0],g[1])+(item===6?'':ask('防御力',g[4]))
 return `<aside class="panel wing leftWing compact"><h2>${gearLabel()}</h2>${possibleItems().map(x=>`<button class="opt lineup ${x===id?'active':''}" data-pick="${x}" aria-pressed="${id===x}">${item?gearIcon(item):miniArt(ownBlade(x),0,true)}<span><b>${gearById[x][1]}${!item?'　#'+x:''}</b>${item?'':`<small class="sub">${bladeNames[ownBlade(x)]}</small>`}</span>${x===gearIds[item]?'<small class="plus">穿戴中</small>':''}</button>`).join('')}</aside>
 <aside class="panel wing rightWing compact compareItem"><h2>装备详情</h2>${stats}${combatPreview('换装后')}${!g[2].length?'':sec('镶嵌槽')+`<div class="bigslots">${g[2].map((cap,j)=>`<span class="socket">${icon(cap,g[3][j],item)}</span>`).join('')}</div>`}${pieceEffects(g,item,viewedStats())}</aside>${skillPanel()}`
}
function gemSale(){
 const n=bagGem, count=jewelStock[n], total=saleAmount*sellPrice[n]
 return `<div class="shade bagShade" data-close="1"></div><section role="dialog" aria-modal="true" aria-label="出售装饰品" class="panel saleDialog">
 <h2>出售装饰品</h2>
 <div class="dealItem">${gemGlyph(n)}<b>${jewels[n]}</b><span class="gold">${formatZ(sellPrice[n])}</span></div>
 <div class="amountBar"><span>数量</span><div><button data-cmd="less" aria-label="减少数量" ${saleAmount<=1?'disabled':''}>◀</button><b>${saleAmount} / ${count}</b><button data-cmd="more" aria-label="增加数量" ${saleAmount>=count?'disabled':''}>▶</button></div></div>
 ${ask('卖出合计','+'+formatZ(total),'plus')}${ask('出售后金额',formatZ(money+total),'gold')}
 </section>`
}

const bagCap=()=>rules.caps[gemSkill(bagGem)]||jewelDefs[bagGem].points
function bagView(){
 const rows=bagRows(),n=bagGem
 if(!rows.length)return '<aside class="panel gemList"><h2>装饰品</h2><p class="noStock">暂无空闲装饰品</p></aside>'
 const page=jewelPage(rows,n),lv=focusRight?bagLevel:jewelDefs[n].points
 const effects=effectLine(gemSkill(n),0,lv)
 const levels=saleAmount?'':Array.from({length:bagCap()},(_,i)=>`<button data-level="${i+1}" class="key ${i+1===lv?'gold':''}">Lv.${i+1}</button>`).join(' ')
 return `<aside class="panel gemList ${saleAmount?'passive':''}"><div class="bagGrid gemHead"><h2>装饰品</h2><span>数量</span></div>
 ${page.rows.map(k=>`<button data-bag="${k}" class="opt bagGrid ${k===n?'active':''}" aria-pressed="${k===n}" ${saleAmount?'disabled':''}><span>${gemGlyph(k)}<b>${jewels[k]}</b></span><span class="stockCount">${jewelStock[k]}</span></button>`).join('')}${jewelPager(page)}</aside>
 <aside class="panel gemInfo"><h2>装饰品详情</h2>
 <div class="gemTitle">${gemGlyph(n)}<b>${jewels[n]}</b></div>
 ${ask('售价',formatZ(sellPrice[n]),'gold')}
 ${sec('装饰品技能')}<div class="gemSkill"><b>${bonus(n)}</b><div class="gemLevels">${levels}</div><p>${effects}</p></div></aside>${saleAmount?gemSale():''}`
}
function bagFooter(){
 const free=jewelStock[bagGem]
 if(saleAmount)return key('A','确认出售','confirm')+key('B','取消','back')+(free>1?key('X',saleAmount===free?'最少':'最多','most'):'')
 return (free?key('A','出售','confirm'):'')+key('B','返回','back')
}
const emblems={
 fire:['#fc9470','M12 1C14 7 19 8 18 13L21 10C25 21 15 24 12 23S-1 19 5 9L7 13Q6 8 12 1ZM12 12Q5 21 12 21T12 12Z'],
 water:['#7fc5f3','M12 1Q15 6 19 11C27 23 5 29 3 16Q3 12 12 1ZM7 12Q5 19 13 20Q9 17 7 12Z'],
 thunder:['#ffe076','M13 1H22L14 10H20L5 24L9 14H3Z'],
 ice:['#95e7ec','M12 0L15 5L13 9L18 6L23 6L20 11L16 12L20 13L23 18L17 18L13 15L15 20L12 24L9 20L11 15L7 18H1L4 13L8 12L4 11L1 6H7L11 9L9 5Z'],
 dragon:['#d7a6e8','M3 1L10 6L17 3L12 9L22 7L18 14L9 17L17 17L12 23L1 21L7 15L15 12L7 12Z']
}
function elementMark(key){
 const [color,path]=emblems[key]
 return `<svg aria-hidden="true" viewBox="0 0 24 24" class="emblem" data-element="${key}"><path d="${path}" fill="${color}" fill-rule="evenodd" stroke="#241c15" stroke-width=".9" stroke-linejoin="round"/></svg>`
}

function elementRow({key,value}={}){
 const name=elements.find(([k])=>key===k)?.[1]
 if(!name||!value)return ask('属性','无')
 return ask('属性',`<span class="elementAttack">${elementMark(key)}${name}<span>${value}</span></span>`)
}
function abilityPanel(){
 const r=abilitySource(),mods=r.mods
 const weapon=r.weapon+(r.number?' #'+r.number:'')
 const vitals=(name,value,color)=>`<div class="vital ${color}"><span>${name}</span><i aria-hidden="true"></i><b>${value}</b></div>`
 const offense=ask('武器',weapon)+ask('攻击力',r.attack)+ask('会心率',r.crit+'%')+
  (mods?ask('通常弹 2',(mods[0]?8:6)+' 发')+ask('速射',(mods[3]?4:3)+' 连发')+ask('瞄准镜',mods[2]?'已安装':'无'):
   elementRow(r.element)+
   '<div class="sharpReadout"><span>锋利度</span><span class="sharp" role="img" aria-label="锋利度"></span></div>')
 const defense=ask('防御力',r.def)+elements.map(([key,name])=>{
   const n=r.resists[key]
   return ask(elementMark(key)+name+'耐性',n>0?'+'+n:n,n<0?'minus':n>0?'plus':'neutral')
 }).join('')
 return `<div class="shade abilityShade" data-close="1"></div><section class="panel abilityPanel" role="dialog" aria-modal="true" aria-label="完整能力值" tabindex="-1">
   <h2>能力值<span>${abilityTitle()}</span></h2>
   <div class="vitalRow">${vitals('体力',r.health,'life')}${vitals('耐力',r.stamina,'energy')}</div>
   <div class="abilityColumns"><div>${sec('攻击状态')}${offense}</div><div>${sec('防御状态')}${defense}</div></div>
 </section>`
}


function abilityKey(){
 return canShowStats()?key('X','能力值','stats'):''
}

function socketHints(){
 if(!pickingGem())return key('A','选珠','confirm')+abilityKey()+key('B','返回','back')
 const current=equip()[3][socket]
 return (canFit(choice)?key('A',choice===current?'确定':choice?'镶嵌':'取下','confirm'):'')+
    abilityKey()+(current&&choice?key(mode?'X':'Y','取下','clear'):'')+key('B','取消','back')
}
function footerKeys(){
 const labels=paneLabels()
 if(statsOpen||!labels)return primaryKeys()
 const tabs=key('ZL',labels[0],'leftPane')+key('ZR',labels[1],'rightPane')
 if(!focusRight)return tabs+primaryKeys()
 const a=view==='bag'?'':key('A',showSources?'收起来源':'技能来源','confirm')
 return tabs+a+abilityKey()+key('B','返回','back')
}
function primaryKeys(){
 const cancel=key('B','取消','back'), back=key('B','返回','back')
 if(statsOpen)return key('X','收起','stats')+back
 if(socketEdit)return socketHints()
 const stats=abilityKey()
 switch(view){
  case 'bag':return bagFooter()
  case 'commands':
  case 'home':return key('A','选择','confirm')+stats+back
  case 'mode':return key('A','确认切换','confirm')+stats+cancel
  case 'presets':return presetHints()
  case 'record':return registrationHints()
  case 'looks':return armorHints()
  case 'weapon':return weaponHints()
  case 'pick':return key('A','穿戴','confirm')+stats+cancel
  case 'status':return stats+back
  case 'forge':return (mode?'':key('A',upgrades[forgeChoice]?'复原演示':'确认客制','boost'))+stats+back
  default:return (mode?(equip()[2].length?key('A','镶嵌','confirm'):''):key('A','操作','confirm'))+stats+back
 }
}
function render(){
 const pages={home:homeView,bag:bagView,mode:modes,status:statusView,forge,looks:looksView,weapon:weaponView,presets:presetsView,record:registrationView,pick:pickView}
 const pane=pages[view]?pages[view]():loadout()+detail()+summary()+(pickingGem()?jewelPicker():view==='commands'?gearCommands():'')
 const sceneMode=view==='mode'?modeChoice:mode
 const content=sceneHead()+pane+notice()
 const visible=statsOpen?`<div class="abilityBase" inert>${content}</div>${abilityPanel()}`:content
 stage.innerHTML=jewelAtlas+`<div class="scene ${focusRight||browsingArmor()?'rightFocus':'leftFocus'} page-${view}${socketEdit?(pickingGem()?' choosingGem':' choosingSocket'):''} ${sceneMode?'game-classic':'game-newtype'}">${hunterArt(sceneMode)}${visible}<footer>${footerKeys()}</footer></div>`
 if(statsOpen)stage.querySelector?.('.abilityPanel')?.focus({preventScroll:true})
}
function setView(v){
 socketEdit=null
 statsOpen=false
 if(v!=='presets')presetAction=-1
 armorChoice=armorMenu=armorConfirm=null
 lastLookChoice=preferredLook=null
 previewArmor=v==='looks'?armorLook.slice():[]
 armorLibrary=false
 skillFocus=0
 focusRight=v==='status'&&!mode
 showSources=false
 bagLevel=0
 if(v==='commands'&&mode)v='equip'
 if(v==='home')homeIndex=Math.min(homeIndex,homeRows().length-1)
 if(v==='presets'&&view!=='record'){
   homeReturn=view==='home'
   highlightPreset(0)
 }
 if(mode&&['presets','record','looks','weapon','pick','bag'].includes(v))v='equip'
 if(v==='bag'){
   if(view!=='bag')bagParent=view==='home'?'home':'equip'
   bagGem=bagRows()[0]??0
 }
 saleAmount=0
 if(v==='mode'&&v!==view){modeChoice=1-mode;previous=isPicker()?'equip':view}

 editName=false
 regName=''
 if(v==='forge')forgeChoice=0
 if(['looks','weapon','pick'].includes(v)){
   cancelTarget=view==='commands'?'commands':'equip'
   fromView=['status','equip','home'].includes(view)?view:'equip'
   if(v==='looks')focusPart=1
   if(v==='weapon')previewBlade=ownBlade(gearIds[0])
   if(v==='pick')pickId=gearIds[item]
 }
 view=v
 render()
}
function action(cmd){
 if(statsOpen){
   if(cmd==='stats'||cmd==='back'){statsOpen=false;render()}
   return
 }
 report=''
 if(cmd==='stats'&&canShowStats()){statsOpen=true;return render()}
 if(editName)return editComboName(cmd)
 if(cmd==='leftPane'||cmd==='rightPane')return switchPane(cmd==='rightPane')
 if(focusRight){
   if(cmd==='back'&&view!=='status')return switchPane(false)
   if(cmd==='confirm'&&view!=='bag'){showSources=!showSources;return render()}
   if(cmd!=='back')return
 }
 if(view==='record'&&cmd==='rename')return openNameEditor()
 if(presetMenuOpen())return presetInput(cmd)
 if(view==='presets'&&cmd==='record')return startRegistration()
 if(view==='looks')return armorAction(cmd)
 if(view==='bag')return bagHandle(cmd)
 if(socketEdit)return socketAction(cmd)
 if(cmd==='back'){
   if(view==='equip')return goHome()
   if(view==='home'||view==='commands')return setView('equip')
   if(view==='presets'&&homeReturn)return setView('home')
   if(view==='weapon')previewBlade=currentBlade()
   if(view==='weapon'||view==='pick')return setView(cancelTarget)
   if(view==='record'){presetAction=registerParent;registerParent=-1;return setView('presets')}
   return setView(view==='mode'?previous:'equip')
 }
 if(cmd==='confirm'){
   if(view==='equip')return openGearMenu()
   if(view==='home')return chooseHome(homeIndex)
   if(view==='commands')return chooseCommand(commandIndex)
   if(view==='mode'){if(mode!==modeChoice){mode=modeChoice;item=0;socket=mode?0:1;slotHistory.fill(0)}if(previous==='home')homeIndex=homeRows().length-1;return setView(previous)}
   if(view==='presets')return enterPresetOptions()
   if(view==='record')return registerPreset()
   if(['weapon','pick'].includes(view))return applyVisual()
   if(view==='forge')return action('boost')
   return
 }
 if(['mode','looks','weapon','pick','presets','record'].includes(cmd))return setView(cmd)
 if(cmd==='clear'){
   if(view==='weapon')previewBlade=0
 }else if(cmd==='boost'){if(!mode){const k=forgeChoice,delta=upgrades[k]?1:-1;money+=delta*(k===0?100:110);if(k===0)ore+=2*delta;upgrades[k]=!upgrades[k]}}
 render()
}
function inputClick(e){
 if(e.target.closest('[data-close]'))return action('back')
 const b=e.target.closest('button');if(!b||b.disabled)return
 const d=b.dataset;report=''
 if(b.id==='fullscreen'){if(document.fullscreenElement)document.exitFullscreen();else stage.requestFullscreen?.();return}
 if(statsOpen)return action(d.cmd)
 if(editName){
   if(d.cmd)return editComboName(d.cmd)
   return
 }
 if(presetMenuOpen()){
   if(d.presetAction!==undefined)return activatePresetOption(+d.presetAction)
   if(d.cmd)return presetInput(d.cmd)
   return
 }
 if(d.step!==undefined)return turnPage(+d.step)
 if(d.view)return changeTab(d.view)
 if(view==='looks')return armorClick(d)
 if(d.level!==undefined){focusRight=true;bagLevel=+d.level;return render()}
 if(d.item!==undefined&&view==='status'){focusRight=false;item=+d.item;return render()}
 if(!d.cmd&&d.skill===undefined)focusRight=false
 if(d.gemPage!==undefined)return turnJewelPage(+d.gemPage)
 if(d.bag!==undefined){bagLevel=0;chooseBag(+d.bag);return render()}
 if(d.option!==undefined)return chooseCommand(+d.option)
 if(d.home!==undefined)return chooseHome(+d.home)
 if(view==='commands'&&!d.cmd)return
 if(d.skill!==undefined){
   showSources=!(focusRight&&showSources&&selectedSkill(viewedStats())===+d.skill)
   skillFocus=+d.skill;focusRight=true;return render()
 }
 if(d.cmd)return action(d.cmd)
 if(d.sock&&view==='equip'){
   const [i,j]=d.sock.split(',').map(Number)
   const parent=socketEdit&&i===item?socketEdit.parent:'equip'
   selectPart(i);setSocket(j)
   return openSockets(parent,true)
 }
 if(socketEdit){
   if(pickingGem()&&d.gem!==undefined&&canFit(+d.gem)){
     if(choice===+d.gem)return socketAction('confirm')
     choice=+d.gem;skillFocus=0;return render()
   }
   return
 }
 if(d.item!==undefined){const invoke=view==='equip';selectPart(+d.item);return invoke?openGearMenu():setView('equip')}
 skillFocus=0
 if(d.part!==undefined)forgeChoice=+d.part
 else if(d.m!==undefined)modeChoice=+d.m
 else if(d.preset!==undefined){if(presetIndex===+d.preset)return enterPresetOptions();highlightPreset(+d.preset)}
 else if(view==='weapon'&&d.blade!==undefined){
   if(previewBlade===+d.blade)return action('confirm')
   previewBlade=+d.blade
 }
 else if(d.pick!==undefined)pickId=d.pick
 render()
}
function press(e){
 const k=e.key.length===1?e.key.toLowerCase():e.key
 if(e.altKey||e.ctrlKey||e.metaKey||e.isComposing)return
 if(statsOpen&&k==='Tab'){e.preventDefault();return}
 if((socketEdit||view==='commands'||view==='weapon'||saleAmount||presetMenuOpen()||browsingArmor())&&k==='Tab'){e.preventDefault();navigate(e.shiftKey?'ArrowUp':'ArrowDown');return}
 if(e.target.id==='presetName'){
   if(k==='Escape'||k==='Enter'){e.preventDefault();if(!e.repeat)editComboName(k==='Enter'?'finish':'back')}
   return
 }
 if((k==='PageUp'||k==='PageDown')&&pagedJewels()){
   e.preventDefault()
   if(!e.repeat)return turnJewelPage(k==='PageUp'?-1:1)
   return
 }
 if(!['ArrowUp','ArrowDown','ArrowLeft','ArrowRight','Enter','Escape','x','y','a','b','l','r','q','e'].includes(k))return
 if(k==='Enter'&&!socketEdit&&!browsingArmor()&&!presetMenuOpen()&&view!=='commands'&&view!=='weapon'&&e.target.closest('a,button:focus-visible'))return
 e.preventDefault()
 if(e.repeat&&!k.startsWith('Arrow'))return
 return navigate(k)
}
function navigate(k){
 if(statsOpen){
  if(k==='x'||k==='b'||k==='Escape')return action('back')
  return
 }
 report=''
 if(editName){
   const command={Enter:'finish',a:'finish',b:'back',Escape:'back'}[k]
   if(command)return editComboName(command)
   return
 }
 if(presetMenuOpen()){
   const intent={Enter:'confirm',a:'confirm',Escape:'back',b:'back',ArrowUp:'up',ArrowDown:'down'}[k]
   if(intent)return presetInput(intent)
   return
 }
 if(k==='q'||k==='e')return switchPane(k==='e')
 if(view==='status'&&(k==='ArrowLeft'||k==='ArrowRight'))return switchPane(k==='ArrowRight')
 if(focusRight&&k==='y')return
 if(focusRight&&k.startsWith('Arrow')){
   const step=k==='ArrowDown'||k==='ArrowRight'?1:-1
   if(view==='bag'){
     const max=bagCap()
     bagLevel=((bagLevel-1+step+max)%max)+1
   }else if(k==='ArrowDown'||k==='ArrowUp')stepSkill(step)
   return render()
 }
 if(k==='Enter'||k==='a')return action('confirm')
 if(k==='Escape'||k==='b')return action('back')
 if(k==='x'){
   if(canShowStats())return action('stats')
   if(view==='bag'&&saleAmount)return action('most')
   if(view==='weapon'||view==='looks'||mode&&pickingGem())return action('clear')
   return
 }
 if(k==='y'){
   if(socketEdit)return !mode&&pickingGem()?action('clear'):undefined
   if(view==='presets')return startRegistration()
   if(view==='looks')return action('apply')
   if(view==='record')return action('rename')
   return
 }
 if(k==='l'||k==='r')return turnPage(k==='l'?-1:1)
 if(!k.startsWith('Arrow'))return
 const vertical=k==='ArrowUp'||k==='ArrowDown',delta=k==='ArrowDown'||k==='ArrowRight'?1:-1
 if(view==='bag'){
   bagLevel=0
   if(!vertical&&!saleAmount)return turnJewelPage(delta)
   moveSale(delta);return render()
 }
 if(view==='commands'){
   if(vertical){const n=commands().length;commandIndex=(commandIndex+delta+n)%n}
   return render()
 }
 if(view==='home'){const n=homeRows().length;homeIndex=(homeIndex+n+delta)%n;return render()}
 if(socketEdit)return moveSocket(vertical,delta)
 if(view==='status'&&!mode){item=(item+delta+7)%7;return render()}
 skillFocus=0
 if(view==='mode')modeChoice=1-modeChoice
 if(view==='forge')forgeChoice=(forgeChoice+4+delta)%4
 if(view==='presets'){if(vertical)highlightPreset(presetIndex+delta);else movePresetPage(delta)}
 if(view==='looks'){
   if(vertical||armorConfirm!==null)return moveArmor(delta)
   if(armorMenu!==null)return
   if(browsingArmor()&&armorOptions().length>7){
     const options=armorOptions(),i=options.indexOf(armorChoice),pages=Math.ceil(options.length/7)
     armorChoice=options[Math.min(options.length-1,((Math.floor(i/7)+pages+delta)%pages)*7+i%7)]
     return render()
   }
   if(delta>0&&!browsingArmor())return action('confirm')
   if(delta<0&&browsingArmor()&&!armorLibrary)return action('back')
   return
 }
 if(view==='weapon'){
   if(!vertical)return
   previewBlade=(previewBlade+delta+bladeNames.length)%bladeNames.length
   return render()
 }
 if(view==='pick'){const ids=possibleItems();pickId=ids[(ids.indexOf(pickId)+delta+ids.length)%ids.length]}
 if(view==='equip'){
   if(!vertical)return
   selectPart((item+7+delta)%7)
 }

 render()
}
// Standard mapping uses face-button positions. Hints follow the Nintendo layout.
let heldPad='',nextRepeat=0,controllerFrame=0
function readPad(pad){
 if(!pad||pad.mapping!=='standard')return ''
 const button=n=>pad.buttons[n]?.pressed
 for(const [n,key] of [[1,'a'],[0,'b'],[3,'x'],[2,'y'],[4,'l'],[5,'r'],[6,'q'],[7,'e'],[12,'ArrowUp'],[13,'ArrowDown'],[14,'ArrowLeft'],[15,'ArrowRight']]){
   if(button(n))return key
 }
 const x=pad.axes[0]||0,y=pad.axes[1]||0
 if(Math.max(Math.abs(x),Math.abs(y))<.56)return ''
 if(Math.abs(x)>Math.abs(y))return x>0?'ArrowRight':'ArrowLeft'
 return y>0?'ArrowDown':'ArrowUp'
}
function sendPad(key,t){
 if(key!==heldPad){
   heldPad=key;nextRepeat=t+370
   if(key)navigate(key)
 }else if(key.startsWith('Arrow')&&t>=nextRepeat){nextRepeat=t+148;navigate(key)}
}
function pollPads(t){
 controllerFrame=0
 const pad=Array.from(navigator.getGamepads?.()||[]).find(p=>p?.connected&&p.mapping==='standard')
 if(!pad){heldPad='';return}
 if(document.visibilityState==='visible'&&document.hasFocus())sendPad(readPad(pad),t)
 else heldPad=readPad(pad)
 controllerFrame=requestAnimationFrame(pollPads)
}
function watchPads(){if(!controllerFrame)controllerFrame=requestAnimationFrame(pollPads)}

// The series examples reuse the panels without taking controller input.
if(stage){
 document.addEventListener('click',inputClick)
 document.addEventListener('keydown',press)
 document.addEventListener('input',e=>{if(editName&&e.target.id==='presetName')nameDraft=e.target.value})
 const initial=location.hash.slice(1)
 setView(['home','commands','equip','looks','weapon','bag','status','forge','mode','pick','presets'].includes(initial)?initial:'equip')
 if(navigator.getGamepads){window.addEventListener('gamepadconnected',watchPads);watchPads()}
}

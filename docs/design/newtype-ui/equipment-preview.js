// Local examples from the Newtype release replay and the weapon test packs.
(() => {
  'use strict'
  const root = document.getElementById('nt-equipment')
  const stage = root.querySelector('.nt-stage')
  const nav = root.querySelector('nav')
  const footer = root.querySelector('footer')
  const status = root.querySelector('.nt-read')
  const categories = ['轻弩', '重弩', '弓', '褪色者']
  const symbols = {
    '轻弩':'M3 18l7-6 2 1L23 5l2 3-9 8-1 5-4 2-1-4-4 4z M11 12l-2-3 4-3 2 3m-2 11 3 5m6-18 5-4',
    '重弩':'M2 20l5-6 4 1 10-10 6 6-10 10-5-1-5 6z M7 14l-2-4 5-4 5 4m2 0 5 5m-11 2 4-4m3 6 4 5-4 3-4-5',
    '弓':'M3 9c11-2 17 5 18 17M3 9l18 17M6 24L26 4m-7 1 7-1-1 7M4 21l2 3 3 2',
    '褪色者':'M15 2v26M8 8a7 7 0 1 0 14 0 7 7 0 1 0-14 0M3 16a7 7 0 1 0 14 0 7 7 0 1 0-14 0M13 16a7 7 0 1 0 14 0 7 7 0 1 0-14 0M6 24q9-6 18 0',
    '头部':'M4 16l2-8 9-5 10 5 2 9-2 9-5-2-2-7H4zm2 3h10l-5 7-6-1zM9 10l5 3m3-2 5-1',
    '身体':'M4 5l6-1 5 5 5-5 6 1 3 7-5 3-2 12H8L6 15l-5-3zM6 14l9 5 9-5M15 19v8m-6-5h12',
    '腕部':'M6 3l8 1 5 6-2 4 9 6-5 7-11-6-3-6-4-5zM9 15l8-3m-4 10 4-6m1 9 4-6',
    '腰部':'M5 5h20l1 6-2 2 4 9-8 5-5-8-5 8-8-5 4-9-2-2zM5 10h20M15 5v6M9 12l-2 8m14-8 2 8',
    '脚部':'M8 3h15l-3 9 2 8 5 4-1 3H3v-5l9-5L9 9zM10 10h11M12 17l7-3M5 23h12',
    '护石':'M4 4l6 2 5 5 7-6 4 3-6 6-6-1-6 1-4-5zM16 14l6 5-5 8-7 1 1-8zM14 21l3-2',
    '瓶':'M12 3h6v7l5 5v12H7V15l5-5zM10 6h10M8 17h14',
    '孔':'M8 3h14l4 6-6 10H10L4 9zM10 21h10l4 6H6zM10 5l5 11 5-11',
  }
  const icon = type => `<svg aria-hidden="true" viewBox="0 0 30 30" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round"><path d="${symbols[type]}"/></svg>`
  const equipment = [
    ['头部', '火龙头盔α', 40, '攻击 Lv.3', '#e8cc71',3],
    ['身体', '火龙胸甲α', 60, '弱点特效 Lv.2', '#e8cc71'],
    ['腕部', '初始腕甲', 2, '无', '#adbdcd'],
    ['腰部', '初始腰甲', 2, '无', '#adbdcd'],
    ['脚部', '初始腿甲', 2, '无', '#adbdcd'],
    ['护石', '攻击护石Ⅰ', 0, '攻击 Lv.1', '#bba1e1',1]
  ]
  const alternatives = [
    ['头部','初始头盔',2,'无','#adbdcd'],
    ['身体','初始胸甲',2,'无','#adbdcd'],
    ['腕部','铠裂腕甲α',45,'防御性能 Lv.1','#e8cc71'],
    ['腰部','铠裂腰甲α',45,'无','#e8cc71'],
    ['脚部','铠裂腿甲α',45,'无','#e8cc71'],
    ['护石','攻击护石Ⅱ',0,'攻击 Lv.2','#bba1e1',2]
  ]
  const piece=(i,copy)=>copy?alternatives[i]:equipment[i]
  const ordinary = ['通常弹1','通常弹2','通常弹3','贯通弹1','贯通弹2','贯通弹3','散弹1','散弹2','散弹3',
    '穿甲榴弹1','穿甲榴弹2','穿甲榴弹3','扩散弹1','扩散弹2','扩散弹3','火炎弹','水冷弹','电击弹','冰结弹','灭龙弹',
    '毒弹1','毒弹2','麻痹弹1','麻痹弹2','睡眠弹1','睡眠弹2','减气弹1','减气弹2','回复弹1','回复弹2','染色弹','捕获麻醉弹','炼金狩技弹药']
  const magazines = (capacities, siege={}) => capacities.map((capacity,i) =>
    [ordinary[i],capacity,siege[i]]).filter(row=>row[1])
  const weapons = [
    {name:'铁制轻弩', attack:120, affinity:0, mods:'消音器 · 瞄准镜', slots:[1],
      ammo:[['通常弹1',6],['通常弹2',5,'×3'],['贯通弹2',3]], internal:[['碎石弹',6,'',20]]},
    {name:'魔法神灯', attack:320, affinity:35, mods:'标准', slots:[4,2,1],
      ammo:magazines([8,8,9,4,4,4,8,6,6,2,2,1,2,2,1,4,4,4,4,3,4,3,3,1,3,1,3,1,3,1,2,2,3]),
      internal:[['LV1强装弹',4,'',24],['毒烟弹',1,'',5],['烈光弹',1,'',6],['鬼人弹',1,'',5],['硬化弹',1,'',5]]},
    {name:'钢制重弩', attack:180, affinity:10, mods:'盾牌 · 瞄准镜', slots:[1],
      ammo:[['通常弹1',6],['通常弹2',4],['贯通弹2',3,'12发']], internal:[['碎石弹',4,'',20]]},
    {name:'大七星天炮', attack:320, affinity:0, defense:30, mods:'标准', slots:[4,2,1],
      ammo:magazines([9,11,11,5,5,5,6,6,6,2,2,1,2,2,2,0,0,5,0,0,3,1,3,1,3,1,3,1,3,3,2,2,3],{26:'6发'}),
      internal:[['龙击弹',1,'',4],['鬼人会心弹',1,'',5],['LV1贯穿电击弹',5,'',50],['LV2贯穿电击弹',5,'12发',25]]},
    {name:'雪原冰尘', attack:330, affinity:0, element:'冰 12', slots:[4,2,1]}
  ]
  const arrows = [['连射',3],['贯穿',4],['重射',5],['扩散',4]]
  const bottles = ['强击瓶2','属性强化瓶1','毒瓶','麻痹瓶','睡眠瓶','染色瓶','炼金狩技瓶']
  // Name, attack, affinity, sharpness level, socket count, element on Rivers of Blood VIII.
  const infusions = [
    ['标准',340,0,9,2,'无'],['厚重',390,-10,7,0,'无'],['锋利',300,30,11,2,'无'],
    ['优质',315,10,10,3,'无'],['魔力',330,5,9,0,'无'],
    ...['火','水','雷','冰','龙'].map(name => [name,305,0,9,2,name+' 54']),
    ['毒',305,0,9,2,'毒 34'],['麻痹',290,0,8,1,'麻痹 27'],['睡眠',290,0,8,1,'睡眠 27'],['爆破',305,0,9,2,'爆破 34']
  ]
  const groups = ['战灰','质变']
  const labels = [['无','狮子斩'],infusions.map(entry => entry[0])]
  const initial = () => ({
    type:0, light:0, heavy:0, slot:1, pane:'gear', worn:equipment.map(() => true), jewel:false,
    copies:equipment.map(()=>0), cursor:0, fromActions:false,
    tuning:[1,3], group:0, option:1, mounted:3
  })
  const state = initial()
  function restored(value) {
    const saved = value?.privateContent
    if (!saved || ![1,2].includes(saved.version)) return
    const v = saved.version===1 ? {...initial(),...saved.view} : saved.view
    if (!v || ![0,1,2,3].includes(v.type) || ![0,1].includes(v.light) || ![0,1].includes(v.heavy) ||
        !Number.isInteger(v.slot) || v.slot<0 || v.slot>6 ||
        !Array.isArray(v.worn) || v.worn.length!==6 || v.worn.some(item=>typeof item!=='boolean') ||
        ![0,1].includes(v.group) || !Array.isArray(v.tuning) || v.tuning.length!==2 ||
        !v.tuning.every((n,i)=>Number.isInteger(n) && labels[i][n]) ||
        !Number.isInteger(v.option) || v.option<1 || !labels[v.group][v.option] ||
        typeof v.jewel!=='boolean' || !Number.isInteger(v.mounted) || v.mounted<0 || v.mounted>3 ||
        !Array.isArray(v.copies) || v.copies.length!==6 || v.copies.some(n=>n!==0&&n!==1) ||
        ![0,1].includes(v.cursor) || typeof v.fromActions!=='boolean' ||
        !['gear','page','groups','options','confirm','actions','replace'].includes(v.pane)) return
    if (['actions','replace'].includes(v.pane) && !v.slot) return
    if (v.pane==='actions' && v.cursor===1 && !v.worn[v.slot-1]) return
    if (v.pane==='page' && v.type===3 || ['groups','options','confirm'].includes(v.pane) && v.type!==3) return
    for (const key of Object.keys(state)) state[key] = v[key]
  }
  const gunIndex = () => state.type===0 ? 'light' : 'heavy'
  const weapon = () => weapons[state.type===2 ? 4 : state.type*2+state[gunIndex()]]
  const label = i => labels[i][state.tuning[i]]
  const field = (name,value) => `<div class="nt-field"><dt>${name}</dt><dd>${value}</dd></div>`
  const head = (title,end='') => `<div class="nt-head"><h2>${title}</h2>${end}</div>`
  const button = (cmd,name,text,cls='',attrs='') => `<button type="button" data-do="${cmd}" aria-label="${name}" class="${cls}" ${attrs}>${text}</button>`
  const back = () => button('back','返回','‹ 返回','nt-back')
  const action = (cmd,key,verb,detail='') =>
    button(cmd,verb,`<span class="nt-verb"><b>${key}</b>${verb}</span><span>${detail}</span>`,'nt-action')
  const pager = (i,n) => `<div class="nt-page">${button('prev','上一项','‹')}<span>${i}/${n}</span>${button('next','下一项','›')}</div>`
  const numbered = id => '#'+String(id).padStart(2,'0')
  const selected = on => `aria-pressed="${on}"`
  const change = (a,b,unit='') => a===b ? a+unit :
    `<s>${a}${unit}</s><em>→</em><span class="${b>a?'nt-up':'nt-down'}">${b}${unit}</span>`
  function slots(levels) {
    const cells = [0,1,2].map(i=>{
      if (!levels[i]) return '<span>—</span>'
      const mounted = state.type===2 && state.jewel && i===0
      return `<span class="${mounted?'nt-mounted':''}">${icon('孔')}<small>${mounted?'强弓珠':'Lv.'+levels[i]}</small></span>`
    })
    return `<div class="nt-sub">镶嵌槽</div><div class="nt-sockets">${cells.join('')}</div>`
  }
  function equipmentList() {
    const kind = categories[state.type]
    const rows = [[kind,state.type===3?'尸山血海Ⅷ':weapon().name,0,'','#f2dc75'], ...state.copies.map((n,i)=>piece(i,n))]
    return rows.map(([part,name,,,color],i)=>{
      const worn = i===0 || state.worn[i-1]
      const tag = i===0 ? '公会风格' : i===6 ? '' : 'Lv.1'
      const left = `<span class="nt-glyph" style="color:${color}">${icon(part)}</span>`
      const title = `<span class="nt-name"><small>${part}</small>${worn?name:'未装备'}</span>`
      const right = `<span class="nt-tag">${worn?(state.type===3&&i===0?'褪色者':tag):'空'}</span>`
      return button('slot-'+i,part+' '+(worn?name:'未装备'),left+title+right,'nt-entry nt-slot'+(worn?'':' nt-empty'),selected(i===state.slot))
    }).join('')
  }
  function gunPage(gun) {
    const dense = gun.ammo.length > 7
    const cols = gun.ammo.length>22 ? 3 : dense ? 2 : 1
    const length = Math.ceil(gun.ammo.length / cols)
    const extra = state.type===1 ? '蹲射' : '速射'
    const table = (rows,inside=false) => {
      const title = inside?'内藏弹':'可用弹药'
      const body = rows.map(([name,capacity,special,carry])=>{
        const bullets = dense?'':`<span class="nt-bullets" aria-hidden="true">${'<i></i>'.repeat(capacity)}</span>`
        return `<tr class="${special?'nt-up':''}"><td>${name}${bullets}</td>${inside?' <td>'+carry+'</td>':''}<td>${capacity}发</td><td>${special||'—'}</td></tr>`
      }).join('')
      return `<table class="${dense?'nt-dense':''}" aria-label="${title}"><thead><tr><th>${title}</th>${inside?'<th>携带</th>':''}<th>装填</th><th>${extra}</th></tr></thead><tbody>${body}</tbody></table>`
    }
    return head('弹种表',back())+`<div class="nt-tables" style="--cols:${cols}">${Array.from({length:cols},(_,i)=>
      table(gun.ammo.slice(i*length,(i+1)*length))).join('')}</div>`+table(gun.internal,true)
  }
  const gemControl = () => button('jewel',state.jewel?'取下强弓珠':'镶入强弓珠',
    `<span>◇　强弓珠</span><span>${state.jewel?'取下':'镶入'}　Y</span>`,'nt-gem',selected(state.jewel))
  function bowPage() {
    const max = state.jewel ? 4 : 3
    const stages = arrows.map(([kind,level],i)=>{
      const track = arrows.map((_,j)=>`<i class="${j<=i?'on':''}"></i>`).join('')
      const note = i+1===max ? '最高蓄力' : i>=max ? '未解锁' : '可用'
      return `<div class="nt-charge ${i+1===max?'nt-high':i>=max?'nt-lock':''}">
        <span>蓄力 ${i+1}</span><span class="nt-track" aria-hidden="true">${track}</span>
        <strong>${kind} Lv.${level}</strong><small>${note}</small></div>`
    }).join('')
    return head('蓄力箭种',back())+`<dl>${field('曲射　集中','可用蓄力　'+max+' 段')}</dl>${stages}
      <div class="nt-sub">可用瓶种　${bottles.length} 种</div>
      <div class="nt-bottles">${bottles.map(name=>`<div>${icon('瓶')}${name}</div>`).join('')}</div>${gemControl()}`
  }
  function weaponDetail() {
    const w = weapon()
    if(state.pane==='page') return state.type===2 ? bowPage() : gunPage(w)
    const bow = state.type===2
    const title = head('装备详情',!bow ? pager(state[gunIndex()]+1,2) : '<small>弓</small>')
    const info = field('攻击力',w.attack)+field('会心率',w.affinity+'%')+field('属性',w.element||'无')+
      (w.defense?field('防御力','+'+w.defense):'')+(bow?field('曲射','集中'):field('改造',w.mods))
    const tiles = bow ? `<div class="nt-tiles">${arrows.map(([kind,n],i)=>{
      const lock = i===3&&!state.jewel
      return `<div class="${lock?'nt-lock':''}"><small>${i+1}段${lock?' 锁':''}</small>${kind}${n}</div>`
    }).join('')}</div>` : ''
    const link = bow ? action('page','←','蓄力箭种',bottles.length+' 种瓶') :
      action('page','←','弹种表',w.ammo.length+'种 · 内藏'+w.internal.length+'种')
    return title+`<h3>${w.name} ${numbered(1)}</h3><dl>${info}</dl>${tiles}${link}${slots(w.slots)}${bow?gemControl():''}`
  }
  function totals(worn,copies) {
    const weaponStats = state.type===3 ? infusions[state.tuning[1]].slice(1,3) : [weapon().attack,weapon().affinity]
    const defense = worn.reduce((sum,on,i)=>sum+(on?piece(i,copies[i])[2]:0),weapon()?.defense||0)
    const armorAttack = worn.reduce((sum,on,i)=>sum+(on?piece(i,copies[i])[5]||0:0),0)
    const level = Math.min(4,armorAttack+(state.type===3?state.mounted:0))
    return [defense,weaponStats[0]+level*3,weaponStats[1]+(level>=4?5:0)]
  }
  const slotMenu = () => state.pane==='actions'||state.pane==='replace'
  const slotKind = () => state.slot===6?'护石':'防具'
  function partMenu(){
    const i=state.slot-1
    const {worn,copies,cursor}=state
    if(state.pane==='replace'){
      return head('更换'+slotKind(),back())+[0,1].map(n=>{
        const name=piece(i,n)[1]
        const tag=worn[i]&&n===copies[i]?'当前':numbered(i+2+n*6)
        return button('copy-'+n,name,`<span>${name}</span><span class="nt-tag">${tag}</span>`,'nt-entry',selected(cursor===n))
      }).join('')
    }
    const title=equipment[i][0]+'操作'
    const changeName='更换'+slotKind()
    const removeName='卸下'+slotKind()
    return head(title,back())+
      button('replace',changeName,changeName+'<span class="nt-tag">›</span>','nt-entry',selected(cursor===0))+
      (worn[i]?button('remove',removeName,removeName,'nt-entry',selected(cursor===1)):'')
  }
  function armorDetail() {
    const i=state.slot-1
    const worn=state.worn[i]
    const changing=state.pane==='replace'
    const removing=state.pane==='actions' && state.cursor===1 && worn
    const copy=changing?state.cursor:state.copies[i]
    const [part,name,defense,skill]=piece(i,copy)
    const title=head(removing?'卸下预览':changing?'试装预览':'装备详情',`<small>${part}</small>`)
    if(!worn&&!changing) return title+'<h3 class="nt-empty">未装备</h3>'
    let info=''
    if(removing||changing&&(!worn||copy!==state.copies[i])){
      const next=state.worn.slice()
      const copies=state.copies.slice()
      next[i]=!removing
      copies[i]=copy
      const before=totals(state.worn,state.copies)
      const after=totals(next,copies)
      if(removing) info+=field('状态','已装备　→　未装备')
      if(!worn) info+=field('状态','未装备　→　已装备')
      info+=['防御力','攻击力','会心率'].map((k,j)=>
        before[j]!==after[j]?field(k,change(before[j],after[j],j===2?'%':'')):'').join('')
    } else {
      if(defense) info+=field('防御力',defense)
      if(worn) info+=field('状态','已装备')
    }
    if(!removing && skill!=='无') info+=field('装备技能',skill)
    return title+`<h3>${name} ${numbered(i+2+copy*6)}</h3><dl>${info}</dl>`
  }

  const custom = () => ['groups','options','confirm'].includes(state.pane)
  const optionIndex = () => state.tuning[state.group]===state.option ? 0 : state.option
  const optionVerb = () => optionIndex() ? '客制' : '撤销'
  function groupList() {
    if(state.pane==='groups'){
      return head('装备客制',back())+groups.map((name,i)=>button('group-'+i,name,
        `<span>${name}</span><span class="nt-tag">${label(i)}</span><span class="nt-gold">→</span>`,
        'nt-entry',selected(i===state.group))).join('')
    }
    const choices = labels[state.group]
    const first = state.option>7?8:1
    const pages = choices.length>8?pager(first===1?1:2,2):''
    return head('装备客制 · '+groups[state.group],pages)+choices.slice(first,first+7).map((name,index)=>{
      const current = state.tuning[state.group]===index+first
      return button('option-'+(index+first),name,`<span>${name}</span>${current?'<span class="nt-tag">已客制</span>':''}`,
        'nt-entry',selected(state.option===index+first))
    }).join('')+`<div class="nt-tip">${back()}</div>`
  }
  function tarnishedDetail(){
    const saved = infusions[state.tuning[1]]
    const picking = state.pane==='options'||state.pane==='confirm'
    const target = picking ? optionIndex() : state.tuning[state.group]
    const next = state.group===1 ? infusions[target] : saved
    const refund = Math.max(0,state.mounted-next[4])
    const row = i => {
      const choice = label(i)
      return field(groups[i],i===state.group && picking ?
        `<s>${choice}</s><em>→</em><span class="nt-up">${labels[i][target]}</span>` : choice)
    }
    let details = field('攻击力',change(saved[1],next[1]))+field('会心率',change(saved[2],next[2],'%'))+
      field('属性',next[5])+field('锋利度等级',change(saved[3],next[3]))+
      field('镶嵌槽',change(saved[4],next[4],' 孔'))
    if(!picking) details+=field('出血',Math.floor(next[1]/10))
    if(next[0]==='魔力') details+=field('狩技槽与炼金槽积累','×1.20')
    if(picking && state.group===0) details=''
    if(picking) details+=field('费用','0 z')
    const heading = state.pane==='confirm'?'确认'+optionVerb():picking?'客制预览':'装备详情'
    const title = head(heading,'<small>RARE 10</small>')+'<h3>尸山血海Ⅷ #01</h3>'
    const overview = custom() ? field('武器类型','刀') : row(0)+row(1)
    const info = `<dl>${picking?row(state.group):overview}${details}</dl>`
    const note = refund>0 ? `<p class="nt-tip nt-gold">退还 ${refund} 颗装饰品</p>` : ''
    let commands = ''
    if(!custom()) commands=action('custom','A','装备客制','战灰 / 质变')
    if(state.pane==='options') commands=action('ask','A',optionVerb(),labels[state.group][state.option])
    if(state.pane==='confirm'){
      commands=`<div class="nt-choice">${button('commit','确认','确认')+button('back','取消','取消')}</div>`
    }
    return title+info+note+commands
  }
  function controls(){
    const key = (k,name,cmd) => button(cmd,name,`<kbd data-key="${k}">${k}</kbd>${name}`)
    let items=[]
    if(state.pane==='confirm') items=[key('A','确认','commit'),key('B','取消','back')]
    else if(state.pane==='options') items=[key('A',optionVerb(),'ask'),key('B','返回','back')]
    else if(state.pane==='groups') items=[key('A','进入'+groups[state.group],'accept'),key('B','返回','back')]
    else if(state.pane==='page') items=[key('B','返回','back')]
    else if(state.pane==='actions') items=[key('A','选择','accept'),key('B','返回','back')]
    else if(state.pane==='replace') items=[key('A','穿戴','accept'),key('B','取消','back')]
    else if(state.slot) items=[key('A','操作','actions'),key('→','更换','replace'),key('B','武器栏','back')]
    else if(state.type===3) items=[key('A','装备客制','custom')]
    else {
      items=[key('←',state.type===2?'蓄力箭种':'弹种表','page')]
      if(state.type<2) items.push(key('A','切换'+categories[state.type],'next'))
    }
    if(state.type===2 && !state.slot) items.push(key('Y',state.jewel?'取下强弓珠':'镶入强弓珠','jewel'))
    if(state.pane!=='confirm' && !slotMenu()) items.push(key('L','上一类','earlier'),key('R','下一类','later'))
    return items.join('')
  }
  function render(){
    const focus = root.contains(document.activeElement) && document.activeElement.dataset?.do
    root.querySelector('h1').textContent = custom()?'装备客制':'更换装备'
    nav.innerHTML = categories.map((name,i)=>button('type-'+i,name,icon(name)+name,'',selected(i===state.type))).join('')
    stage.classList.toggle('nt-open',state.pane==='page')
    stage.classList.toggle('nt-manage',slotMenu())
    const left = custom()?groupList():equipmentList()
    const menu = slotMenu()?`<section class="nt-panel nt-menu" aria-label="部位操作" style="--slot:${state.slot}">${partMenu()}</section>`:''
    const right = state.slot ? armorDetail() : state.type===3 ? tarnishedDetail() : weaponDetail()
    stage.innerHTML = `<section class="nt-panel nt-left" aria-label="${custom()?'客制项目':'装备栏'}">${left}</section>${menu}
      <section class="nt-panel nt-detail" aria-label="详情">${right}</section>`
    footer.innerHTML = controls()
    if(focus) {
      const target = root.querySelector('[data-do="'+focus+'"]') || stage.querySelector('[aria-pressed="true"]') || nav.querySelector('[aria-pressed="true"]')
      target?.focus({preventScroll:true})
    }
  }
  const cycle = (value,delta,n) => (value+delta+n)%n
  function selectType(i){
    state.type=i
    state.slot=0
    state.pane=i===3?'groups':'gear'
    state.group=0
    state.option=1
  }
  function group(i) {
    state.group=i
    state.option=state.tuning[i] || 1
    state.pane='options'
  }
  function backToParent(){
    if(state.pane==='confirm') state.pane='options'
    else if(state.pane==='options') state.pane='groups'
    else if(slotMenu()){
      state.pane=state.pane==='replace' && state.fromActions?'actions':'gear'
      state.cursor=0
      state.fromActions=false
    }
    else {
      state.pane='gear'
      state.slot=0
    }
  }
  function dispatch(cmd){
    if(!cmd) return
    const dir = ['prev','up','earlier'].includes(cmd)?-1:1
    if(cmd==='accept'){
      if(state.pane==='groups') return dispatch('group-'+state.group)
      if(state.pane==='options') return dispatch('ask')
      if(state.pane==='confirm') return dispatch('commit')
      if(state.pane==='page') return dispatch('back')
      if(state.pane==='actions') return dispatch(state.cursor===0?'replace':'remove')
      if(state.pane==='replace') return dispatch('copy-'+state.cursor)
      return dispatch(state.slot?'actions':state.type===3?'custom':state.type<2?'next':'page')
    }
    if(cmd.startsWith('type-')) selectType(Number(cmd.slice(5)))
    else if(cmd==='earlier'||cmd==='later') {
      if(slotMenu()) return
      selectType(cycle(state.type,dir,4))
    }
    else if(cmd==='back') backToParent()
    else if(cmd==='commit' && state.pane==='confirm'){
      state.tuning[state.group]=optionIndex()
      state.mounted=Math.min(state.mounted,infusions[state.tuning[1]][4])
      state.pane='options'
    }
    else if(state.pane==='confirm') return
    else if(cmd.startsWith('slot-')) {
      const slot=Number(cmd.slice(5))
      if(slot && slot===state.slot && state.pane==='gear') return dispatch('actions')
      state.slot=slot
      state.pane='gear'
    }
    else if(cmd==='actions' && state.slot && state.pane==='gear'){
      state.pane='actions'
      state.cursor=0
    }
    else if(cmd==='replace' && state.slot){
      state.fromActions=state.pane==='actions'
      state.pane='replace'
      state.cursor=state.copies[state.slot-1]
    }
    else if(cmd==='remove' && state.pane==='actions' && state.worn[state.slot-1]){
      if(state.cursor!==1) state.cursor=1
      else {
        state.worn[state.slot-1]=false
        state.pane='gear'
      }
    }
    else if(cmd.startsWith('copy-') && state.pane==='replace'){
      const n=Number(cmd.slice(5))
      if(n!==state.cursor) state.cursor=n
      else {
        state.copies[state.slot-1]=n
        state.worn[state.slot-1]=true
        state.pane='gear'
      }
    }
    else if(cmd==='custom' && state.type===3) state.pane='groups'
    else if(cmd.startsWith('group-')) group(Number(cmd.slice(6)))
    else if(cmd.startsWith('option-')) state.option=Number(cmd.slice(7))
    else if(cmd==='ask' && state.pane==='options') state.pane='confirm'
    else if(cmd==='jewel' && state.type===2 && !state.slot) state.jewel=!state.jewel
    else if(cmd==='up'||cmd==='down'){
      if(slotMenu()){
        if(state.pane==='replace' || state.worn[state.slot-1]) state.cursor=1-state.cursor
      }
      else if(state.pane==='groups') state.group=1-state.group
      else if(state.pane==='options') state.option=1+cycle(state.option-1,dir,labels[state.group].length-1)
      else if(state.pane==='gear') state.slot=cycle(state.slot,dir,7)
      else return
    } else if(cmd==='page'||cmd==='prev'||cmd==='next'){
      if(state.pane==='actions' && cmd==='page') return dispatch('back')
      if(state.pane==='gear' && state.slot && cmd==='next') return dispatch('replace')
      if(state.pane==='options' && state.group===1) state.option=state.option>7?1:8
      else if(state.pane==='page') state.pane='gear'
      else if(state.pane==='gear' && !state.slot){
        if(state.type===3) state.pane='groups'
        else if(state.type<2 && cmd!=='page') state[gunIndex()]=1-state[gunIndex()]
        else state.pane='page'
      } else return
    } else return
    render()
    status.textContent=stage.querySelector('.nt-detail').textContent.trim().slice(0,115)
    window.openai?.setWidgetState?.({
      modelContent:{weapon:categories[state.type],ash:label(0),infusion:label(1),chargePlus:state.jewel},
      privateContent:{version:2,view:JSON.parse(JSON.stringify(state))}
    })?.catch(()=>{})
  }
  root.addEventListener('click',event=>{
    const el=event.target.closest('button[data-do]')
    if (el) dispatch(el.dataset.do)
  })
  const keys = {a:'accept',b:'back',enter:'accept',escape:'back',arrowleft:'page',arrowright:'next',
    arrowup:'up',arrowdown:'down',l:'earlier',r:'later',y:'jewel',x:'page'}
  let keyboardFocus=false
  root.addEventListener('pointerdown',()=>{keyboardFocus=false})
  document.addEventListener('keydown',event=>{
    if(event.metaKey||event.ctrlKey||event.altKey||event.defaultPrevented) return
    if(event.key==='Tab') keyboardFocus=true
    if(event.key==='Enter'&&keyboardFocus&&event.target.closest?.('button')) return
    const cmd = keys[event.key.toLowerCase()]
    if(!cmd) return
    keyboardFocus=false
    event.preventDefault()
    if(!event.repeat||['up','down'].includes(cmd)) dispatch(cmd)
  })
  restored(window.openai?.widgetState)
  render()
  window.addEventListener('openai:set_globals',event=>{
    if(event.detail?.globals?.widgetState){
      restored(event.detail.globals.widgetState)
      render()
    }
  })

  // Match the Nintendo layout in equipment.js. Only the vertical cursor repeats.
  const bindings = ['back','accept','jewel','page','earlier','later','','','','','','','up','down','page','next']
  let polling=false, held='', repeatAt=0
  function poll(time){
    let pads
    try { pads = navigator.getGamepads?.() } catch { polling=false; return }
    const pad = Array.from(pads||[]).find(p=>p?.connected && p.mapping==='standard')
    if(!pad) { polling=false; held=''; return }
    const key = bindings.find((cmd,i)=>cmd && pad.buttons[i]?.pressed)
    const [x,y] = pad.axes
    const direction = Math.abs(x)>Math.abs(y) ? (x>0?'next':'page') : (y>0?'down':'up')
    const cmd = key || (Math.max(Math.abs(x),Math.abs(y))>.6 ? direction : '')
    const repeat = cmd===held && (cmd==='up'||cmd==='down') && time>=repeatAt
    if(cmd && (cmd!==held||repeat) && document.hasFocus() && !document.hidden){
      dispatch(cmd)
      repeatAt=time+(repeat?150:380)
    }
    held=cmd
    requestAnimationFrame(poll)
  }
  function watchPad(){
    if(!polling) { polling=true; requestAnimationFrame(poll) }
  }
  if(navigator.getGamepads) {
    window.addEventListener('gamepadconnected',watchPad)
    watchPad()
  }
})()

import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import test from 'node:test'
import {createContext, runInContext} from 'node:vm'

function menu(page){
  const stage={querySelector:()=>({focus(){},select(){}})}
  const document={getElementById:()=>stage,addEventListener(){}}
  const ui=createContext({document,navigator:{},location:{hash:'#'+page}})
  for(const file of ['jewels.js','equipment.js']){
    runInContext(readFileSync(new URL(file,import.meta.url),'utf8'),ui,{filename:file})
  }
  return {
    keys(...buttons){
      for(const button of buttons)ui.navigate(button)
      return stage.innerHTML
    },
    tab(view){
      ui.inputClick({target:{closest:selector=>selector==='button'?{dataset:{view}}:null}})
      return stage.innerHTML
    },
    read:expression=>runInContext(expression,ui)
  }
}

test('人物状态与装备箱共用能力值，个人总览不重复展开',()=>{
  const {keys}=menu('status')
  const overview=keys()
  const panel=html=>html.match(/<section class="panel abilityPanel"[^>]*>(.*?)<\/section>/s)[1]
  assert.deepEqual(panel(overview).match(/[火水雷冰龙]耐性/g),['火耐性','水耐性','雷耐性','冰耐性','龙耐性'])
  assert.doesNotMatch(overview,/role="dialog"|data-cmd="stats"/)
  assert.equal(keys('x'),overview)
  const detail=keys('q')
  assert.match(detail,/data-cmd="stats"/)
  const opened=keys('x')
  assert.match(opened,/role="dialog"/)
  assert.equal(panel(opened),panel(overview))
  assert.equal(keys('b'),detail)
  assert.equal(panel(menu('equip').keys('x')),panel(overview))
})

test('切回标签时恢复根页初始焦点',()=>{
  for(const [page,...path] of [
    ['equip','ArrowDown','a','a','ArrowDown','e','a'],
    ['equip','a','ArrowUp','a','a','ArrowDown','e'],
    ['presets','ArrowDown','y','e'],
    ['looks','ArrowDown','e','ArrowDown'],
    ['bag','ArrowRight','e','ArrowDown'],
    ['forge','ArrowDown'],
    ['mode','ArrowDown','e']
  ]){
    const {keys}=menu(page)
    const root=keys()
    assert.ok(keys(...path)!==root,page)
    assert.ok(keys('r','l')===root,page)
  }
})

test('页内换栏保留候选，点击其他标签丢弃未应用的幻化',()=>{
  const {keys,tab,read}=menu('looks')
  const fitting=keys('e','ArrowDown')
  assert.ok(tab('looks')===fitting)
  assert.ok(keys('q','e')===fitting)
  keys('a','y','e','ArrowDown','a')
  assert.equal(read('changedArmor()'),true)
  tab('bag')
  tab('looks')
  assert.equal(read('changedArmor()'),false)
  assert.equal(read('armorLook[0]'),1)
  keys('e')
  assert.equal(read('armorChoice'),1)
})

test('换装后回到该部位，登记后选中新行，切页放弃未登记的名称',()=>{
  const {keys,read}=menu('equip')
  keys('ArrowDown','a','a','ArrowDown','a')
  assert.equal(read('view'),'equip')
  assert.equal(read('item'),1)
  assert.equal(read('gearIds[1]'),'S1')
  keys('r','y','y')
  read("nameDraft='远行'")
  keys('Enter')
  assert.equal(read('regName'),'远行')
  keys('r','l','y')
  assert.equal(read('regName'),'')
  keys('a')
  assert.equal(read('presetIndex'),3)
  assert.equal(read('preset().ids[1]'),'S1')
  keys('l','r')
  assert.equal(read('presetIndex'),0)
  assert.equal(read('savedPresets.length'),4)
})

test('装备名称只用于展示，防具单独显示强化等级',()=>{
  const {read}=menu('equip')
  assert.match(read('detail(0)'), /<h2>装备详情<\/h2>/)
  assert.match(read('detail(2)'), /<h2>装备详情<span>Lv\.1<\/span><\/h2>/)
  assert.match(read('detail(6)'), /<h2>装备详情<\/h2><h3>攻击护石Ⅰ/)
  const before=read('JSON.stringify([totals().skills,totals().element])')
  read("for(const gear of sets[0])gear[1]='同名'")
  assert.equal(read('JSON.stringify([totals().skills,totals().element])'),before)
  assert.equal(read("statsFor([...sets[0].slice(0,6),gearById.T2]).raw[4]"),4)
})

import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import test from 'node:test'
import {runInNewContext} from 'node:vm'

function preview() {
  const events = {}
  const controls = {}
  const stage = {classList:{toggle(){}}, querySelector:()=>({textContent:''})}
  const root = {
    addEventListener(type, f) {events[type]=f},
    contains:()=>false,
    querySelector:selector => selector==='.nt-stage' ? stage : (controls[selector]??={})
  }
  let frame, pressed
  const pad = {connected:true,mapping:'standard',axes:[0,0],
    buttons:Array.from({length:16}, (_,i)=>({get pressed(){return i===pressed}}))}
  const env = {
    document:{getElementById:()=>root,addEventListener:root.addEventListener,hasFocus:()=>true},
    window:{addEventListener:root.addEventListener},
    navigator:{getGamepads:()=>[pad]},requestAnimationFrame:callback=>{frame=callback}
  }
  runInNewContext(readFileSync(new URL('equipment-preview.js',import.meta.url),'utf8'),env)
  return {
    footer:()=>controls.footer.innerHTML,
    click(...actions) {
      for(const action of actions){
        assert.ok([stage,controls.nav,controls.footer].some(el=>el.innerHTML.includes('data-do="'+action+'"')),action)
        events.click({target:{closest:()=>({dataset:{do:action}})}})
      }
      return stage.innerHTML
    },
    keys(...keys){
      for(const key of keys) events.keydown({key,preventDefault(){}})
      return stage.innerHTML
    },
    pad(key,time){
      pressed=key
      frame(time)
      return stage.innerHTML
    }
  }
}

test('弩的摘要只留入口，弹表列出普通弹和内藏弹',()=>{
  const {click,keys}=preview()
  assert.doesNotMatch(click('slot-0'),/通常弹|速射/)
  assert.match(keys('ArrowLeft'),/通常弹2.*×3/s)
  assert.doesNotMatch(keys('Escape'),/通常弹/)
  assert.equal(click('next','page').match(/<td>[^<]*发<\/td>/g).length,38)
  assert.match(click('type-1','page'),/蹲射.*贯通弹2.*12发/s)
  assert.match(click('back','next','page'),/减气弹1.*6发.*LV2贯穿电击弹.*12发/s)
})

test('强弓珠切换第四段并保留四类箭种',()=>{
  const {click,keys}=preview()
  const normal=click('type-2','page')
  assert.match(normal,/连射 Lv.3.*贯穿 Lv.4.*重射 Lv.5.*扩散 Lv.4.*未解锁.*强击瓶2/s)
  assert.doesNotMatch(keys('y'),/未解锁/)
  assert.equal(click('jewel'),normal)
})

test('A 打开操作，只有选中卸下才预览，取消或长按不会误卸',()=>{
  const {click,keys,pad,footer}=preview()
  const current=click()
  assert.match(current,/火龙头盔α #02/)
  assert.match(footer(),/data-key="A">A<\/kbd>操作/)
  assert.doesNotMatch(current,/卸下|保留镶嵌|装备留在箱内|已登记的组合不变/)
  const menu=pad(1,0)
  assert.match(menu,/头部操作.*更换防具.*卸下防具/s)
  assert.doesNotMatch(menu,/卸下预览/)
  assert.equal(pad(1,600),menu)
  pad(null,700)
  const before=keys('ArrowDown')
  assert.match(before,/卸下预览.*防御力.*106.*66.*攻击力/s)
  assert.doesNotMatch(before,/保留镶嵌|攻击珠 ×1|装备留在箱内|已登记的组合不变/)
  assert.equal(keys('Escape'),current)
  const list=keys('a','a')
  assert.match(list,/更换防具.*初始头盔/s)
  assert.doesNotMatch(list,/卸下防具/)
  assert.equal(keys('b'),menu)
  assert.equal(keys('b'),current)
  assert.match(keys('ArrowRight','ArrowDown','a'),/初始头盔 #08/)
  assert.equal(keys('ArrowRight','ArrowUp','a'),current)
})

test('六个部位均可从操作菜单卸下，空位可穿回原件',()=>{
  const {click,keys}=preview()
  click('slot-0')
  for(let i=1;i<=6;i++){
    const item=click('slot-'+i)
    const choices=click('actions')
    assert.match(choices,i===6?/更换护石.*卸下护石/s:/更换防具.*卸下防具/s)
    const detail=click('remove')
    assert.match(detail,/卸下预览/)
    assert.doesNotMatch(detail,/保留镶嵌|装备留在箱内|已登记的组合不变/)
    assert.match(click('accept'),/未装备/)
    assert.doesNotMatch(keys('a'),/卸下防具|卸下护石/)
    assert.equal(keys('a','a'),item)
  }
})

test('战灰和质变分两层，取消不退珠，确认和撤销互不影响',()=>{
  const {click,keys}=preview()
  const initial=click('type-3')
  assert.match(initial,/战灰.*狮子斩.*质变.*优质/s)
  assert.doesNotMatch(click('group-0'),/质变|厚重/)
  assert.equal(keys('a','b','b'),initial)
  assert.doesNotMatch(click('group-1'),/战灰|狮子斩/)
  assert.match(click('next'),/爆破/)
  assert.match(click('prev','option-1','ask'),/退还 3 颗/)
  assert.match(click('back','ask'),/退还 3 颗/)
  assert.match(click('commit','back'),/狮子斩.*厚重/s)
  assert.match(click('group-0','ask','commit','back'),/战灰.*无.*质变.*厚重/s)
})
